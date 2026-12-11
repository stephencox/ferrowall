//! `controllers/OPNsense/Trust/Api/CertController.php`: the certificates. Each method of
//! `setBaseHook()` runs through the Trust helper: an internal certificate is made and signed
//! (its key kept, or handed back once when it stays with the browser), a signing request is
//! made, an import is checked, a request's certificate is verified, a request is signed, a
//! certificate is reissued from its key. The signing CA's serial goes back into the config
//! as `Store` counted it, and the certificate is linked to its issuer (`linkCaRefs()`).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use ferrowall_model::{Document, Element};
use hyper::{Method, StatusCode};
use serde_json::{json, Map, Value};

use super::ca::{
    base64, ca_info, ca_list, certificate_error, compare_issuer, dn, field, helper_failure,
    json_reply, param, parse_all, put, read_model, Action, CA, CERT,
};
use super::helper::trust;
use crate::base::api_mutable_model_controller_base::{check_value_in_use, Failure, Hooked, Saving};
use crate::mvc::router::{Call, Endpoints, Reply};

/// A key made for the browser only (`private_key_location` "local"), by the item it was made
/// for, until the add answers it (`$this->response_priv_key`).
static BROWSER_KEYS: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

pub fn routes(api: &mut Endpoints) {
    api.route("trust", "cert", "search", search);
    api.route("trust", "cert", "get", |call| {
        let uuid = param(&call, 0);
        Box::pin(CERT.get_base(call, "cert", "cert", uuid))
    });
    api.route("trust", "cert", "add", add);
    api.route("trust", "cert", "set", set);
    api.route("trust", "cert", "del", del);
    api.route("trust", "cert", "ca_info", ca_info);
    api.route("trust", "cert", "raw_dump", raw_dump);
    api.route("trust", "cert", "ca_list", ca_list);
    api.route("trust", "cert", "user_list", user_list);
    api.route("trust", "cert", "generate_file", generate_file);
}

/// A request value as a list (`$this->request->get($name)`): a list as it is, else none.
fn listed(call: &Call, name: &str) -> Vec<String> {
    match call.post.get(name) {
        Some(Value::Array(items)) => items.iter().map(crate::php::string).collect(),
        Some(Value::String(text)) if !text.is_empty() => vec![text.clone()],
        _ => Vec::new(),
    }
}

/// `searchAction()`: optionally only the certificates of some CAs (`carefs`) or of some
/// users (`user`, by common name).
fn search(call: Call) -> Action {
    let carefs = listed(&call, "carefs");
    let users = listed(&call, "user");
    Box::pin(CERT.search_base_with(call, "cert", move |record| {
        let caref = field(record, "caref");
        let match_ca = carefs.is_empty()
            || caref
                .split(',')
                .any(|ref_| carefs.iter().any(|wanted| wanted == ref_));
        let match_user = users.is_empty() || users.contains(&field(record, "commonname"));
        match_ca && match_user
    }))
}

fn saving() -> Saving {
    Saving {
        hook: Some(cert_hook),
        audit: None,
    }
}

fn add(call: Call) -> Action {
    Box::pin(async move {
        let reply = CERT.add_base_with(call, "cert", "cert", saving()).await;
        let Reply::Json(status, mut answer) = reply else {
            return reply;
        };
        let uuid = answer
            .get("uuid")
            .map(crate::php::string)
            .unwrap_or_default();
        let key = BROWSER_KEYS
            .lock()
            .ok()
            .and_then(|mut keys| keys.as_mut()?.remove(&uuid));
        if status == StatusCode::OK && answer.get("result") == Some(&json!("saved")) {
            if let Some(key) = key.filter(|key| !key.is_empty()) {
                answer["private_key"] = json!(key);
            }
        }
        Reply::Json(status, answer)
    })
}

fn set(call: Call) -> Action {
    let uuid = param(&call, 0);
    Box::pin(CERT.set_base_with(call, "cert", "cert", uuid, saving()))
}

/// `delAction($uuids)` (26.7.11: a list): refused while anything but a user or the list
/// itself refers to any of them.
fn del(call: Call) -> Action {
    let uuids = param(&call, 0).unwrap_or_default();
    Box::pin(async move {
        if call.method != Method::POST || uuids.is_empty() {
            return json_reply(json!({"status": "failed"}));
        }
        CERT.edit(call, move |edit| {
            let (model, document, _, call, _) = edit.parts();
            for uuid in uuids.split(',') {
                let refid = model
                    .get_node_by_reference(&format!("cert.{uuid}"))
                    .map(|node| field(node, "refid"));
                if let Some(refid) = refid {
                    check_value_in_use(
                        document,
                        &call.catalog,
                        &refid,
                        false,
                        false,
                        &["cert", "system.user"],
                        None,
                    )?;
                }
            }
            edit.del_base("cert", &uuids)
        })
        .await
    })
}

/// `CertificateContainerField::extns()`: the alternative names as `subjectAltName`, and
/// (26.7.10) an OCSP URI as `authorityInfoAccess`.
fn extns(item: &ferrowall_model::fields::Field) -> Map<String, Value> {
    let mut names = Vec::new();
    for topic in ["DNS", "IP", "email", "URI"] {
        let value = field(item, &format!("altnames_{}", topic.to_lowercase()));
        if value.trim().is_empty() {
            continue;
        }
        names.extend(
            value
                .split('\n')
                .filter(|line| !line.is_empty())
                .map(|line| format!("{topic}:{line}")),
        );
    }
    let mut extns = Map::new();
    if !names.is_empty() {
        extns.insert("subjectAltName".into(), json!(names.join(",")));
    }
    let ocsp_uri = field(item, "ocsp_uri");
    if !ocsp_uri.is_empty() {
        extns.insert(
            "authorityInfoAccess".into(),
            json!(format!("OCSP;URI:{ocsp_uri}")),
        );
    }
    extns
}

/// The signing CA's serial as `Store` left it, saved with the certificate (PHP saves the
/// whole config `Store` changed).
fn keep_serial(document: &mut Document, caref: &str, answer: &Value) {
    let Some(serial) = answer.get("serial").and_then(Value::as_str) else {
        return;
    };
    if caref.is_empty() {
        return;
    }
    for node in &mut document.root.children {
        let ferrowall_model::Node::Element(ca) = node else {
            continue;
        };
        if ca.name != "ca" || ca.child("refid").map(Element::text).as_deref() != Some(caref) {
            continue;
        }
        crate::www::legacy::set(ca, "serial", serial);
    }
}

fn text_of(answer: &Value, name: &str) -> String {
    answer.get(name).map(crate::php::string).unwrap_or_default()
}

/// `$error = $data['error'] ?? ''`, thrown as the page's certificate error.
fn helper_error(answer: &Value) -> Failure {
    Failure::User {
        message: text_of(answer, "error"),
        title: "Certificate error".into(),
    }
}

/// `setBaseHook()`.
fn cert_hook(hooked: &mut Hooked) -> Result<(), Failure> {
    let reference = hooked.reference.to_string();
    let node = node_mut(hooked, &reference)?;
    if field(node, "refid").is_empty() {
        put(node, "refid", &crate::php::uniqid());
    }
    let prv_payload = field(node, "prv_payload");
    if !prv_payload.is_empty() {
        let keys = super::split_certs(&prv_payload).len();
        if keys > 1 {
            return Err(super::ca::sections_error(
                "Only a single private key is allowed (found %d sections)",
                keys,
                hooked.call,
            ));
        }
        put(node, "prv", &base64(&prv_payload));
    }
    let crt_payload = field(node, "crt_payload");
    if !crt_payload.is_empty() {
        let sections = super::split_certs(&crt_payload).len();
        if sections != 1 {
            return Err(super::ca::sections_error(
                "Only a single certificate is allowed (found %d sections)",
                sections,
                hooked.call,
            ));
        }
    }
    let node = node_mut(hooked, &reference)?.clone();
    let get = |name: &str| field(&node, name);
    let caref = get("caref");
    let request = |extra: Value| -> Value {
        let mut input = json!({
            "key_type": get("key_type"),
            "lifetime": get("lifetime"),
            "digest": get("digest"),
            "caref": caref,
            "x509_extensions": get("cert_type"),
            "extns": extns(&node),
        });
        for (key, value) in extra.as_object().into_iter().flatten() {
            input[key] = value.clone();
        }
        input
    };
    let state = hooked.state;
    match get("action").as_str() {
        "internal" => {
            let input = request(json!({"dn": dn(&node)}));
            let local = get("private_key_location") == "local";
            internal(hooked, &reference, &caref, &input, local)?;
        }
        "external" => {
            let input =
                request(json!({"dn": dn(&node), "caref": false, "x509_extensions": "v3_req"}));
            let data = trust(state, "create", &input).map_err(|err| helper_failure(&err))?;
            let csr = text_of(&data, "csr");
            if csr.is_empty() {
                return Err(helper_error(&data));
            }
            let item = node_mut(hooked, &reference)?;
            put(item, "csr", &base64(&csr));
            put(item, "prv", &base64(&text_of(&data, "prv")));
        }
        "import" => import(hooked, &reference, &get("crt_payload"), &get("prv_payload"))?,
        "import_csr" => import_csr(hooked, &reference, &get("crt_payload"))?,
        "sign_csr" => {
            let csr = get("csr_payload");
            let data = trust(state, "sign", &request(json!({"csr": csr})))
                .map_err(|err| helper_failure(&err))?;
            keep_serial(hooked.document, &caref, &data);
            let crt = text_of(&data, "crt");
            if crt.is_empty() {
                return Err(helper_error(&data));
            }
            let item = node_mut(hooked, &reference)?;
            put(item, "crt", &base64(&crt));
            put(item, "csr", &base64(&csr));
        }
        "reissue" => {
            let input = request(json!({"dn": dn(&node), "prv": get("prv_payload")}));
            let data = trust(state, "reissue", &input).map_err(|err| helper_failure(&err))?;
            keep_serial(hooked.document, &caref, &data);
            let crt = text_of(&data, "crt");
            if crt.is_empty() {
                return Err(helper_error(&data));
            }
            put(node_mut(hooked, &reference)?, "crt", &base64(&crt));
        }
        "manual" => {
            let crt = get("crt_payload");
            if !crt.is_empty() {
                put(node_mut(hooked, &reference)?, "crt", &base64(&crt));
            }
        }
        _ => {}
    }
    link_ca_refs(hooked, &reference)
}

/// The internal path: a key and a certificate made, the key stored, or handed back once
/// when it stays with the browser.
fn internal(
    hooked: &mut Hooked,
    reference: &str,
    caref: &str,
    input: &Value,
    local: bool,
) -> Result<(), Failure> {
    let data = trust(hooked.state, "create", input).map_err(|err| helper_failure(&err))?;
    keep_serial(hooked.document, caref, &data);
    let (crt, prv) = (text_of(&data, "crt"), text_of(&data, "prv"));
    if crt.is_empty() || prv.is_empty() {
        return Err(helper_error(&data));
    }
    let item = node_mut(hooked, reference)?;
    put(item, "crt", &base64(&crt));
    if local {
        // Only in the answer: the key isn't stored.
        put(item, "prv_payload", &prv);
        let uuid = reference.rsplit('.').next().unwrap_or_default().to_string();
        if let Ok(mut keys) = BROWSER_KEYS.lock() {
            keys.get_or_insert_with(HashMap::new).insert(uuid, prv);
        }
    } else {
        put(item, "prv", &base64(&prv));
    }
    Ok(())
}

/// The path for a request's certificate: it must verify against what the system trusts.
fn import_csr(hooked: &mut Hooked, reference: &str, crt: &str) -> Result<(), Failure> {
    let verified =
        trust(hooked.state, "verify", &json!({"cert": crt})).map_err(|err| helper_failure(&err))?;
    if verified.get("exit_status") == Some(&json!(0)) {
        put(node_mut(hooked, reference)?, "crt", &base64(crt));
        return Ok(());
    }
    // "try to grab some useful feedback from stderr"
    let stderr = text_of(&verified, "stderr");
    let parts: Vec<&str> = stderr.split('\n').collect();
    let detail = if parts.len() > 2 { parts[1] } else { "" };
    Err(Failure::User {
        message: ferrowall_model::sprintf(
            hooked
                .call
                .catalog
                .gettext("Invalid X509 certificate provided : %s"),
            &[detail],
        ),
        title: "Certificate error".into(),
    })
}

fn node_mut<'a>(
    hooked: &'a mut Hooked,
    reference: &str,
) -> Result<&'a mut ferrowall_model::fields::Field, Failure> {
    hooked
        .model
        .get_node_by_reference_mut(reference)
        .ok_or_else(|| Failure::Other(ferrowall_model::Error::Model(format!("no {reference}"))))
}

/// The import path: the certificate, the key, and that they belong together.
fn import(hooked: &mut Hooked, reference: &str, crt: &str, prv: &str) -> Result<(), Failure> {
    let has_key = !prv.trim().is_empty();
    let pair = if has_key {
        vec![[crt, prv]]
    } else {
        Vec::new()
    };
    let answer = trust(
        hooked.state,
        "parse",
        &json!({"x509": [crt], "key": if has_key { vec![prv] } else { Vec::new() }, "pair": pair}),
    )
    .map_err(|err| helper_failure(&err))?;
    if !answer["x509"][0].is_object() {
        return Err(certificate_error(
            "Invalid X509 certificate provided",
            hooked.call,
        ));
    }
    put(node_mut(hooked, reference)?, "crt", &base64(crt));
    if has_key {
        if answer["key"][0] != json!(true) {
            return Err(certificate_error(
                "Invalid private key provided: cannot parse private key data",
                hooked.call,
            ));
        }
        if answer["pair"][0] != json!(true) {
            return Err(certificate_error(
                "Invalid private key provided: private key does not match certificate data",
                hooked.call,
            ));
        }
    }
    Ok(())
}

/// `$this->getModel()->linkCaRefs($node->refid)`: this certificate's issuer by subject.
fn link_ca_refs(hooked: &mut Hooked, reference: &str) -> Result<(), Failure> {
    let node = node_mut(hooked, reference)?;
    let crt = field(node, "crt_payload");
    let crt = if crt.is_empty() {
        super::ca::decoded(&field(node, "crt"))
    } else {
        crt
    };
    if crt.is_empty() {
        return Ok(());
    }
    let ca_model = CA.load(hooked.state, hooked.ctx).map_err(Failure::Other)?;
    let cas: Vec<(String, String, String)> = ca_model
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
    let mut pems = vec![crt];
    pems.extend(cas.iter().map(|(_, _, pem)| pem.clone()));
    let (parsed, _) = parse_all(hooked.state, &pems, "")?;
    let Some(cert) = &parsed[0] else {
        return Ok(());
    };
    let mut subjects: Vec<(String, Value, String)> = cas
        .iter()
        .zip(&parsed[1..])
        .filter_map(|((_, refid, _), found)| {
            let subject = found.as_ref()?["subject"].clone();
            let count = subject.as_object().map_or(0, Map::len);
            Some((format!("{count:04}-{refid}"), subject, refid.clone()))
        })
        .collect();
    subjects.sort_by(|a, b| b.0.cmp(&a.0));
    if let Some((_, _, refid)) = subjects
        .iter()
        .find(|(_, subject, _)| compare_issuer(subject, &cert["issuer"]))
    {
        put(node_mut(hooked, reference)?, "caref", refid);
    }
    Ok(())
}

fn raw_dump(call: Call) -> Action {
    let uuid = param(&call, 0);
    Box::pin(read_model(CERT, call, move |state, model| {
        let node = uuid
            .as_ref()
            .and_then(|uuid| model.get_node_by_reference(&format!("cert.{uuid}")));
        let (crt, csr) = node
            .map(|node| (field(node, "crt_payload"), field(node, "csr_payload")))
            .unwrap_or_default();
        let input = if !crt.is_empty() {
            json!({"x509": crt})
        } else if !csr.is_empty() {
            json!({"csr": csr})
        } else {
            return Ok(json!([]));
        };
        trust(state, "dump", &input).map_err(|err| helper_failure(&err))
    }))
}

/// `userListAction()`: the users, for a caller who may manage them.
fn user_list(call: Call) -> Action {
    Box::pin(async move {
        if call.method != Method::GET {
            return json_reply(json!([]));
        }
        let state = Arc::clone(&call.state);
        let user = call
            .user
            .as_ref()
            .map(|user| user.name.clone())
            .unwrap_or_default();
        let remote = call.remote;
        let answer = tokio::task::spawn_blocking(move || {
            let doc = ferrowall_model::Config::open(&state.config_path)
                .ok()?
                .document;
            let allowed = user == "root"
                || state
                    .acl()
                    .is_page_accessible(&doc, &user, remote, "/api/auth/user", false);
            if !allowed {
                return Some(json!([]));
            }
            let rows: Vec<Value> = doc
                .root
                .child("system")
                .into_iter()
                .flat_map(|system| system.children_named("user"))
                .filter_map(|user| Some(json!({"name": user.child("name")?.text()})))
                .collect();
            let count = rows.len();
            Some(json!({"rows": rows, "count": count}))
        })
        .await
        .ok()
        .flatten();
        json_reply(answer.unwrap_or(json!([])))
    })
}

fn generate_file(call: Call) -> Action {
    let uuid = param(&call, 0).unwrap_or_default();
    let kind = param(&call, 1).unwrap_or_else(|| "crt".into());
    let passphrase = call
        .post
        .get("password")
        .map(crate::php::string)
        .unwrap_or_default();
    Box::pin(async move {
        if call.method != Method::POST || uuid.is_empty() {
            return json_reply(json!({"status": "failed"}));
        }
        let missing = call.catalog.gettext("Missing certificate").to_string();
        read_model(CERT, call, move |state, model| {
            let node = model.get_node_by_reference(&format!("cert.{uuid}"));
            let mut result = json!({"status": "failed", "descr": node.map(|node| field(node, "descr")).unwrap_or_default()});
            let Some(node) = node.filter(|node| !(field(node, "crt_payload").is_empty() && field(node, "csr_payload").is_empty())) else {
                result["error"] = json!(missing);
                return Ok(result);
            };
            match kind.as_str() {
                "csr" | "crt" | "prv" => {
                    result["status"] = json!("ok");
                    result["payload"] = json!(field(node, &format!("{kind}_payload")));
                }
                "pkcs12" => {
                    let input = json!({
                        "certificate": field(node, "crt_payload"),
                        "private_key": field(node, "prv_payload"),
                        "friendly_name": field(node, "descr"),
                        "passphrase": passphrase,
                        "caref": field(node, "caref"),
                    });
                    let exported = trust(state, "pkcs12", &input).map_err(|err| helper_failure(&err))?;
                    match exported.get("payload").and_then(Value::as_str).filter(|payload| !payload.is_empty()) {
                        Some(payload) => {
                            result["payload_b64"] = json!(payload);
                            result["status"] = json!("ok");
                        }
                        None => result["error"] = json!(text_of(&exported, "error")),
                    }
                }
                _ => {}
            }
            Ok(result)
        })
        .await
    })
}
