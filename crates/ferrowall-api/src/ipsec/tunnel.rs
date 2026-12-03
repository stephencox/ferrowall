//! `controllers/OPNsense/IPsec/Api/TunnelController.php`: the legacy `<ipsec>` phase 1 and
//! phase 2 entries as grid rows (their proposals and subnets spelt out as the stock page
//! shows them), each toggled or deleted by ikeid (phase 1, as `intval()` reads it) or by
//! position (phase 2), and IPsec's enable switch; every change marks IPsec dirty
//! (`/var/lib/php/tmp/ipsec.dirty`) for the legacy apply.

use ferrowall_model::{intval, Config, Element, Node};
use hyper::Method;
use serde_json::{json, Value};

use super::param;
use crate::base::api_mutable_model_controller_base::{ModelController, Outcome};
use crate::base::search_recordset_base::search_recordset_base;
use crate::mvc::router::{Call, Endpoints};
use crate::www::legacy_util::mark_subsystem_dirty;
use crate::AppState;

/// 26.7.10 marks IKEv1 deprecated.
const PH1_TYPES: [(&str, &str); 3] = [
    ("ikev1", "IKE (deprecated)"),
    ("ikev2", "IKEv2"),
    ("ike", "auto (allows deprecated IKEv1)"),
];

const PH1_ALGORITHMS: [(&str, &str); 9] = [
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

const PH1_AUTHENTICATION: [(&str, &str); 11] = [
    ("hybrid_rsa_server", "Hybrid RSA + Xauth (deprecated)"),
    ("xauth_rsa_server", "Mutual RSA + Xauth (deprecated)"),
    ("xauth_psk_server", "Mutual PSK + Xauth (deprecated)"),
    ("eap-tls", "EAP-TLS"),
    ("psk_eap-tls", "RSA (local) + EAP-TLS (remote)"),
    ("eap-mschapv2", "EAP-MSCHAPV2"),
    ("rsa_eap-mschapv2", "Mutual RSA + EAP-MSCHAPV2"),
    ("eap-radius", "EAP-RADIUS"),
    ("rsasig", "Mutual RSA"),
    ("pubkey", "Mutual Public Key"),
    ("pre_shared_key", "Mutual PSK"),
];

const PH2_ALGORITHMS: [(&str, &str); 7] = [
    ("aes", "AES"),
    ("aes128", "AES128"),
    ("aes192", "AES192"),
    ("aes256", "AES256"),
    ("aes128gcm16", "aes128gcm16"),
    ("aes192gcm16", "aes192gcm16"),
    ("aes256gcm16", "aes256gcm16"),
];

const PH2_HASHES: [(&str, &str); 5] = [
    ("hmac_sha1", "SHA1"),
    ("hmac_sha256", "SHA256"),
    ("hmac_sha384", "SHA384"),
    ("hmac_sha512", "SHA512"),
    ("aesxcbc", "AES-XCBC"),
];

/// `array_search($mode, [...])`: the label of a phase 2 mode.
const PH2_MODES: [(&str, &str); 4] = [
    ("tunnel", "IPv4 tunnel"),
    ("tunnel6", "IPv6 tunnel"),
    ("transport", "transport"),
    ("route-based", "Route-based"),
];

/// The label `table` gives `key`, as PHP's `$table[$key]` (null when it has none).
fn lookup(table: &[(&'static str, &'static str)], key: &str) -> Option<&'static str> {
    table
        .iter()
        .find(|(name, _)| *name == key)
        .map(|(_, label)| *label)
}

fn text(element: &Element, tag: &str) -> String {
    element.child(tag).map(Element::text).unwrap_or_default()
}

fn empty(text: &str) -> bool {
    crate::php::empty_text(text)
}

/// Each interface's name (its description, or its key in capitals), and with `vips` each
/// VIP's `<subnet> (<descr>)` by `<interface>_vip<vhid>` or by its subnet.
fn interface_names(root: &Element, vips: bool) -> Vec<(String, String)> {
    let mut names = Vec::new();
    let Some(interfaces) = root.child("interfaces") else {
        return names;
    };
    for interface in interfaces.elements() {
        let description = text(interface, "descr");
        names.push((
            interface.name.clone(),
            if empty(&description) {
                interface.name.to_uppercase()
            } else {
                description
            },
        ));
    }
    if vips && !names.is_empty() {
        for vip in root
            .child("virtualip")
            .into_iter()
            .flat_map(Element::elements)
        {
            let key = if empty(&text(vip, "vhid")) {
                text(vip, "subnet")
            } else {
                format!("{}_vip{}", text(vip, "interface"), text(vip, "vhid"))
            };
            let label = format!("{} ({})", text(vip, "subnet"), text(vip, "descr"));
            match names.iter_mut().find(|(own, _)| *own == key) {
                Some(entry) => entry.1 = label,
                None => names.push((key, label)),
            }
        }
    }
    names
}

fn name_of(names: &[(String, String)], key: &str) -> Option<String> {
    names
        .iter()
        .find(|(own, _)| own == key)
        .map(|(_, name)| name.clone())
        .filter(|name| !empty(name))
}

/// `searchPhase1Action()`'s rows.
fn phase1_rows(root: &Element) -> Vec<Value> {
    let Some(ipsec) = root.child("ipsec") else {
        return Vec::new();
    };
    let names = interface_names(root, true);
    ipsec
        .children_named("phase1")
        .enumerate()
        .map(|(index, phase1)| {
            let algorithm = phase1.child("encryption-algorithm");
            let mut proposal = algorithm
                .and_then(|algorithm| lookup(&PH1_ALGORITHMS, &text(algorithm, "name")))
                .unwrap_or_default()
                .to_string();
            let keylen = algorithm
                .map(|algorithm| text(algorithm, "keylen"))
                .unwrap_or_default();
            if !empty(&keylen) {
                proposal.push_str(&format!(" ({keylen} bits)"));
            }
            proposal.push_str(&format!(" + {}", text(phase1, "hash-algorithm").to_uppercase()));
            let dhgroup = text(phase1, "dhgroup");
            if !empty(&dhgroup) {
                proposal.push_str(&format!(" + DH Group {dhgroup}"));
            }
            let protocol = match text(phase1, "protocol").as_str() {
                "inet46" => "IPv4+6",
                "inet6" => "IPv6",
                _ => "IPv4",
            };
            // `$ph1type[!empty(iketype) ? iketype : 'ikev1'] ?? $ph1type['ikev1']`
            let given = text(phase1, "iketype");
            let iketype = lookup(&PH1_TYPES, if empty(&given) { "ikev1" } else { &given })
                .or_else(|| lookup(&PH1_TYPES, "ikev1"));
            let interface = text(phase1, "interface");
            json!({
                "id": intval(&text(phase1, "ikeid")),
                "seqid": index,
                "enabled": if empty(&text(phase1, "disabled")) { "1" } else { "0" },
                "protocol": protocol,
                "iketype": iketype,
                "interface": name_of(&names, &interface).unwrap_or(interface),
                "remote_gateway": text(phase1, "remote-gateway"),
                "mobile": !empty(&text(phase1, "mobile")),
                "mode": if text(phase1, "mode") == "aggressive" {
                    "aggressive (deprecated)".to_string()
                } else {
                    text(phase1, "mode")
                },
                "proposal": proposal,
                "authentication": lookup(&PH1_AUTHENTICATION, &text(phase1, "authentication_method")),
                "description": text(phase1, "descr"),
                "type": format!("{protocol} {}", iketype.unwrap_or_default()),
            })
        })
        .collect()
}

/// A phase 2's local or remote id as the grid shows it.
fn subnet(id: Option<&Element>, names: &[(String, String)]) -> String {
    let Some(id) = id else {
        return String::new();
    };
    let kind = text(id, "type");
    match kind.as_str() {
        "address" => text(id, "address"),
        "network" => format!("{}/{}", text(id, "address"), text(id, "netbits")),
        "mobile" => "Mobile Client".into(),
        "none" => "None".into(),
        _ => name_of(names, &kind).unwrap_or(kind),
    }
}

/// `searchPhase2Action()`'s rows for `selected` (an ikeid, or every one with -1).
fn phase2_rows(root: &Element, selected: i64) -> Vec<Value> {
    let Some(ipsec) = root.child("ipsec") else {
        return Vec::new();
    };
    let names = interface_names(root, false);
    let mut rows = Vec::new();
    for (index, phase2) in ipsec.children_named("phase2").enumerate() {
        let ikeid = intval(&text(phase2, "ikeid"));
        if ikeid != selected && selected != -1 {
            continue;
        }
        let mode = text(phase2, "mode");
        let (local, remote) = match mode.as_str() {
            "tunnel" | "tunnel6" => (
                subnet(phase2.child("localid"), &names),
                subnet(phase2.child("remoteid"), &names),
            ),
            "route-based" => (text(phase2, "tunnel_local"), text(phase2, "tunnel_remote")),
            _ => (String::new(), String::new()),
        };
        let mut proposal = String::new();
        for option in phase2.children_named("encryption-algorithm-option") {
            let name = text(option, "name");
            let found = if name == "null" {
                Some("NULL (no encryption)")
            } else {
                lookup(&PH2_ALGORITHMS, &name)
            };
            if !proposal.is_empty() {
                proposal.push_str(" , ");
            }
            match found {
                Some(label) => {
                    proposal.push_str(label);
                    let keylen = text(option, "keylen");
                    if keylen == "auto" {
                        proposal.push_str(" (auto) ");
                    } else if !empty(&keylen) {
                        proposal.push_str(&format!(" ({keylen} bits) "));
                    }
                }
                // Unsupported algorithm, ignored by the backend.
                None => proposal.push_str(&format!("!!{name}")),
            }
        }
        proposal.push_str(" + ");
        let mut hashes = 0;
        for option in phase2.children_named("hash-algorithm-option") {
            if let Some(label) = lookup(&PH2_HASHES, &option.text()) {
                if hashes > 0 {
                    proposal.push_str(" , ");
                }
                hashes += 1;
                proposal.push_str(label);
            }
        }
        let pfsgroup = text(phase2, "pfsgroup");
        if !empty(&pfsgroup) {
            proposal.push_str(&format!("+ DH Group {pfsgroup}"));
        }
        let mode_label: Value = PH2_MODES
            .iter()
            .find(|(own, _)| *own == mode)
            .map_or(json!(false), |(_, label)| json!(label));
        rows.push(json!({
            "id": index,
            "uniqid": text(phase2, "uniqid"),
            "ikeid": ikeid,
            "reqid": text(phase2, "reqid"),
            "enabled": if empty(&text(phase2, "disabled")) { "1" } else { "0" },
            "protocol": if text(phase2, "protocol") == "esp" { "ESP" } else { "AH" },
            "mode": mode_label,
            "local_subnet": local,
            "remote_subnet": remote,
            "proposal": proposal,
            "description": text(phase2, "descr"),
        }));
    }
    rows
}

/// `$this->request->getPost('ikeid', 'int', -1)`: Phalcon's `int` filter (the digits and
/// signs kept, then `(int)`), -1 without one.
fn selected_ikeid(call: &Call) -> i64 {
    match call.post.get("ikeid") {
        None | Some(Value::Null) => -1,
        Some(value) => {
            let kept: String = crate::php::string(value)
                .chars()
                .filter(|c| c.is_ascii_digit() || *c == '+' || *c == '-')
                .collect();
            intval(&kept)
        }
    }
}

/// The locked config, `edit` run over its `<ipsec>`, saved, and IPsec marked dirty when
/// `edit` says so.
fn change(
    state: &AppState,
    call: &Call,
    edit: impl FnOnce(&mut Element) -> (Value, bool, bool),
) -> Outcome {
    if call.method != Method::POST {
        return Ok(json!({ "status": "failed" }));
    }
    // 26.7.10: every write refuses a read-only user first.
    crate::base::api_mutable_model_controller_base::throw_read_only(state, call)?;
    let mut config = Config::open(&state.config_path)?;
    config.lock()?;
    let ipsec = config.document.find_or_create("ipsec");
    let (answer, save, dirty) = edit(ipsec);
    if save {
        config.save(&call.revision(None))?;
    } else {
        config.unlock()?;
    }
    if dirty {
        // @touch(): a marker it can't make is no failure.
        let _ = mark_subsystem_dirty(state.system.php_tmp_dir(), "ipsec");
    }
    Ok(answer)
}

/// The `n`th child element named `tag`'s position among all of `parent`'s nodes.
fn nth(parent: &Element, tag: &str, n: usize) -> Option<usize> {
    parent
        .children
        .iter()
        .enumerate()
        .filter(|(_, node)| matches!(node, Node::Element(e) if e.name == tag))
        .nth(n)
        .map(|(at, _)| at)
}

/// The `disabled` a toggle leaves: `enabled` (`0` or `1`, as `==` compares them) asked for,
/// or the current one flipped; "1" disables.
fn toggled(entry: &Element, enabled: Option<&str>) -> &'static str {
    match enabled {
        Some(enabled)
            if crate::php::loose_eq(enabled, "0") || crate::php::loose_eq(enabled, "1") =>
        {
            if crate::php::loose_eq(enabled, "1") {
                "0"
            } else {
                "1"
            }
        }
        _ => {
            if text(entry, "disabled") == "1" {
                "0"
            } else {
                "1"
            }
        }
    }
}

/// `disabled` set to "1", or removed.
fn set_disabled(entry: &mut Element, disabled: &str) {
    if disabled == "1" {
        match entry.child_mut("disabled") {
            Some(field) => field.set_text("1"),
            None => entry.append_element("disabled").set_text("1"),
        }
    } else {
        entry
            .children
            .retain(|node| !matches!(node, Node::Element(e) if e.name == "disabled"));
    }
}

pub(super) fn routes(api: &mut Endpoints) {
    api.route("ipsec", "tunnel", "search_phase1", |call| {
        Box::pin(ModelController::run(call, |state, call| {
            let doc = Config::open(&state.config_path)?.document;
            let rows = Value::Array(phase1_rows(&doc.root));
            Ok(search_recordset_base(&call.post, &rows, None, None, None))
        }))
    });
    api.route("ipsec", "tunnel", "search_phase2", |call| {
        Box::pin(ModelController::run(call, |state, call| {
            let doc = Config::open(&state.config_path)?.document;
            let rows = Value::Array(phase2_rows(&doc.root, selected_ikeid(call)));
            Ok(search_recordset_base(&call.post, &rows, None, None, None))
        }))
    });
    phase1_changes(api);
    phase2_changes(api);
    ipsec_switch(api);
}

/// `delPhase1Action()` and `togglePhase1Action()`, by ikeid.
fn phase1_changes(api: &mut Endpoints) {
    api.route("ipsec", "tunnel", "del_phase1", |call| {
        Box::pin(ModelController::run(call, |state, call| {
            let ikeid = intval(&param(call, 0).unwrap_or_default());
            change(state, call, |ipsec| {
                let mut counts = [0, 0];
                for (slot, tag) in ["phase1", "phase2"].iter().enumerate() {
                    ipsec.children.retain(|node| {
                        let gone = matches!(node, Node::Element(e)
                            if e.name == *tag && intval(&text(e, "ikeid")) == ikeid);
                        counts[slot] += usize::from(gone);
                        !gone
                    });
                }
                let answer = json!({
                    "status": "ok",
                    "phase1count": counts[0],
                    "phase2count": counts[1],
                });
                (answer, true, counts[0] > 0)
            })
        }))
    });
    api.route("ipsec", "tunnel", "toggle_phase1", |call| {
        Box::pin(ModelController::run(call, |state, call| {
            let ikeid = intval(&param(call, 0).unwrap_or_default());
            let enabled = param(call, 1);
            change(state, call, |ipsec| {
                let Some(entry) = ipsec
                    .elements_mut()
                    .filter(|e| e.name == "phase1")
                    .find(|e| intval(&text(e, "ikeid")) == ikeid)
                else {
                    return (json!({ "status": "not_found" }), false, false);
                };
                let disabled = toggled(entry, enabled.as_deref());
                set_disabled(entry, disabled);
                (json!({ "status": "ok", "disabled": disabled }), true, true)
            })
        }))
    });
}

/// `delPhase2Action()` and `togglePhase2Action()`, by sequence number.
fn phase2_changes(api: &mut Endpoints) {
    api.route("ipsec", "tunnel", "del_phase2", |call| {
        Box::pin(ModelController::run(call, |state, call| {
            let seqid = param(call, 0).unwrap_or_default();
            change(state, call, |ipsec| {
                let index = intval(&seqid);
                let found = (crate::php::loose_eq(&index.to_string(), &seqid) && index >= 0)
                    .then(|| nth(ipsec, "phase2", index as usize))
                    .flatten();
                match found {
                    Some(at) => {
                        ipsec.children.remove(at);
                        (json!({ "status": "ok" }), true, true)
                    }
                    None => (json!({ "status": "not_found" }), false, false),
                }
            })
        }))
    });
    api.route("ipsec", "tunnel", "toggle_phase2", |call| {
        Box::pin(ModelController::run(call, |state, call| {
            let seqid = param(call, 0).unwrap_or_default();
            let enabled = param(call, 1);
            change(state, call, |ipsec| {
                let index = intval(&seqid);
                let found = (crate::php::loose_eq(&index.to_string(), &seqid) && index >= 0)
                    .then(|| nth(ipsec, "phase2", index as usize))
                    .flatten();
                let Some(Node::Element(entry)) = found.map(|at| &mut ipsec.children[at]) else {
                    return (json!({ "status": "not_found" }), false, false);
                };
                let disabled = toggled(entry, enabled.as_deref());
                set_disabled(entry, disabled);
                (json!({ "status": "ok", "disabled": disabled }), true, true)
            })
        }))
    });
}

/// `toggleAction()`: IPsec's own `<enable>`.
fn ipsec_switch(api: &mut Endpoints) {
    api.route("ipsec", "tunnel", "toggle", |call| {
        Box::pin(ModelController::run(call, |state, call| {
            let enabled = param(call, 0).unwrap_or_default();
            change(state, call, |ipsec| {
                let present = ipsec.child("enable").is_some();
                let on =
                    if crate::php::loose_eq(&enabled, "0") || crate::php::loose_eq(&enabled, "1") {
                        crate::php::loose_eq(&enabled, "1")
                    } else {
                        !present
                    };
                if on {
                    match ipsec.child_mut("enable") {
                        Some(enable) => enable.set_text("1"),
                        None => ipsec.append_element("enable").set_text("1"),
                    }
                } else {
                    ipsec
                        .children
                        .retain(|node| !matches!(node, Node::Element(e) if e.name == "enable"));
                }
                (json!({ "status": "ok" }), true, true)
            })
        }))
    });
}
