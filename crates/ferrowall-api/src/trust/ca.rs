//! `controllers/OPNsense/Trust/Api/CaController.php`: the authorities. A new internal CA
//! (or OCSP signer) is made by the Trust helper's `create` (OPNsense's `Store::createCert()`),
//! its issuer's serial taken from the helper; an imported one is checked and linked to its
//! issuer and subjects, and the certificates relinked (`Cert::linkCaRefs()`). Each change is
//! followed by `system trust configure`.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use base64::Engine;
use ferrowall_model::{Document, Element};
use hyper::{Method, StatusCode};
use serde_json::{json, Map, Value};

use super::helper::trust;
use crate::base::api_mutable_model_controller_base::{
    check_value_in_use, Failure, Hooked, ModelController, Saving,
};
use crate::mvc::router::{Call, Endpoints, Reply};

pub(crate) const CA: ModelController = ModelController {
    class: r"OPNsense\Trust\Ca",
    name: "ca",
    save_requires_admin: false,
};

pub(super) const CERT: ModelController = ModelController {
    class: r"OPNsense\Trust\Cert",
    name: "cert",
    save_requires_admin: false,
};

pub(super) type Action = Pin<Box<dyn Future<Output = Reply> + Send>>;

pub fn routes(api: &mut Endpoints) {
    api.route("trust", "ca", "search", |call| {
        Box::pin(CA.search_base(call, "ca", None, None))
    });
    api.route("trust", "ca", "get", |call| {
        let uuid = param(&call, 0);
        Box::pin(CA.get_base(call, "ca", "ca", uuid))
    });
    api.route("trust", "ca", "add", add);
    api.route("trust", "ca", "set", set);
    api.route("trust", "ca", "del", del);
    api.route("trust", "ca", "ca_info", ca_info);
    api.route("trust", "ca", "raw_dump", raw_dump);
    api.route("trust", "ca", "ca_list", ca_list);
    api.route("trust", "ca", "generate_file", generate_file);
}

pub(super) fn param(call: &Call, index: usize) -> Option<String> {
    call.route.params.get(index).cloned()
}

pub(super) fn base64(text: &str) -> String {
    base64::engine::general_purpose::STANDARD.encode(text.as_bytes())
}

pub(super) fn decoded(text: &str) -> String {
    crate::php::base64_decode(text)
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .unwrap_or_default()
}

/// `$response['result'] != 'failed'` of an answer that came (a `UserException` never does).
pub(super) fn saved(reply: &Reply) -> bool {
    matches!(reply, Reply::Json(status, answer)
        if *status == StatusCode::OK && answer.get("result") != Some(&json!("failed")))
}

/// `configdRun('system trust configure', true)`: not waited for.
pub(super) async fn configure(state: Arc<crate::AppState>) {
    let _ =
        tokio::task::spawn_blocking(move || state.configd.run_detached("system trust configure"))
            .await;
}

pub(super) fn php_empty(text: &str) -> bool {
    text.is_empty() || text == "0"
}

/// A reading action over the CA model loaded from the current config.
pub(super) async fn read_model(
    controller: ModelController,
    call: Call,
    work: impl FnOnce(&crate::AppState, &ferrowall_model::Model) -> Result<Value, Failure>
        + Send
        + 'static,
) -> Reply {
    ModelController::run(call, move |state, call| {
        let doc = ferrowall_model::Config::open(&state.config_path)?.document;
        crate::base::api_mutable_model_controller_base::with_context(
            state,
            &doc,
            &call.catalog,
            |ctx| {
                let model = controller.load(state, ctx)?;
                work(state, &model)
            },
        )
    })
    .await
}

async fn read(
    call: Call,
    work: impl FnOnce(&crate::AppState, &ferrowall_model::Model) -> Result<Value, Failure>
        + Send
        + 'static,
) -> Reply {
    read_model(CA, call, work).await
}

fn saving() -> Saving {
    Saving {
        hook: Some(ca_hook),
        audit: None,
    }
}

fn add(call: Call) -> Action {
    let state = Arc::clone(&call.state);
    Box::pin(async move {
        let reply = CA.add_base_with(call, "ca", "ca", saving()).await;
        if saved(&reply) {
            configure(state).await;
        }
        reply
    })
}

fn set(call: Call) -> Action {
    let uuid = param(&call, 0);
    let state = Arc::clone(&call.state);
    Box::pin(async move {
        let reply = CA.set_base_with(call, "ca", "ca", uuid, saving()).await;
        if saved(&reply) {
            configure(state).await;
        }
        reply
    })
}

/// `delAction($uuids)` (26.7.11): POST only; refused (`CA in use`) while anything but the
/// listed CAs themselves refers to one of them, then all removed and the trust store
/// configured.
fn del(call: Call) -> Action {
    let uuids = param(&call, 0).unwrap_or_default();
    let state = Arc::clone(&call.state);
    Box::pin(async move {
        if call.method != Method::POST {
            return Reply::Json(StatusCode::OK, json!({"result": "failed"}));
        }
        let reply = CA
            .edit(call, move |edit| {
                let (model, document, _, call, _) = edit.parts();
                let mut refs = Vec::new();
                let mut exclude = Vec::new();
                for uuid in uuids.split(',').filter(|_| !uuids.is_empty()) {
                    let Some(node) = model.get_node_by_reference(&format!("ca.{uuid}")) else {
                        continue;
                    };
                    let refid = field(node, "refid");
                    if php_empty(&refid) {
                        continue;
                    }
                    refs.push(refid);
                    // The targeted items themselves don't count as uses.
                    exclude.push(format!("ca.{uuid}"));
                }
                let exclude: Vec<&str> = exclude.iter().map(String::as_str).collect();
                check_value_in_use(
                    document,
                    &call.catalog,
                    &refs.join(","),
                    false,
                    false,
                    &exclude,
                    Some(call.catalog.gettext("CA in use")),
                )?;
                edit.del_base("ca", &uuids)
            })
            .await;
        if matches!(reply, Reply::Json(status, _) if status == StatusCode::OK) {
            configure(state).await;
        }
        reply
    })
}

pub(super) fn field(item: &ferrowall_model::fields::Field, name: &str) -> String {
    item.child(name)
        .map(ferrowall_model::fields::Field::display)
        .unwrap_or_default()
}

/// `CaContainerField::dn()`.
pub(super) fn dn(item: &ferrowall_model::fields::Field) -> Map<String, Value> {
    [
        ("country", "countryName"),
        ("state", "stateOrProvinceName"),
        ("city", "localityName"),
        ("organization", "organizationName"),
        ("organizationalunit", "organizationalUnitName"),
        ("email", "emailAddress"),
        ("commonname", "commonName"),
    ]
    .into_iter()
    .filter_map(|(source, target)| {
        let value = field(item, source);
        (!php_empty(&value)).then(|| (target.to_string(), json!(value)))
    })
    .collect()
}

/// `compare_issuer($subject, $issuer)`: every value of the subject is one of the issuer's.
pub(super) fn compare_issuer(subject: &Value, issuer: &Value) -> bool {
    let values = |names: &Value| -> Vec<Value> {
        names
            .as_object()
            .map(|names| names.values().cloned().collect())
            .unwrap_or_default()
    };
    let issuer = values(issuer);
    values(subject).iter().all(|value| issuer.contains(value))
}

pub(super) fn certificate_error(message: &str, call: &Call) -> Failure {
    Failure::User {
        message: call.catalog.gettext(message).to_string(),
        title: "Certificate error".into(),
    }
}

/// A "Certificate error" naming how many sections a payload has.
pub(super) fn sections_error(message: &str, sections: usize, call: &Call) -> Failure {
    Failure::User {
        message: ferrowall_model::sprintf(call.catalog.gettext(message), &[&sections.to_string()]),
        title: "Certificate error".into(),
    }
}

pub(super) fn helper_failure(err: &ferrowall_model::Error) -> Failure {
    Failure::Other(ferrowall_model::Error::Model(err.to_string()))
}

/// `setBaseHook()`.
fn ca_hook(hooked: &mut Hooked) -> Result<(), Failure> {
    let reference = hooked.reference.to_string();
    let uuid = reference.rsplit('.').next().unwrap_or_default().to_string();
    let node = hooked
        .model
        .get_node_by_reference_mut(&reference)
        .ok_or_else(|| Failure::Other(ferrowall_model::Error::Model(format!("no {reference}"))))?;
    if field(node, "refid").is_empty() {
        put(node, "refid", &crate::php::uniqid());
    }
    let prv_payload = field(node, "prv_payload");
    if !prv_payload.is_empty() {
        put(node, "prv", &base64(&prv_payload));
    }
    match field(node, "action").as_str() {
        "internal" | "ocsp" => create(hooked, &reference),
        "existing" => import(hooked, &uuid),
        _ => Ok(()),
    }
}

pub(super) fn put(item: &mut ferrowall_model::fields::Field, name: &str, value: &str) {
    if let Some(child) = item.child_mut(name) {
        child.set_value(value);
    }
}

/// The internal and OCSP paths: `Store::createCert()` through the helper.
fn create(hooked: &mut Hooked, reference: &str) -> Result<(), Failure> {
    let node = hooked
        .model
        .get_node_by_reference(reference)
        .expect("the node");
    let action = field(node, "action");
    let mut extns = Map::new();
    let ocsp_uri = field(node, "ocsp_uri");
    if !ocsp_uri.is_empty() {
        extns.insert(
            "authorityInfoAccess".into(),
            json!(format!("OCSP;URI:{ocsp_uri}")),
        );
    }
    let caref = field(node, "caref");
    let input = json!({
        "key_type": field(node, "key_type"),
        "lifetime": field(node, "lifetime"),
        "dn": dn(node),
        "digest": field(node, "digest"),
        "caref": caref,
        "x509_extensions": if action == "internal" { "v3_ca" } else { "ocsp" },
        "extns": extns,
    });
    let data = trust(hooked.state, "create", &input).map_err(|err| helper_failure(&err))?;
    if !caref.is_empty() {
        if let Some(serial) = data.get("serial").and_then(Value::as_str) {
            let issuer = hooked
                .model
                .get_node_by_reference("ca")
                .and_then(|array| {
                    array
                        .items()
                        .find(|(_, item)| field(item, "refid") == caref)
                })
                .map(|(key, _)| key.to_string());
            if let Some(issuer) =
                issuer.and_then(|key| hooked.model.get_node_by_reference_mut(&format!("ca.{key}")))
            {
                put(issuer, "serial", serial);
            }
        }
    }
    let text = |name: &str| data.get(name).map(crate::php::string).unwrap_or_default();
    let (crt, prv) = (text("crt"), text("prv"));
    if crt.is_empty() || prv.is_empty() {
        return Err(Failure::User {
            message: text("error"),
            title: "Certificate error".into(),
        });
    }
    let node = hooked
        .model
        .get_node_by_reference_mut(reference)
        .expect("the node");
    put(node, "crt", &base64(&crt));
    put(node, "prv", &base64(&prv));
    Ok(())
}

/// The import path: the certificate and key checked, then the links to and from the other
/// CAs, then the certificates' (`Cert::linkCaRefs()`), the certificates saved with it.
fn import(hooked: &mut Hooked, uuid: &str) -> Result<(), Failure> {
    let reference = format!("ca.{uuid}");
    let node = hooked
        .model
        .get_node_by_reference(&reference)
        .expect("the node");
    let crt_payload = field(node, "crt_payload");
    let prv_payload = field(node, "prv_payload");
    let node_refid = field(node, "refid");
    // One parse for everything the path reads: this certificate, every CA's, every
    // certificate's (for the relinking), and the key.
    let cas: Vec<(String, String, String)> = hooked
        .model
        .get_node_by_reference("ca")
        .into_iter()
        .flat_map(|array| array.items())
        .map(|(key, item)| {
            (
                key.to_string(),
                field(item, "refid"),
                field(item, "crt_payload"),
            )
        })
        .collect();
    let mut cert_model = CERT
        .load(hooked.state, hooked.ctx)
        .map_err(Failure::Other)?;
    let certs: Vec<(String, String)> = cert_model
        .get_node_by_reference("cert")
        .into_iter()
        .flat_map(|array| array.items())
        .map(|(key, item)| (key.to_string(), field(item, "crt_payload")))
        .collect();
    let sections = super::split_certs(&crt_payload).len();
    if sections != 1 {
        return Err(sections_error(
            "Only a single certificate is allowed (found %d sections)",
            sections,
            hooked.call,
        ));
    }
    let mut pems = vec![crt_payload.clone()];
    pems.extend(cas.iter().map(|(_, _, pem)| pem.clone()));
    pems.extend(certs.iter().map(|(_, pem)| pem.clone()));
    let (parsed, key_reads) = parse_all(hooked.state, &pems, &prv_payload)?;
    let Some(x509) = parsed[0].clone() else {
        return Err(certificate_error(
            "Invalid X509 certificate provided",
            hooked.call,
        ));
    };
    put(
        hooked
            .model
            .get_node_by_reference_mut(&reference)
            .expect("the node"),
        "crt",
        &base64(&crt_payload),
    );
    if key_reads == Some(false) {
        return Err(certificate_error(
            "Invalid private key provided",
            hooked.call,
        ));
    }
    let keys = super::split_certs(&prv_payload).len();
    if keys > 1 {
        return Err(sections_error(
            "Only a single private key is allowed (found %d sections)",
            keys,
            hooked.call,
        ));
    }
    let ca_parsed = &parsed[1..=cas.len()];
    if x509["issuer"] != x509["subject"] {
        for ((key, refid, _), found) in cas.iter().zip(ca_parsed) {
            let Some(other) = found else { continue };
            if compare_issuer(&other["subject"], &x509["issuer"]) {
                let node = hooked
                    .model
                    .get_node_by_reference_mut(&reference)
                    .expect("the node");
                put(node, "caref", refid);
            } else if other["issuer"] == x509["subject"] {
                if let Some(ca) = hooked.model.get_node_by_reference_mut(&format!("ca.{key}")) {
                    put(ca, "caref", &node_refid);
                }
            }
        }
    }
    link_ca_refs(
        &mut cert_model,
        &cas,
        ca_parsed,
        &certs,
        &parsed[1 + cas.len()..],
    );
    cert_model
        .serialize_to_config(hooked.document, hooked.ctx, false, true)
        .map_err(Failure::Other)?;
    Ok(())
}

/// Each of `pems` parsed (`None` for an empty or unreadable one), and whether `prv` reads as
/// a private key (`None` when there is none to check), in one call to the helper.
pub(super) fn parse_all(
    state: &crate::AppState,
    pems: &[String],
    prv: &str,
) -> Result<(Vec<Option<Value>>, Option<bool>), Failure> {
    let wanted: Vec<&String> = pems.iter().filter(|pem| !pem.is_empty()).collect();
    let keys: Vec<&str> = if prv.trim().is_empty() {
        Vec::new()
    } else {
        vec![prv]
    };
    let answer = trust(state, "parse", &json!({"x509": wanted, "key": keys}))
        .map_err(|err| helper_failure(&err))?;
    let mut answers = answer["x509"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter();
    let parsed = pems
        .iter()
        .map(|pem| {
            if pem.is_empty() {
                None
            } else {
                answers.next().filter(Value::is_object)
            }
        })
        .collect();
    let key_reads = (!keys.is_empty()).then(|| answer["key"][0] == json!(true));
    Ok((parsed, key_reads))
}

/// `Cert::linkCaRefs()`: each certificate's issuer by the CA whose subject it matches, the
/// CAs with the longest subjects tried first.
pub(super) fn link_ca_refs(
    cert_model: &mut ferrowall_model::Model,
    cas: &[(String, String, String)],
    ca_parsed: &[Option<Value>],
    certs: &[(String, String)],
    cert_parsed: &[Option<Value>],
) {
    // `sprintf('%04d-%s', count($subject), $refid)`, sorted descending.
    let mut subjects: Vec<(String, Value, String)> = cas
        .iter()
        .zip(ca_parsed)
        .filter_map(|((_, refid, _), found)| {
            let subject = found.as_ref()?["subject"].clone();
            let count = subject.as_object().map_or(0, Map::len);
            Some((format!("{count:04}-{refid}"), subject, refid.clone()))
        })
        .collect();
    subjects.sort_by(|a, b| b.0.cmp(&a.0));
    for ((key, _), found) in certs.iter().zip(cert_parsed) {
        let Some(cert) = found else { continue };
        if let Some((_, _, refid)) = subjects
            .iter()
            .find(|(_, subject, _)| compare_issuer(subject, &cert["issuer"]))
        {
            if let Some(item) = cert_model.get_node_by_reference_mut(&format!("cert.{key}")) {
                put(item, "caref", refid);
            }
        }
    }
}

/// A CA in the config by refid: `Store::getCACertificate()`.
pub(super) fn config_ca<'a>(doc: &'a Document, caref: &str) -> Option<&'a Element> {
    doc.root
        .children_named("ca")
        .find(|ca| ca.child("refid").map(Element::text).as_deref() == Some(caref))
}

pub(super) fn json_reply(value: Value) -> Reply {
    Reply::Json(StatusCode::OK, value)
}

pub(super) fn ca_info(call: Call) -> Action {
    Box::pin(async move {
        if call.method != Method::GET {
            return json_reply(json!([]));
        }
        let caref = param(&call, 0).unwrap_or_default();
        let state = Arc::clone(&call.state);
        let answer = tokio::task::spawn_blocking(move || {
            let doc = ferrowall_model::Config::open(&state.config_path)
                .ok()?
                .document;
            let pem = decoded(
                &config_ca(&doc, &caref)?
                    .child("crt")
                    .map(Element::text)
                    .unwrap_or_default(),
            );
            let parsed = trust(&state, "parse", &json!({"x509": [pem]})).ok()?;
            parsed["x509"][0].get("parsed").cloned()
        })
        .await
        .ok()
        .flatten();
        json_reply(answer.unwrap_or(json!([])))
    })
}

fn raw_dump(call: Call) -> Action {
    let uuid = param(&call, 0);
    Box::pin(async move {
        read(call, move |state, model| {
            let pem = uuid
                .as_ref()
                .and_then(|uuid| model.get_node_by_reference(&format!("ca.{uuid}")))
                .map(|item| field(item, "crt_payload"))
                .unwrap_or_default();
            if pem.is_empty() {
                return Ok(json!([]));
            }
            trust(state, "dump", &json!({"x509": pem})).map_err(|err| helper_failure(&err))
        })
        .await
    })
}

pub(super) fn ca_list(call: Call) -> Action {
    Box::pin(async move {
        if call.method != Method::GET {
            return json_reply(json!([]));
        }
        let state = Arc::clone(&call.state);
        let rows = tokio::task::spawn_blocking(move || {
            let doc = ferrowall_model::Config::open(&state.config_path)
                .ok()?
                .document;
            Some(
                doc.root
                    .children_named("ca")
                    .filter_map(|ca| {
                        Some(json!({
                            "caref": ca.child("refid")?.text(),
                            "descr": ca.child("descr").map(Element::text).unwrap_or_default(),
                        }))
                    })
                    .collect::<Vec<_>>(),
            )
        })
        .await
        .ok()
        .flatten()
        .unwrap_or_default();
        let count = rows.len();
        json_reply(json!({"rows": rows, "count": count}))
    })
}

fn generate_file(call: Call) -> Action {
    let uuid = param(&call, 0).unwrap_or_default();
    let kind = param(&call, 1).unwrap_or_else(|| "crt".into());
    Box::pin(async move {
        if call.method != Method::POST || uuid.is_empty() {
            return json_reply(json!({"status": "failed"}));
        }
        let missing = call.catalog.gettext("Missing certificate").to_string();
        read(call, move |_, model| {
            let node = model.get_node_by_reference(&format!("ca.{uuid}"));
            let mut result = json!({"status": "failed", "descr": node.map(|node| field(node, "descr")).unwrap_or_default()});
            match node {
                Some(node) if !field(node, "crt_payload").is_empty() => {
                    if kind == "crt" {
                        result["status"] = json!("ok");
                        result["payload"] = json!(field(node, "crt_payload"));
                    } else if kind == "prv" {
                        result["status"] = json!("ok");
                        result["payload"] = json!(field(node, "prv_payload"));
                    }
                }
                _ => result["error"] = json!(missing),
            }
            Ok(result)
        })
        .await
    })
}
