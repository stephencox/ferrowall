//! `OPNsense\IPsec\Api\TunnelController` (26.7): the legacy tunnel overview at
//! `/ui/ipsec/tunnels`, read from and written to config.xml's
//! `<ipsec><phase1>`/`<phase2>` entries as `Config::object()` (SimpleXML) does.
//!
//! The legacy editors (`vpn_ipsec_phase1.php`, `vpn_ipsec_phase2.php`) were
//! removed upstream before 26.7 (core #8348), so 26.7 answers them with its
//! "Page not found" page and `ipsec_legacy()` no longer builds these tunnels;
//! this controller only lists, toggles and deletes what an older release left.

use axum::http::header::CONTENT_TYPE;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use opn_model::{Document, Element, Node};
use serde_json::{json, Map, Value};

use super::php::{reply, search_recordset, text};
use crate::areas::Request;
use crate::App;

const DIRTY: &str = "/tmp/ipsec.dirty";

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    let post = !request.is_get;
    let arg = |index: usize| request.arg(index);
    // The router maps `search_phase1`, `searchPhase1` (any case) to `searchPhase1Action`.
    let action = request.action.replace('_', "").to_ascii_lowercase();
    // A required action argument that is missing is the router's 404.
    let required = |value: Option<&str>| value.map(str::to_string);
    let response = match action.as_str() {
        "searchphase1" => reply(search_phase1(&load(app), request.body)),
        "searchphase2" => reply(search_phase2(&load(app), request.body)),
        "delphase1" => match required(arg(0)) {
            Some(ikeid) => reply(write(app, post, |document| del_phase1(document, &ikeid))),
            None => not_found(),
        },
        "togglephase1" => match required(arg(0)) {
            Some(ikeid) => reply(write(app, post, |document| toggle_phase1(document, &ikeid, arg(1)))),
            None => not_found(),
        },
        "delphase2" => match required(arg(0)) {
            Some(seqid) => reply(write(app, post, |document| del_phase2(document, &seqid))),
            None => not_found(),
        },
        "togglephase2" => match required(arg(0)) {
            Some(seqid) => reply(write(app, post, |document| toggle_phase2(document, &seqid, arg(1)))),
            None => not_found(),
        },
        "toggle" => reply(write(app, post, |document| toggle(document, arg(0)))),
        _ => not_found(),
    };
    Some(response)
}

/// The API router's answer for an unknown action or a missing argument.
fn not_found() -> Response {
    (StatusCode::NOT_FOUND, [(CONTENT_TYPE, "application/json;charset=utf-8")], r#"{"errorMessage":"Endpoint not found"}"#).into_response()
}

fn load(app: &App) -> Document {
    crate::load_config(app).unwrap_or_else(|_| Document { root: Element::new("opnsense") })
}

/// What a write action did: its reply, and whether it saved and/or marked the subsystem dirty.
struct Outcome {
    reply: Value,
    save: bool,
    dirty: bool,
}

impl Outcome {
    fn new(reply: Value, save: bool, dirty: bool) -> Outcome {
        Outcome { reply, save, dirty }
    }
}

/// `Config::getInstance()->lock()`, the change, `Config::save()` and `@touch("/tmp/ipsec.dirty")`.
fn write(app: &App, post: bool, change: impl FnOnce(&mut Document) -> Outcome) -> Value {
    if !post {
        return json!({"status": "failed"});
    }
    let _guard = app.inner.gate.lock().expect("lock");
    let Ok(mut document) = crate::load_config(app) else {
        return json!({"status": "failed"});
    };
    let outcome = change(&mut document);
    if outcome.save {
        if let Err(message) = crate::store_config(app, &document) {
            return json!({"status": "failed", "message": message});
        }
    }
    if outcome.dirty {
        let _ = std::fs::OpenOptions::new().create(true).append(true).open(DIRTY);
    }
    outcome.reply
}

// ---------------- PHP semantics ----------------

/// `(string)$node->child`: the first child's text, untrimmed; "" when it is missing.
fn sx(element: &Element, name: &str) -> String {
    element.child(name).map(Element::raw_text).unwrap_or_default()
}

/// `empty($node)` on a SimpleXML element: no children, or one text child that is "" or "0".
fn sx_empty(element: Option<&Element>) -> bool {
    let Some(element) = element else { return true };
    let nodes: Vec<&Node> = element.children.iter().filter(|node| !matches!(node, Node::Comment(_))).collect();
    match nodes.as_slice() {
        [] => true,
        [Node::Text(value)] => value.is_empty() || value == "0",
        _ => false,
    }
}

/// `empty($string)`.
fn php_empty(value: &str) -> bool {
    value.is_empty() || value == "0"
}

/// PHP 8 numeric string (leading and trailing whitespace allowed): its value.
fn numeric(value: &str) -> Option<f64> {
    let trimmed = value.trim_matches(|ch: char| matches!(ch, ' ' | '\t' | '\n' | '\r' | '\x0b' | '\x0c'));
    let bytes = trimmed.as_bytes();
    let mut index = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));
    let digits = |index: &mut usize| {
        let start = *index;
        while *index < bytes.len() && bytes[*index].is_ascii_digit() {
            *index += 1;
        }
        *index - start
    };
    let mut count = digits(&mut index);
    if index < bytes.len() && bytes[index] == b'.' {
        index += 1;
        count += digits(&mut index);
    }
    if count == 0 {
        return None;
    }
    if index < bytes.len() && matches!(bytes[index], b'e' | b'E') {
        let mut probe = index + 1;
        if probe < bytes.len() && matches!(bytes[probe], b'+' | b'-') {
            probe += 1;
        }
        if digits(&mut probe) == 0 {
            return None;
        }
        index = probe;
    }
    (index == bytes.len()).then(|| trimmed.parse::<f64>().ok()).flatten()
}

/// PHP 8 `$a == $b` between two strings: numeric strings compare as numbers.
fn loose_eq(left: &str, right: &str) -> bool {
    match (numeric(left), numeric(right)) {
        (Some(a), Some(b)) => a == b,
        _ => left == right,
    }
}

/// `$value == "0" || $value == "1"` with `$value` an optional action argument (null when absent).
fn explicit(value: Option<&str>) -> Option<bool> {
    let value = value?;
    if loose_eq(value, "1") {
        Some(true)
    } else if loose_eq(value, "0") {
        Some(false)
    } else {
        None
    }
}

/// `intval($string)`: the leading numeric part (whitespace, sign, digits, fraction, exponent).
fn intval(value: &str) -> i64 {
    let start = value.trim_start_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']);
    let bytes = start.as_bytes();
    let run = |mut index: usize| {
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
        }
        index
    };
    let sign = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));
    let whole = run(sign);
    let mut end = whole;
    let mut float = false;
    if end < bytes.len() && bytes[end] == b'.' {
        let fraction = run(end + 1);
        if whole > sign || fraction > end + 1 {
            float = true;
            end = fraction;
        }
    }
    if end == sign {
        return 0;
    }
    if end < bytes.len() && matches!(bytes[end], b'e' | b'E') {
        let digits = end + 1 + usize::from(matches!(bytes.get(end + 1), Some(b'+' | b'-')));
        let exponent = run(digits);
        if exponent > digits {
            float = true;
            end = exponent;
        }
    }
    let number = &start[..end];
    if float {
        let value = number.parse::<f64>().unwrap_or(0.0);
        return if value.is_finite() { value as i64 } else { 0 };
    }
    number.parse::<i64>().unwrap_or(if number.starts_with('-') { i64::MIN } else { i64::MAX })
}

/// `intval($this->request->getPost('ikeid', 'int', -1))`: FILTER_SANITIZE_NUMBER_INT keeps digits and signs.
fn post_int(body: Option<&Value>, name: &str, default: i64) -> i64 {
    match body.and_then(|body| body.get(name)) {
        None | Some(Value::Null) => default,
        Some(value) => {
            let raw = match value {
                Value::Array(_) | Value::Object(_) => return default,
                other => text(Some(other)),
            };
            intval(&raw.chars().filter(|ch| ch.is_ascii_digit() || matches!(ch, '+' | '-')).collect::<String>())
        }
    }
}

fn ipsec(document: &Document) -> Option<&Element> {
    document.root.child("ipsec")
}

fn ipsec_mut(document: &mut Document) -> Option<&mut Element> {
    document.root.child_where_mut("ipsec", |_| true)
}

/// `!empty($config->ipsec->phaseN)`: the first entry exists and is not an empty element.
fn has_phase(document: &Document, name: &str) -> bool {
    ipsec(document).is_some_and(|ipsec| !sx_empty(ipsec.child(name)))
}

/// `$this_interface => descr` for `$config->interfaces->children()`, upper-cased name without one.
fn interface_names(document: &Document, with_vips: bool) -> Vec<(String, String)> {
    let mut names: Vec<(String, String)> = Vec::new();
    let mut put = |key: String, value: String| match names.iter_mut().find(|(name, _)| *name == key) {
        Some(entry) => entry.1 = value,
        None => names.push((key, value)),
    };
    let Some(interfaces) = document.root.child("interfaces").filter(|node| node.has_element_child()) else {
        return names;
    };
    for node in interfaces.children_named_all() {
        let descr = sx(node, "descr");
        put(node.name.clone(), if php_empty(&descr) { node.name.to_uppercase() } else { descr });
    }
    if with_vips {
        for vip in document.root.child("virtualip").map(Element::children_named_all).into_iter().flatten() {
            let key = if php_empty(&sx(vip, "vhid")) { sx(vip, "subnet") } else { format!("{}_vip{}", sx(vip, "interface"), sx(vip, "vhid")) };
            put(key, format!("{} ({})", sx(vip, "subnet"), sx(vip, "descr")));
        }
    }
    names
}

fn lookup<'a>(names: &'a [(String, String)], key: &str) -> Option<&'a str> {
    names.iter().find(|(name, _)| name == key).map(|(_, value)| value.as_str())
}

trait ElementChildren {
    fn children_named_all(&self) -> Vec<&Element>;
}

impl ElementChildren for Element {
    /// `->children()`: every element child.
    fn children_named_all(&self) -> Vec<&Element> {
        self.children
            .iter()
            .filter_map(|node| match node {
                Node::Element(element) => Some(element),
                _ => None,
            })
            .collect()
    }
}

/// `$array[$key]` of a PHP string map: the value, or null (with a warning) when missing.
fn mapped(table: &[(&str, &str)], key: &str) -> Value {
    table.iter().find(|(name, _)| *name == key).map(|(_, label)| Value::String((*label).to_string())).unwrap_or(Value::Null)
}

fn concat(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_string()
}

// ---------------- searchPhase1Action ----------------

const PH1_TYPE: &[(&str, &str)] = &[("ikev1", "IKE"), ("ikev2", "IKEv2"), ("ike", "auto")];
const PH1_ALGOS: &[(&str, &str)] = &[
    ("aes", "AES"),
    ("aes128gcm16", "128 bit AES-GCM with 128 bit ICV"),
    ("aes192gcm16", "192 bit AES-GCM with 128 bit ICV"),
    ("aes256gcm16", "256 bit AES-GCM with 128 bit ICV"),
    ("camellia", "Camellia"),
    ("blowfish", "Blowfish"),
    ("3des", "3DES"),
    ("cast128", "CAST128"),
    ("des", "DES"),
];
const PH1_AUTH: &[(&str, &str)] = &[
    ("hybrid_rsa_server", "Hybrid RSA + Xauth"),
    ("xauth_rsa_server", "Mutual RSA + Xauth"),
    ("xauth_psk_server", "Mutual PSK + Xauth"),
    ("eap-tls", "EAP-TLS"),
    ("psk_eap-tls", "RSA (local) + EAP-TLS (remote)"),
    ("eap-mschapv2", "EAP-MSCHAPV2"),
    ("rsa_eap-mschapv2", "Mutual RSA + EAP-MSCHAPV2"),
    ("eap-radius", "EAP-RADIUS"),
    ("rsasig", "Mutual RSA"),
    ("pubkey", "Mutual Public Key"),
    ("pre_shared_key", "Mutual PSK"),
];

/// The phase 1 rows `searchPhase1Action` builds, before `searchRecordsetBase`.
fn phase1_rows(document: &Document) -> Vec<Map<String, Value>> {
    if !has_phase(document, "phase1") {
        return Vec::new();
    }
    let names = interface_names(document, true);
    let Some(ipsec) = ipsec(document) else { return Vec::new() };
    let mut rows = Vec::new();
    for (index, p1) in ipsec.children_named("phase1").enumerate() {
        let interface = sx(p1, "interface");
        let algorithm = p1.child("encryption-algorithm");
        let mut proposal = concat(&mapped(PH1_ALGOS, &algorithm.map(|node| sx(node, "name")).unwrap_or_default()));
        let keylen = algorithm.map(|node| sx(node, "keylen")).unwrap_or_default();
        if !php_empty(&keylen) {
            proposal.push_str(&format!(" ({keylen} bits)"));
        }
        proposal.push_str(&format!(" + {}", sx(p1, "hash-algorithm").to_uppercase()));
        if !sx_empty(p1.child("dhgroup")) {
            proposal.push_str(&format!(" + DH Group {}", sx(p1, "dhgroup")));
        }
        let protocol = match sx(p1, "protocol").as_str() {
            "inet46" => "IPv4+6",
            "inet6" => "IPv6",
            _ => "IPv4",
        };
        let iketype = mapped(PH1_TYPE, &sx(p1, "iketype"));
        let label = lookup(&names, &interface).filter(|label| !php_empty(label)).map(str::to_string).unwrap_or(interface);
        let kind = format!("{protocol} {}", concat(&iketype));
        let mut row = Map::new();
        row.insert("id".into(), json!(intval(&sx(p1, "ikeid"))));
        row.insert("seqid".into(), json!(index));
        row.insert("enabled".into(), json!(if php_empty(&sx(p1, "disabled")) { "1" } else { "0" }));
        row.insert("protocol".into(), json!(protocol));
        row.insert("iketype".into(), iketype);
        row.insert("interface".into(), json!(label));
        row.insert("remote_gateway".into(), json!(sx(p1, "remote-gateway")));
        row.insert("mobile".into(), json!(!php_empty(&sx(p1, "mobile"))));
        row.insert("mode".into(), json!(sx(p1, "mode")));
        row.insert("proposal".into(), json!(proposal));
        row.insert("authentication".into(), mapped(PH1_AUTH, &sx(p1, "authentication_method")));
        row.insert("description".into(), json!(sx(p1, "descr")));
        row.insert("type".into(), json!(kind));
        rows.push(row);
    }
    rows
}

fn search_phase1(document: &Document, body: Option<&Value>) -> Value {
    search_recordset(phase1_rows(document), body, None)
}

// ---------------- searchPhase2Action ----------------

const PH2_ALGOS: &[(&str, &str)] = &[
    ("aes", "AES"),
    ("aes128", "AES128"),
    ("aes192", "AES192"),
    ("aes256", "AES256"),
    ("aes128gcm16", "aes128gcm16"),
    ("aes192gcm16", "aes192gcm16"),
    ("aes256gcm16", "aes256gcm16"),
    ("null", "NULL (no encryption)"),
];
const PH2_HASHES: &[(&str, &str)] = &[("hmac_sha1", "SHA1"), ("hmac_sha256", "SHA256"), ("hmac_sha384", "SHA384"), ("hmac_sha512", "SHA512"), ("aesxcbc", "AES-XCBC")];
const PH2_MODES: &[(&str, &str)] = &[("IPv4 tunnel", "tunnel"), ("IPv6 tunnel", "tunnel6"), ("transport", "transport"), ("Route-based", "route-based")];

/// The local or remote side of a tunnel-mode phase 2 (`localid`/`remoteid`).
fn subnet(p2: &Element, id: &str, names: &[(String, String)]) -> String {
    let side = p2.child(id);
    let field = |name: &str| side.map(|node| sx(node, name)).unwrap_or_default();
    let kind = field("type");
    match kind.as_str() {
        "address" => field("address"),
        "network" => format!("{}/{}", field("address"), field("netbits")),
        "mobile" => "Mobile Client".into(),
        "none" => "None".into(),
        _ => lookup(names, &kind).filter(|label| !php_empty(label)).map(str::to_string).unwrap_or(kind),
    }
}

/// The phase 2 rows `searchPhase2Action` builds for `ikeid` (-1: all), before `searchRecordsetBase`.
fn phase2_rows(document: &Document, selected: i64) -> Vec<Map<String, Value>> {
    if !has_phase(document, "phase2") {
        return Vec::new();
    }
    let names = interface_names(document, false);
    let Some(ipsec) = ipsec(document) else { return Vec::new() };
    let mut rows = Vec::new();
    for (index, p2) in ipsec.children_named("phase2").enumerate() {
        let ikeid = intval(&sx(p2, "ikeid"));
        if ikeid != selected && selected != -1 {
            continue;
        }
        let mode_text = sx(p2, "mode");
        let mode = PH2_MODES.iter().find(|(_, value)| *value == mode_text).map(|(label, _)| json!(label)).unwrap_or(Value::Bool(false));
        let (local, remote) = match mode_text.as_str() {
            "tunnel" | "tunnel6" => (subnet(p2, "localid", &names), subnet(p2, "remoteid", &names)),
            "route-based" => (sx(p2, "tunnel_local"), sx(p2, "tunnel_remote")),
            _ => (String::new(), String::new()),
        };
        let mut proposal = String::new();
        for option in p2.children_named("encryption-algorithm-option") {
            let name = sx(option, "name");
            let label = PH2_ALGOS.iter().find(|(key, _)| *key == name).map(|(_, label)| *label).unwrap_or("");
            if !php_empty(&proposal) {
                proposal.push_str(" , ");
            }
            if php_empty(label) {
                // Unsupported algorithm, will be ignored
                proposal.push_str(&format!("!!{name}"));
            } else {
                proposal.push_str(label);
                let keylen = sx(option, "keylen");
                if keylen == "auto" {
                    proposal.push_str(" (auto) ");
                } else if !php_empty(&keylen) {
                    proposal.push_str(&format!(" ({keylen} bits) "));
                }
            }
        }
        proposal.push_str(" + ");
        let mut hashes = 0;
        for option in p2.children_named("hash-algorithm-option") {
            if let Some((_, label)) = PH2_HASHES.iter().find(|(key, _)| *key == option.raw_text()) {
                if hashes > 0 {
                    proposal.push_str(" , ");
                }
                hashes += 1;
                proposal.push_str(label);
            }
        }
        let pfsgroup = sx(p2, "pfsgroup");
        if !php_empty(&pfsgroup) {
            proposal.push_str(&format!("+ DH Group {pfsgroup}"));
        }
        let mut row = Map::new();
        row.insert("id".into(), json!(index));
        row.insert("uniqid".into(), json!(sx(p2, "uniqid")));
        row.insert("ikeid".into(), json!(ikeid));
        row.insert("reqid".into(), json!(sx(p2, "reqid")));
        row.insert("enabled".into(), json!(if php_empty(&sx(p2, "disabled")) { "1" } else { "0" }));
        row.insert("protocol".into(), json!(if sx(p2, "protocol") == "esp" { "ESP" } else { "AH" }));
        row.insert("mode".into(), mode);
        row.insert("local_subnet".into(), json!(local));
        row.insert("remote_subnet".into(), json!(remote));
        row.insert("proposal".into(), json!(proposal));
        row.insert("description".into(), json!(sx(p2, "descr")));
        rows.push(row);
    }
    rows
}

fn search_phase2(document: &Document, body: Option<&Value>) -> Value {
    search_recordset(phase2_rows(document, post_int(body, "ikeid", -1)), body, None)
}

// ---------------- writes ----------------

/// `delPhase1Action($ikeid)`: the phase 1 entries with that ikeid and their phase 2 entries.
fn del_phase1(document: &mut Document, ikeid: &str) -> Outcome {
    let target = intval(ikeid);
    let mut counts = [0usize; 2];
    let wanted = [has_phase(document, "phase1"), has_phase(document, "phase2")];
    if let Some(ipsec) = ipsec_mut(document) {
        for (slot, name) in ["phase1", "phase2"].into_iter().enumerate() {
            if !wanted[slot] {
                continue;
            }
            ipsec.retain_elements(|element| {
                let drop = element.name == name && intval(&sx(element, "ikeid")) == target;
                counts[slot] += usize::from(drop);
                !drop
            });
        }
    }
    let reply = json!({"status": "ok", "phase1count": counts[0], "phase2count": counts[1]});
    Outcome::new(reply, true, counts[0] > 0)
}

/// The new `disabled` value: "0"/"1" from the argument (inverted), else the flip of the stored flag.
fn next_disabled(entry: &Element, enabled: Option<&str>) -> &'static str {
    match explicit(enabled) {
        Some(true) => "0",
        Some(false) => "1",
        None if loose_eq(&sx(entry, "disabled"), "1") => "0",
        None => "1",
    }
}

/// `->disabled = "1"` or `unset(->disabled)` (every `disabled` child).
fn set_disabled(entry: &mut Element, disabled: &str) {
    if disabled == "1" {
        entry.child_mut("disabled").set_text("1");
    } else {
        entry.retain_elements(|element| element.name != "disabled");
    }
}

fn nth_mut<'a>(ipsec: &'a mut Element, name: &str, wanted: usize) -> Option<&'a mut Element> {
    ipsec
        .children
        .iter_mut()
        .filter_map(|node| match node {
            Node::Element(element) if element.name == name => Some(element),
            _ => None,
        })
        .nth(wanted)
}

/// `togglePhase1Action($ikeid, $enabled = null)`: the first phase 1 with that ikeid.
fn toggle_phase1(document: &mut Document, ikeid: &str, enabled: Option<&str>) -> Outcome {
    let not_found = Outcome::new(json!({"status": "not_found"}), false, false);
    if !has_phase(document, "phase1") {
        return not_found;
    }
    let target = intval(ikeid);
    let Some(ipsec) = ipsec_mut(document) else { return not_found };
    let Some(entry) = ipsec.children.iter_mut().find_map(|node| match node {
        Node::Element(element) if element.name == "phase1" && intval(&sx(element, "ikeid")) == target => Some(element),
        _ => None,
    }) else {
        return not_found;
    };
    let disabled = next_disabled(entry, enabled);
    set_disabled(entry, disabled);
    Outcome::new(json!({"status": "ok", "disabled": disabled}), true, true)
}

/// `(string)intval($seqid) == $seqid && isset($config->ipsec->phase2[intval($seqid)])`:
/// the phase 2 position (SimpleXML reads a negative offset as the first entry).
fn phase2_index(document: &Document, seqid: &str) -> Option<usize> {
    let index = intval(seqid);
    if !loose_eq(&index.to_string(), seqid) {
        return None;
    }
    let count = ipsec(document).map(|ipsec| ipsec.children_named("phase2").count()).unwrap_or(0);
    let position = usize::try_from(index.max(0)).ok()?;
    (position < count).then_some(position)
}

/// `delPhase2Action($seqid)`.
fn del_phase2(document: &mut Document, seqid: &str) -> Outcome {
    let Some(position) = phase2_index(document, seqid) else {
        return Outcome::new(json!({"status": "not_found"}), false, false);
    };
    if let Some(ipsec) = ipsec_mut(document) {
        let mut seen = 0usize;
        ipsec.retain_elements(|element| {
            if element.name != "phase2" {
                return true;
            }
            seen += 1;
            seen - 1 != position
        });
    }
    Outcome::new(json!({"status": "ok"}), true, true)
}

/// `togglePhase2Action($seqid, $enabled = null)`.
fn toggle_phase2(document: &mut Document, seqid: &str, enabled: Option<&str>) -> Outcome {
    let not_found = Outcome::new(json!({"status": "not_found"}), false, false);
    let Some(position) = phase2_index(document, seqid) else { return not_found };
    let Some(entry) = ipsec_mut(document).and_then(|ipsec| nth_mut(ipsec, "phase2", position)) else { return not_found };
    let disabled = next_disabled(entry, enabled);
    set_disabled(entry, disabled);
    Outcome::new(json!({"status": "ok", "disabled": disabled}), true, true)
}

/// `$config->ipsec->enable = true` / `unset($config->ipsec->enable)`: `<ipsec>` is only
/// created when enabling.
pub(super) fn set_legacy_enable(document: &mut Document, enabled: Option<&str>) {
    let current = ipsec(document).and_then(|ipsec| ipsec.child("enable")).is_some();
    let next = explicit(enabled).unwrap_or(!current);
    if next {
        document.root.child_mut("ipsec").child_mut("enable").set_text("1");
    } else if let Some(ipsec) = ipsec_mut(document) {
        ipsec.retain_elements(|element| element.name != "enable");
    }
}

/// `toggleAction($enabled = null)`: the legacy `ipsec/enable` flag, and the subsystem marked dirty.
fn toggle(document: &mut Document, enabled: Option<&str>) -> Outcome {
    set_legacy_enable(document, enabled);
    Outcome::new(json!({"status": "ok"}), true, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fragment(xml: &str) -> Document {
        Document::parse(xml).unwrap()
    }

    #[test]
    fn php_number_rules() {
        for (text, value) in [("7", 7), (" 7", 7), ("7abc", 7), ("+7", 7), ("-3", -3), ("0x1A", 0), ("1e2", 100), ("1.9", 1), ("", 0), ("abc", 0), (".5", 0), ("5.", 5)] {
            assert_eq!(intval(text), value, "intval({text:?})");
        }
        assert!(loose_eq("1.0", "1") && loose_eq(" 1", "1") && loose_eq("1 ", "1") && loose_eq("01", "1"));
        assert!(!loose_eq("abc", "0") && !loose_eq("1.5", "1") && !loose_eq("1x", "1"));
        assert_eq!(explicit(Some("1")), Some(true));
        assert_eq!(explicit(Some("00")), Some(false));
        assert_eq!(explicit(Some("2")), None);
        assert_eq!(explicit(None), None);
        assert_eq!(post_int(Some(&json!({"ikeid": "__not_found__"})), "ikeid", -1), 0);
        assert_eq!(post_int(Some(&json!({"ikeid": 3})), "ikeid", -1), 3);
        assert_eq!(post_int(Some(&json!({})), "ikeid", -1), -1);
    }

    #[test]
    fn simplexml_empty_treats_zero_text_as_empty() {
        let doc = fragment("<r><a>0</a><b/><c>14</c><d><e/></d></r>");
        assert!(sx_empty(doc.root.child("a")) && sx_empty(doc.root.child("b")) && sx_empty(doc.root.child("missing")));
        assert!(!sx_empty(doc.root.child("c")) && !sx_empty(doc.root.child("d")));
    }

    #[test]
    fn phase2_offsets_follow_php() {
        let doc = fragment("<opnsense><ipsec><phase2><ikeid>1</ikeid></phase2><phase2><ikeid>2</ikeid></phase2></ipsec></opnsense>");
        assert_eq!(phase2_index(&doc, "1"), Some(1));
        assert_eq!(phase2_index(&doc, "01"), Some(1));
        assert_eq!(phase2_index(&doc, "-1"), Some(0));
        assert_eq!(phase2_index(&doc, "2"), None);
        assert_eq!(phase2_index(&doc, "1.5"), None);
        assert_eq!(phase2_index(&doc, "x"), None);
    }

    #[test]
    fn interfaces_and_vips_name_the_phase1_interface() {
        let doc = fragment(
            "<opnsense><interfaces><wan><descr>Uplink</descr></wan><lan/><opt1><descr>0</descr></opt1></interfaces>\
             <virtualip><vip><interface>wan</interface><vhid>3</vhid><subnet>192.0.2.9</subnet><descr>carp</descr></vip>\
             <vip><interface>lan</interface><subnet>10.9.9.9</subnet><descr>alias</descr></vip></virtualip></opnsense>",
        );
        let names = interface_names(&doc, true);
        assert_eq!(lookup(&names, "wan"), Some("Uplink"));
        assert_eq!(lookup(&names, "lan"), Some("LAN"));
        assert_eq!(lookup(&names, "opt1"), Some("OPT1"));
        assert_eq!(lookup(&names, "wan_vip3"), Some("192.0.2.9 (carp)"));
        assert_eq!(lookup(&names, "10.9.9.9"), Some("10.9.9.9 (alias)"));
        assert_eq!(interface_names(&doc, false).len(), 3);
    }

    #[test]
    fn legacy_enable_only_creates_ipsec_when_enabling() {
        let mut doc = fragment("<opnsense><system/></opnsense>");
        set_legacy_enable(&mut doc, Some("0"));
        assert!(doc.root.child("ipsec").is_none());
        set_legacy_enable(&mut doc, None);
        assert_eq!(doc.root.child("ipsec").and_then(|ipsec| ipsec.child("enable")).map(Element::text).as_deref(), Some("1"));
        set_legacy_enable(&mut doc, None);
        assert!(doc.root.child("ipsec").is_some_and(|ipsec| ipsec.child("enable").is_none()));
    }

    // ---- against replies recorded from the 26.7 PHP API on the guest ----
    //
    // testdata/vpn/tunnel: config.xml is the guest's interfaces/virtualip plus the throwaway
    // <ipsec> entries created there for the comparison (config-odd.xml adds the entries with
    // unknown algorithms/modes); read/, odd/ and write/ hold calls.json and PHP's replies.

    use crate::tests::{app_on, send, uuid_nonce};

    fn testdata(rel: &str) -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/vpn/tunnel").join(rel)
    }

    fn app(config: &str) -> (App, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("opn-tunnel-{}", uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.xml");
        std::fs::copy(testdata(config), &path).unwrap();
        (app_on(&path), dir)
    }

    fn calls(set: &str) -> Vec<Value> {
        serde_json::from_str(&std::fs::read_to_string(testdata(&format!("{set}/calls.json"))).unwrap()).unwrap()
    }

    /// PHP's reply as text with key order kept (serde_json runs with preserve_order).
    fn recorded(file: &str) -> String {
        let value: Value = serde_json::from_str(&std::fs::read_to_string(testdata(file)).unwrap()).unwrap();
        value.to_string()
    }

    fn body_text(body: Option<&Value>) -> String {
        body.map(Value::to_string).unwrap_or_default()
    }

    async fn replay_reads(set: &str, config: &str) {
        let (app, dir) = app(config);
        let mut problems = Vec::new();
        for (index, call) in calls(set).iter().enumerate() {
            let (method, path) = (call[0].as_str().unwrap(), call[1].as_str().unwrap());
            if path.contains("legacy_subsystem") {
                continue; // reads /tmp/ipsec.dirty of the machine running the test
            }
            let rust = send(&app, method, path, &body_text(call.get(2))).await.to_string();
            let php = recorded(&format!("{set}/{index}.json"));
            if rust != php {
                problems.push(format!("{index} {method} {path}\n php  {php}\n rust {rust}"));
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }

    #[tokio::test]
    async fn searches_match_recorded_php() {
        replay_reads("read", "config.xml").await;
    }

    #[tokio::test]
    async fn unknown_algorithms_and_modes_match_recorded_php() {
        // null iketype/authentication, an empty proposal and mode `false`, as PHP answers them.
        replay_reads("odd", "config-odd.xml").await;
    }

    fn ipsec_of(xml: &str) -> Element {
        let end = xml.find("</ipsec>").map(|at| at + "</ipsec>".len()).unwrap_or(xml.len());
        Document::parse(&xml[..end]).unwrap().root
    }

    /// The write sequence run against the guest, PHP and Rust taking turns on one config.xml:
    /// replayed here through Rust alone, every PHP step must answer as PHP did and leave the
    /// <ipsec> section PHP left.
    #[tokio::test]
    async fn write_sequence_matches_recorded_php() {
        let (app, dir) = app("config-odd.xml");
        let config = dir.join("config.xml");
        let mut problems = Vec::new();
        let mut snapshots = 0;
        for (index, call) in calls("write").iter().enumerate() {
            let side = call[0].as_str().unwrap();
            if side == "snap" {
                let name = format!("write/{index}-snap-{}.xml", call[1].as_str().unwrap());
                if let Ok(text) = std::fs::read_to_string(testdata(&name)) {
                    snapshots += 1;
                    let current = Document::load_file(&config).unwrap();
                    if current.root.child("ipsec") != Some(&ipsec_of(&text)) {
                        problems.push(format!("{name}: <ipsec> differs"));
                    }
                }
                continue;
            }
            let (method, path) = (call[1].as_str().unwrap(), call[2].as_str().unwrap());
            let rust = send(&app, method, path, &body_text(call.get(3))).await.to_string();
            if side == "php" && !path.contains("legacy_subsystem") {
                let php = recorded(&format!("write/{index}-php.json"));
                if rust != php {
                    problems.push(format!("{index} {method} {path}\n php  {php}\n rust {rust}"));
                }
            }
        }
        let after = Document::load_file(&config).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(problems.is_empty(), "{}", problems.join("\n"));
        assert_eq!(snapshots, 3);
        // Emptied by del_phase1: PHP leaves an empty <ipsec/>.
        assert_eq!(after.root.child("ipsec").map(|ipsec| ipsec.children.len()), Some(0));
    }

    #[tokio::test]
    async fn missing_arguments_and_unknown_actions_are_the_routers_404() {
        let (app, dir) = app("config.xml");
        for path in ["/api/ipsec/tunnel/del_phase1", "/api/ipsec/tunnel/toggle_phase2", "/api/ipsec/tunnel/nonexistent"] {
            assert_eq!(send(&app, "POST", path, "{}").await, json!({"errorMessage": "Endpoint not found"}), "{path}");
        }
        assert_eq!(not_found().status(), StatusCode::NOT_FOUND);
        assert_eq!(send(&app, "GET", "/api/ipsec/tunnel/del_phase1/1", "").await, json!({"status": "failed"}));
        // Any spelling the PHP router maps to searchPhase1Action.
        let rows = send(&app, "GET", "/api/ipsec/tunnel/SearchPhase1", "").await;
        assert_eq!(rows["total"], 3);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

