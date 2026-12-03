//! `controllers/OPNsense/Trust/Api/CrlController.php`: a revocation list per CA, kept in the
//! config's `<crl>` sections as the controller keeps them. Signing a list (and checking an
//! imported one) is the Trust helper's `crl` step, the controller's own phpseclib code; the
//! OCSP index is its `ocsp` step. A change is followed by `system trust crl`.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use ferrowall_model::{Config, Document, Element, Node};
use hyper::{Method, StatusCode};
use serde_json::{json, Map, Value};

use super::helper::trust;
use crate::base::api_mutable_model_controller_base::read_only_refusal;
use crate::base::search_recordset_base::search_recordset_base;
use crate::mvc::router::{Call, Endpoints, Reply};
use crate::www::legacy::set as set_child;

type Action = Pin<Box<dyn Future<Output = Reply> + Send>>;

/// `$status_codes`: the reasons a certificate is revoked for, by code.
const STATUS_CODES: usize = 7;

pub fn routes(api: &mut Endpoints) {
    api.route("trust", "crl", "search", search);
    api.route("trust", "crl", "get", get);
    api.route("trust", "crl", "set", set);
    api.route("trust", "crl", "del", del);
    api.route("trust", "crl", "raw_dump", raw_dump);
    api.route("trust", "crl", "get_ocsp_info_data", ocsp_info);
}

fn param(call: &Call) -> String {
    call.route.params.first().cloned().unwrap_or_default()
}

fn json_reply(value: Value) -> Reply {
    Reply::Json(StatusCode::OK, value)
}

fn text(element: &Element, name: &str) -> String {
    element.child(name).map(Element::text).unwrap_or_default()
}

fn decoded(text: &str) -> String {
    crate::php::base64_decode(text)
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .unwrap_or_default()
}

fn encoded(text: &str) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(text.as_bytes())
}

/// Runs `work` over the current config off the request workers.
async fn with_config<T: Send + 'static>(
    call: &Call,
    work: impl FnOnce(&crate::AppState, &Document) -> T + Send + 'static,
) -> Option<T> {
    let state = Arc::clone(&call.state);
    tokio::task::spawn_blocking(move || {
        let doc = Config::open(&state.config_path).ok()?.document;
        Some(work(&state, &doc))
    })
    .await
    .ok()
    .flatten()
}

/// `searchAction()`: each CA, with its list's description when it has one.
fn search(call: Call) -> Action {
    Box::pin(async move {
        let post = call.post.clone();
        let answer = with_config(&call, move |_, doc| {
            let mut items: Vec<(String, Map<String, Value>)> = Vec::new();
            for ca in doc.root.children_named("ca") {
                let refid = text(ca, "refid");
                let item: Map<String, Value> = [
                    ("descr".to_string(), json!(text(ca, "descr"))),
                    ("refid".to_string(), json!(refid)),
                ]
                .into_iter()
                .collect();
                match items.iter_mut().find(|(key, _)| *key == refid) {
                    Some(found) => found.1 = item,
                    None => items.push((refid, item)),
                }
            }
            for crl in doc.root.children_named("crl") {
                let caref = text(crl, "caref");
                if let Some((_, item)) = items.iter_mut().find(|(key, _)| *key == caref) {
                    item.insert("crl_descr".into(), json!(text(crl, "descr")));
                }
            }
            let records = Value::Array(
                items
                    .into_iter()
                    .map(|(_, item)| Value::Object(item))
                    .collect(),
            );
            search_recordset_base(&post, &records, None, None, None)
        })
        .await;
        json_reply(answer.unwrap_or(json!([])))
    })
}

/// `getAction($caref)`'s `crl` answer.
fn crl_of(doc: &Document, caref: &str, catalog: &ferrowall_model::gettext::Catalog) -> Value {
    if !doc
        .root
        .children_named("ca")
        .any(|ca| text(ca, "refid") == caref)
    {
        return json!({"caref": "", "descr": ""});
    }
    let mut result = Map::new();
    result.insert("caref".into(), json!(caref));
    result.insert("descr".into(), json!(""));
    result.insert("serial".into(), json!("0"));
    result.insert("lifetime".into(), json!("9999"));
    let crls: Vec<&Element> = doc
        .root
        .children_named("crl")
        .filter(|crl| text(crl, "caref") == caref)
        .collect();
    for crl in &crls {
        result.insert("descr".into(), json!(text(crl, "descr")));
        result.insert("serial".into(), json!(text(crl, "serial")));
        result.insert("lifetime".into(), json!(text(crl, "lifetime")));
    }
    // The certificates by refid: those the CA signed, then those its list holds, by code.
    let mut certs: Vec<(String, Option<String>, String)> = Vec::new();
    let mut put = |refid: String, code: Option<String>, descr: String| match certs
        .iter_mut()
        .find(|(key, ..)| *key == refid)
    {
        Some(found) => *found = (refid, code, descr),
        None => certs.push((refid, code, descr)),
    };
    for cert in doc
        .root
        .children_named("cert")
        .filter(|cert| text(cert, "caref") == caref)
    {
        put(text(cert, "refid"), None, text(cert, "descr"));
    }
    let mut method = "internal".to_string();
    for crl in &crls {
        for cert in crl.children_named("cert") {
            let refid = text(cert, "refid");
            if refid.is_empty() {
                continue;
            }
            let reason = text(cert, "reason");
            let code = if reason == "-1" {
                "0".to_string()
            } else {
                reason
            };
            put(refid, Some(code), text(cert, "descr"));
        }
        method = text(crl, "crlmethod");
        let stored = text(crl, "text");
        result.insert(
            "text".into(),
            json!(if stored.is_empty() {
                String::new()
            } else {
                decoded(&stored)
            }),
        );
    }
    let selected = |on: bool| json!(if on { "1" } else { "0" });
    result.insert(
        "crlmethod".into(),
        json!({
            "internal": {"value": catalog.gettext("Internal"), "selected": selected(method == "internal")},
            "existing": {"value": catalog.gettext("Import existing"), "selected": selected(method == "existing")},
        }),
    );
    for code in 0..STATUS_CODES {
        let code = code.to_string();
        let options: Map<String, Value> = certs
            .iter()
            .map(|(refid, found, descr)| {
                (refid.clone(), json!({"value": descr, "selected": selected(found.as_deref() == Some(code.as_str()))}))
            })
            .collect();
        result.insert(format!("revoked_reason_{code}"), Value::Object(options));
    }
    json!({ "crl": result })
}

fn get(call: Call) -> Action {
    Box::pin(async move {
        let caref = param(&call);
        if call.method != Method::GET || caref.is_empty() {
            return json_reply(json!([]));
        }
        let catalog = call.catalog.clone();
        let answer = with_config(&call, move |_, doc| crl_of(doc, &caref, &catalog)).await;
        json_reply(answer.unwrap_or(json!([])))
    })
}

/// `(int)$text`: the leading integer, else 0.
fn intval(text: &str) -> i64 {
    let trimmed = text.trim_start();
    let end = trimmed
        .char_indices()
        .find(|(at, c)| !(c.is_ascii_digit() || (*at == 0 && (*c == '-' || *c == '+'))))
        .map_or(trimmed.len(), |(at, _)| at);
    trimmed[..end].parse().unwrap_or(0)
}

/// `preg_match('/^(.){1,255}$/', $descr)`: 1 to 255 bytes, no line break.
fn valid_descr(descr: &str) -> bool {
    (1..=255).contains(&descr.len()) && !descr.contains('\n')
}

/// The certificates the form revokes, each with the last reason it is listed under
/// (`revoked_reason_0`..`7`, as the controller reads one past its codes).
fn posted_reasons(payload: &Map<String, Value>, method: &str) -> Vec<(String, String)> {
    let field = |name: &str| {
        payload
            .get(name)
            .map(crate::php::string)
            .unwrap_or_default()
    };
    let mut revoked_refs: Vec<(String, String)> = Vec::new();
    if method == "internal" {
        for code in 0..=STATUS_CODES {
            for refid in field(&format!("revoked_reason_{code}")).split(',') {
                if refid.is_empty() || refid == "0" {
                    continue;
                }
                match revoked_refs.iter_mut().find(|(known, _)| known == refid) {
                    Some(found) => found.1 = code.to_string(),
                    None => revoked_refs.push((refid.to_string(), code.to_string())),
                }
            }
        }
    }
    revoked_refs
}

/// Where the CA's list is in `document`: the first one kept and any other removed, or a new
/// one (with a fresh refid) after the last list there is, or at the end.
fn list_slot(document: &mut Document, caref: &str) -> usize {
    // The first list of this CA is kept; any other is removed.
    let mut first: Option<usize> = None;
    let mut index = 0;
    document.root.children.retain(|node| {
        let keep = match node {
            Node::Element(crl) if crl.name == "crl" && text(crl, "caref") == caref => {
                if first.is_none() {
                    first = Some(index);
                    true
                } else {
                    false
                }
            }
            _ => true,
        };
        if keep {
            index += 1;
        }
        keep
    });
    first.unwrap_or_else(|| {
        // A new list goes after the last list there is, or at the end.
        let mut crl = Element::new("crl");
        set_child(&mut crl, "refid", &crate::php::uniqid());
        let after = document
            .root
            .children
            .iter()
            .rposition(|node| matches!(node, Node::Element(found) if found.name == "crl"));
        let at = after.map_or(document.root.children.len(), |last| last + 1);
        document.root.children.insert(at, Node::Element(crl));
        at
    })
}

/// What a save comes to, before it is written: the config as it would be, and the
/// certificates the list revokes (each `[crt, reason]`).
struct Planned {
    document: Document,
    revoked: Vec<(String, String)>,
    serial: String,
    lifetime: String,
    crl_index: usize,
}

/// The controller's changes to the CA's list (`$crl`), on a copy of the config.
fn plan(doc: &Document, caref: &str, payload: &Map<String, Value>) -> Planned {
    let field = |name: &str| {
        payload
            .get(name)
            .map(crate::php::string)
            .unwrap_or_default()
    };
    let method = field("crlmethod");
    let mut revoked_refs = posted_reasons(payload, &method);
    let mut document = doc.clone();
    let config_certs: Vec<Element> = doc.root.children_named("cert").cloned().collect();
    let crl_index = list_slot(&mut document, caref);
    let Node::Element(crl) = &mut document.root.children[crl_index] else {
        unreachable!("the list was just found or made");
    };
    if method == "existing" {
        set_child(crl, "text", &encoded(&field("text")));
    }
    set_child(crl, "caref", caref);
    set_child(crl, "lifetime", &field("lifetime"));
    set_child(crl, "descr", &field("descr"));
    let posted_serial = field("serial");
    let serial = if crate::php::empty(payload.get("serial")) {
        text(crl, "serial")
    } else {
        posted_serial
    };
    // `((int)((string)$crl->serial)) + 1`.
    let serial = (intval(&serial) + 1).to_string();
    set_child(crl, "serial", &serial);
    set_child(crl, "crlmethod", &method);
    let mut revoked: Vec<(String, String)> = Vec::new();
    crl.children.retain(|node| {
        let Node::Element(cert) = node else {
            return true;
        };
        if cert.name != "cert" {
            return true;
        }
        revoked_refs
            .iter()
            .any(|(refid, _)| *refid == text(cert, "refid"))
    });
    for node in &mut crl.children {
        let Node::Element(cert) = node else { continue };
        if cert.name != "cert" {
            continue;
        }
        let refid = text(cert, "refid");
        if let Some(position) = revoked_refs.iter().position(|(known, _)| *known == refid) {
            let (_, reason) = revoked_refs.remove(position);
            set_child(cert, "reason", &reason);
            revoked.push((decoded(&text(cert, "crt")), reason));
        }
    }
    let now = jiff::Timestamp::now().as_second().to_string();
    for cert in &config_certs {
        let refid = text(cert, "refid");
        let Some((_, reason)) = revoked_refs.iter().find(|(known, _)| *known == refid) else {
            continue;
        };
        let mut entry = Element::new("cert");
        for name in ["refid", "descr", "caref", "crt", "prv"] {
            set_child(&mut entry, name, &text(cert, name));
        }
        set_child(&mut entry, "revoke_time", &now);
        set_child(&mut entry, "reason", reason);
        revoked.push((decoded(&text(cert, "crt")), reason.clone()));
        crl.children.push(Node::Element(entry));
    }
    Planned {
        document,
        revoked,
        serial,
        lifetime: field("lifetime"),
        crl_index,
    }
}

fn set(call: Call) -> Action {
    Box::pin(async move {
        let caref = param(&call);
        if call.method != Method::POST || caref.is_empty() {
            return json_reply(json!({"status": "failed"}));
        }
        if let Some(refused) = read_only_refusal(&call) {
            return refused;
        }
        let state = Arc::clone(&call.state);
        let payload = call
            .post
            .get("crl")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let catalog = call.catalog.clone();
        let revision = call.revision(None);
        let answer = tokio::task::spawn_blocking(move || -> Result<Value, ferrowall_model::Error> {
            let mut config = Config::open(&state.config_path)?;
            config.lock()?;
            let field = |name: &str| payload.get(name).map(crate::php::string).unwrap_or_default();
            let method = field("crlmethod");
            let mut validations = Map::new();
            if method != "internal" && method != "existing" {
                validations.insert(
                    "crl.crlmethod".into(),
                    json!(ferrowall_model::sprintf(catalog.gettext("Invalid method %s"), &[&method])),
                );
            }
            if !valid_descr(&field("descr")) {
                validations.insert(
                    "crl.descr".into(),
                    json!(catalog.gettext("Description should be a string between 1 and 255 characters.")),
                );
            }
            let planned = plan(&config.document, &caref, &payload);
            let ca = config.document.root.children_named("ca").find(|ca| text(ca, "refid") == caref);
            let decode_of = |name: &str| ca.map(|ca| text(ca, name)).filter(|value| !value.is_empty()).map(|value| decoded(&value));
            let input = json!({
                "crlmethod": method,
                "text": field("text"),
                "ca_crt": decode_of("crt").unwrap_or_default(),
                "ca_prv": decode_of("prv").unwrap_or_default(),
                "revoked": planned.revoked.iter().map(|(crt, reason)| json!({"crt": crt, "reason": reason})).collect::<Vec<_>>(),
                "serial": planned.serial,
                "lifetime": planned.lifetime,
            });
            let signed = trust(&state, "crl", &input)?;
            for (key, message) in signed.get("validations").and_then(Value::as_object).into_iter().flatten() {
                let message = crate::php::string(message);
                validations.insert(key.clone(), json!(catalog.gettext(&message)));
            }
            if !validations.is_empty() {
                config.unlock()?;
                return Ok(json!({"status": "failed", "validations": validations}));
            }
            let mut document = planned.document;
            if method == "internal" {
                if let Node::Element(crl) = &mut document.root.children[planned.crl_index] {
                    set_child(crl, "text", &crate::php::string(&signed["text"]));
                }
            }
            config.document = document;
            config.save(&revision)?;
            let _ = state.configd.run_detached("system trust crl");
            Ok(json!({"status": "saved"}))
        })
        .await;
        match answer {
            Ok(Ok(value)) => json_reply(value),
            _ => Reply::Json(
                StatusCode::INTERNAL_SERVER_ERROR,
                json!({"status": "failed"}),
            ),
        }
    })
}

fn del(call: Call) -> Action {
    Box::pin(async move {
        let caref = param(&call);
        if call.method != Method::POST || caref.is_empty() {
            return json_reply(json!({"status": "failed"}));
        }
        if let Some(refused) = read_only_refusal(&call) {
            return refused;
        }
        let state = Arc::clone(&call.state);
        let revision = call.revision(None);
        let answer = tokio::task::spawn_blocking(move || -> Result<Value, ferrowall_model::Error> {
            let mut config = Config::open(&state.config_path)?;
            config.lock()?;
            let before = config.document.root.children.len();
            config.document.root.children.retain(
                |node| !matches!(node, Node::Element(crl) if crl.name == "crl" && text(crl, "caref") == caref),
            );
            if config.document.root.children.len() == before {
                config.unlock()?;
                return Ok(json!({"status": "not found"}));
            }
            config.save(&revision)?;
            let _ = state.configd.run_detached("system trust crl");
            Ok(json!({"status": "deleted"}))
        })
        .await;
        match answer {
            Ok(Ok(value)) => json_reply(value),
            _ => Reply::Json(
                StatusCode::INTERNAL_SERVER_ERROR,
                json!({"status": "failed"}),
            ),
        }
    })
}

fn raw_dump(call: Call) -> Action {
    Box::pin(async move {
        let caref = param(&call);
        let catalog = call.catalog.clone();
        let answer = with_config(&call, move |state, doc| {
            let crl = crl_of(doc, &caref, &catalog);
            let text = crl["crl"]["text"].as_str().unwrap_or_default().to_string();
            if text.is_empty() {
                return json!([]);
            }
            trust(state, "dump", &json!({"crl": text})).unwrap_or(json!([]))
        })
        .await;
        json_reply(answer.unwrap_or(json!([])))
    })
}

/// `getOcspInfoDataAction($caref)`: the OCSP responder's index of the CA's certificates.
fn ocsp_info(call: Call) -> Action {
    Box::pin(async move {
        let caref = param(&call);
        let answer = with_config(&call, move |state, doc| {
            let mut revoked = Map::new();
            for crl in doc.root.children_named("crl").filter(|crl| text(crl, "caref") == caref) {
                for cert in crl.children_named("cert") {
                    let time = text(cert, "revoke_time");
                    if !time.is_empty() {
                        revoked.insert(text(cert, "refid"), json!(time));
                    }
                }
            }
            let certs: Vec<Value> = doc
                .root
                .children_named("cert")
                .filter(|cert| text(cert, "caref") == caref)
                .map(|cert| json!({"refid": text(cert, "refid"), "crt": decoded(&text(cert, "crt"))}))
                .collect();
            trust(state, "ocsp", &json!({"certs": certs, "revoked": revoked})).unwrap_or(json!({"payload": ""}))
        })
        .await;
        json_reply(answer.unwrap_or(json!({"payload": ""})))
    })
}
