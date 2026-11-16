//! System: Trust, after `Trust\Api\CaController`, `CertController` and
//! `SettingsController`: search with the `CertificatesField`/`CAsField`
//! virtual columns, get, add/set through `setBaseHook` (internal, external
//! CSR, import, import_csr, sign_csr, reissue, manual; CA internal, ocsp,
//! existing), delete with the in-use check, `ca_list`, `user_list`,
//! `ca_info`, `raw_dump`, and `generate_file` (crt, csr, prv, PKCS#12).
//! The openssl work is in `trust_store`.

use axum::response::Response;
use opn_model::{Document, Element};
use serde_json::{json, Map, Value};

use super::model::{self, Loaded, Op};
use super::trust_store::{self as store, decode_b64, encode_b64, Authority, Name, Options};
use super::{configd_detached, configd_json, param_text, reply, user_exception, value_text};
use crate::areas::Request;
use crate::App;

const CA: &str = "OPNsense/Trust/Ca.xml";
const CERT: &str = "OPNsense/Trust/Cert.xml";
const GENERAL: &str = "OPNsense/Trust/General.xml";

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    if request.module != "trust" {
        return None;
    }
    let uuid = request.arg(0).unwrap_or("");
    let post = !request.is_get;
    let (model_rel, tag) = match request.controller {
        "ca" => (CA, "ca"),
        "cert" => (CERT, "cert"),
        "settings" => (GENERAL, ""),
        _ => return None,
    };
    let value = match (request.controller, request.action) {
        ("settings", "get") => super::container_get(app, GENERAL, "trust").await,
        ("settings", "set") => super::container_set(app, request, GENERAL, "trust").await,
        ("settings", "reconfigure") => {
            if post {
                configd_detached(app, "system trust configure").await;
                configd_detached(app, "cron restart").await;
                json!({"status": "ok"})
            } else {
                json!({"status": "failed"})
            }
        }
        (_, "search") => {
            let statics = if tag == "cert" { static_children(app).await } else { Vec::new() };
            search(app, request, model_rel, tag, statics)
        }
        (_, "get") => item_nodes(app, model_rel, tag, request.arg(0)),
        (_, action @ ("add" | "set")) if post => {
            let body = request.body.cloned().unwrap_or_else(|| json!({}));
            let mut result = write(app, model_rel, tag, if action == "add" { None } else { Some(uuid) }, &body);
            // CaController add/set: `system trust configure` unless the save failed.
            if tag == "ca" && result.get("result").is_some_and(|value| value != "failed") {
                configd_detached(app, "system trust configure").await;
            }
            if action == "set" {
                if let Some(map) = result.as_object_mut() {
                    map.shift_remove("private_key");
                    map.shift_remove("uuid");
                }
            }
            result
        }
        (_, "del") => {
            if tag == "ca" {
                // CaController::delAction: delBase, then `system trust configure` either way.
                let result = if post { model::mutate(app, model_rel, tag, "", Op::Del(uuid)) } else { json!({"result": "failed"}) };
                configd_detached(app, "system trust configure").await;
                result
            } else if !post || uuid.is_empty() {
                json!({"status": "failed"})
            } else {
                let document = crate::load_config(app).ok();
                let refid = document.as_ref().and_then(|document| document.root.children_named(tag).find(|item| item.attr("uuid") == Some(uuid)).map(|item| text(item, "refid")));
                match (document.as_ref(), refid) {
                    (Some(document), Some(refid)) => match value_in_use(document, &refid, &["cert", "system.user"]) {
                        Err(message) => user_exception(&message, "Item in use by"),
                        Ok(()) => model::mutate(app, model_rel, tag, "", Op::Del(uuid)),
                    },
                    _ => model::mutate(app, model_rel, tag, "", Op::Del(uuid)),
                }
            }
        }
        ("cert" | "ca", "ca_list" | "caList") => {
            if post {
                json!([])
            } else {
                let rows: Vec<Value> = crate::load_config(app)
                    .map(|document| document.root.children_named("ca").filter(|ca| ca.child("refid").is_some()).map(|ca| json!({"caref": text(ca, "refid"), "descr": text(ca, "descr")})).collect())
                    .unwrap_or_default();
                { let count = rows.len(); json!({"rows": rows, "count": count}) }
            }
        }
        ("cert", "user_list" | "userList") => {
            if post {
                json!([])
            } else {
                let rows: Vec<Value> = crate::load_config(app).map(|document| usernames(&document).into_iter().map(|name| json!({"name": name})).collect()).unwrap_or_default();
                { let count = rows.len(); json!({"rows": rows, "count": count}) }
            }
        }
        (_, "ca_info" | "caInfo") => {
            let Ok(document) = crate::load_config(app) else { return Some(reply(json!([]))) };
            let ca = document.root.children_named("ca").find(|ca| text(ca, "refid") == uuid).map(|ca| clean_cert(&decode_b64(&text(ca, "crt"))));
            match ca.and_then(|pem| parse_x509(&pem)).filter(|_| request.is_get) {
                Some(parsed) => Value::Object(parsed),
                None => json!([]),
            }
        }
        (_, "raw_dump" | "rawDump") => {
            // getBase(): an unknown uuid gives no payload, so an empty array.
            let Ok(document) = crate::load_config(app) else { return Some(reply(json!([]))) };
            let Some(item) = document.root.children_named(tag).find(|item| item.attr("uuid") == Some(uuid)) else { return Some(reply(json!([]))) };
            let crt = decode_b64(&text(item, "crt"));
            let csr = decode_b64(&text(item, "csr"));
            if !crt.is_empty() {
                store::dump_x509(&crt)
            } else if !csr.is_empty() && tag == "cert" {
                store::dump_csr(&csr)
            } else {
                json!([])
            }
        }
        (_, "generate_file" | "generateFile") => {
            let kind = request.arg(1).unwrap_or("crt");
            let password = param_text(request, "password").unwrap_or_default();
            if !post || uuid.is_empty() {
                json!({"status": "failed"})
            } else {
                crate::load_config(app).map(|document| generate_file(&document, tag, uuid, kind, &password)).unwrap_or_else(|_| json!({"status": "failed", "descr": ""}))
            }
        }
        _ => return None,
    };
    Some(reply(value))
}

/// `generateFileAction`: payloads by type; PKCS#12 (certificates only) is
/// base64 in `payload_b64` with the authority chain added.
fn generate_file(document: &Document, tag: &str, uuid: &str, kind: &str, password: &str) -> Value {
    let item = document.root.children_named(tag).find(|item| item.attr("uuid") == Some(uuid));
    let field = |name: &str| item.map(|item| decode_b64(&text(item, name))).unwrap_or_default();
    let (crt, csr, prv) = (field("crt"), field("csr"), field("prv"));
    let descr = item.map(|item| text(item, "descr")).unwrap_or_default();
    let mut result = json!({"status": "failed", "descr": descr});
    let missing = if tag == "ca" { crt.is_empty() } else { crt.is_empty() && csr.is_empty() };
    if item.is_none() || missing {
        result["error"] = json!("Missing certificate");
        return result;
    }
    let payload = match (tag, kind) {
        ("cert", "csr") => Some(csr),
        (_, "crt") => Some(crt.clone()),
        (_, "prv") => Some(prv.clone()),
        _ => None,
    };
    if let Some(payload) = payload {
        result["status"] = json!("ok");
        result["payload"] = json!(payload);
    } else if tag == "cert" && kind == "pkcs12" {
        let caref = item.map(|item| text(item, "caref")).unwrap_or_default();
        let chain = ca_chain(document, &caref);
        match store::pkcs12(&crt, &prv, &descr, password, &chain) {
            Ok(bytes) if !bytes.is_empty() => {
                result["payload_b64"] = json!(encode_b64(&bytes));
                result["status"] = json!("ok");
            }
            Ok(_) => result["error"] = json!(""),
            Err(message) => result["error"] = json!(format!(" {message}")),
        }
    }
    result
}

/// `Store::getCaChain($caref, true)`: the authority, its issuer, ... until a loop.
fn ca_chain(document: &Document, caref: &str) -> Vec<String> {
    let mut chain: Vec<String> = Vec::new();
    let mut next = caref.to_string();
    while let Some(ca) = document.root.children_named("ca").find(|ca| ca.child("refid").is_some() && text(ca, "refid") == next) {
        let data = decode_b64(&text(ca, "crt"));
        if chain.contains(&data) {
            break;
        }
        chain.push(data);
        next = text(ca, "caref");
    }
    chain
}

/// `searchBase` over the enriched rows; certificates add the externally
/// managed ones (`system trust ext_sources`) and the `carefs`/`user` filter.
fn search(app: &App, request: &Request<'_>, model_rel: &str, tag: &str, statics: Vec<Map<String, Value>>) -> Value {
    let Ok(loaded) = Loaded::open(app, model_rel) else { return json!({"rows": [], "rowCount": 0, "total": 0, "current": 1}) };
    let context = model::Context::from_document(&loaded.real);
    let names = usernames(&loaded.real);
    let mut rows = model::rows(&loaded.model, &loaded.view, tag, &context);
    let authorities = ca_options(&loaded.real);
    for row in rows.iter_mut() {
        enrich(&loaded.real, &names, tag, row);
        model::redescribe(&loaded.model, tag, &context, row);
        // `%caref`: the issuer's description (a CertificateField of type ca).
        let caref = row.get("caref").map(value_text).unwrap_or_default();
        row.shift_remove("%caref");
        if let Some((_, descr)) = authorities.iter().find(|(refid, _)| *refid == caref) {
            row.insert("%caref".into(), json!(descr));
        }
    }
    rows.extend(statics);
    let list = |name: &str, split: bool| -> Vec<String> {
        match super::param(request, name) {
            Some(Value::Array(items)) => items.iter().map(value_text).collect(),
            Some(other) if split => value_text(&other).split(',').filter(|part| !part.is_empty()).map(str::to_string).collect(),
            Some(other) => Some(value_text(&other)).filter(|part| !part.is_empty()).into_iter().collect(),
            None => Vec::new(),
        }
    };
    let (carefs, users) = (list("carefs", true), list("user", false));
    if tag == "cert" {
        rows.retain(|row| {
            let caref = row.get("caref").map(value_text).unwrap_or_default();
            let match_ca = carefs.is_empty() || caref.split(',').any(|ca| carefs.iter().any(|wanted| wanted == ca));
            let common = row.get("commonname").map(value_text).unwrap_or_default();
            match_ca && (users.is_empty() || users.contains(&common))
        });
    }
    model::page(request, rows, None)
}

/// `CertificatesField::getStaticChildren`: certificates other components
/// manage, keyed by their id (no dashes, so the grid offers no edit).
async fn static_children(app: &App) -> Vec<Map<String, Value>> {
    let Some(Value::Array(sources)) = configd_json(app, "system trust ext_sources").await else { return Vec::new() };
    let mut rows = Vec::new();
    for source in sources {
        let id = source.get("id").map(value_text).unwrap_or_default();
        let cert = source.get("cert").map(value_text).unwrap_or_default();
        let Some(mut row) = parse_x509(&cert).filter(|_| !id.is_empty()) else { continue };
        row.insert("uuid".into(), json!(id));
        row.insert("crt_payload".into(), json!(cert));
        row.insert("descr".into(), json!(source.get("descr").map(value_text).unwrap_or_default()));
        row.shift_remove("issuer");
        row.shift_remove("serialNumber");
        rows.push(row);
    }
    rows
}

/// `getBase()`: the item as `getNodes()` with the virtual columns filled in.
fn item_nodes(app: &App, model_rel: &str, tag: &str, uuid: Option<&str>) -> Value {
    let mut result = model::get_item(app, model_rel, tag, tag, uuid);
    if let (Ok(document), Some(item)) = (crate::load_config(app), result.get_mut(tag).and_then(Value::as_object_mut)) {
        // `caref` is a CertificateField of type ca with BlankDesc "self-signed".
        let stored = item.get("caref").map(|value| match value {
            Value::Object(options) => options.iter().filter(|(_, entry)| entry["selected"] == 1).map(|(key, _)| key.clone()).collect::<Vec<_>>().join(","),
            other => value_text(other),
        }).unwrap_or_default();
        let mut options = Map::new();
        options.insert(String::new(), json!({"value": "self-signed", "selected": if stored.is_empty() { 1 } else { 0 }}));
        for (refid, descr) in ca_options(&document) {
            options.insert(refid.clone(), json!({"value": descr, "selected": if refid == stored { 1 } else { 0 }}));
        }
        if !stored.is_empty() && !options.contains_key(&stored) {
            options.insert(stored.clone(), json!({"value": stored, "selected": 1}));
        }
        item.insert("caref".into(), Value::Object(options));
    }
    if uuid.is_none() {
        return result;
    }
    if let (Ok(document), Some(item)) = (crate::load_config(app), result.get_mut(tag).and_then(Value::as_object_mut)) {
        let before = flat(item);
        let mut enriched = before.clone();
        enrich(&document, &usernames(&document), tag, &mut enriched);
        for (key, value) in enriched {
            if before.get(&key) == Some(&value) {
                continue;
            }
            match item.get_mut(&key) {
                Some(Value::Object(options)) => {
                    let picked = value_text(&value);
                    if options.contains_key(&picked) {
                        for (option, entry) in options.iter_mut() {
                            entry["selected"] = json!(if option == &picked { 1 } else { 0 });
                        }
                    }
                }
                Some(slot) => *slot = value,
                None => {}
            }
        }
    }
    result
}

/// `CertificateField` (type ca) options: refid -> descr, OCSP signers left
/// out, `natcasesort`ed on the description.
fn ca_options(document: &Document) -> Vec<(String, String)> {
    let mut options: Vec<(String, String)> = document.root.children_named("ca").filter(|ca| text(ca, "x509_extensions") != "ocsp").map(|ca| (text(ca, "refid"), text(ca, "descr"))).collect();
    options.sort_by(|left, right| crate::natural_cmp(&left.1.to_lowercase(), &right.1.to_lowercase()));
    options
}

/// Option maps `{key: {value, selected}}` to their selected keys.
fn flat(item: &Map<String, Value>) -> Map<String, Value> {
    item.iter()
        .map(|(key, value)| {
            let scalar = match value {
                Value::Object(options) => json!(options.iter().filter(|(_, entry)| entry["selected"] == 1 || entry["selected"] == "1").map(|(key, _)| key.clone()).collect::<Vec<_>>().join(",")),
                other => json!(value_text(other)),
            };
            (key.clone(), scalar)
        })
        .collect()
}

/// What a `setBaseHook` run changes besides the posted fields.
#[derive(Default)]
struct Hooked {
    fields: Vec<(&'static str, String)>,
    private_key: Option<String>,
    /// The signing authority's refid and its new serial.
    serial: Option<(String, i64)>,
    /// `Ca` existing import: other authorities whose `caref` becomes this one.
    issued_cas: Vec<String>,
}

/// `addBase`/`setBase` with the controller's `setBaseHook`: the posted item
/// is validated first, then the hook runs on the node (stored values plus
/// the posted ones), and the result is saved with the authority serial and
/// the `linkCaRefs` links.
fn write(app: &App, model_rel: &str, tag: &str, uuid: Option<&str>, body: &Value) -> Value {
    let Some(posted) = body.get(tag).and_then(Value::as_object) else { return json!({"result": "failed"}) };
    let _guard = app.inner.gate.lock().expect("lock");
    let mut loaded = match Loaded::open(app, model_rel) {
        Ok(loaded) => loaded,
        Err(message) => return json!({"result": "failed", "errorMessage": message}),
    };
    let api = crate::grid::ArrayApi { items: tag, key: tag };
    let mut probe = loaded.view.clone();
    let checked = match uuid {
        None => api.add(&loaded.model, &mut probe, body),
        Some(uuid) => api.set(&loaded.model, &mut probe, uuid, body),
    };
    if checked["result"] != "saved" {
        return checked;
    }
    // The node as the hook sees it: stored (or default) values, then the post.
    let base = {
        let schema_item = match uuid {
            Some(uuid) => model::rows(&loaded.model, &loaded.view, tag, &model::Context::default()).into_iter().find(|row| row.get("uuid").map(value_text).as_deref() == Some(uuid)),
            None => None,
        };
        let mut node = match schema_item {
            Some(mut row) => {
                enrich(&loaded.real, &[], tag, &mut row);
                row.into_iter().filter(|(key, _)| !key.starts_with('%')).map(|(key, value)| (key, json!(value_text(&value)))).collect()
            }
            None => defaults(&loaded, tag),
        };
        for (key, value) in posted {
            node.insert(key.clone(), json!(value_text(value)));
        }
        node
    };
    let hooked = match if tag == "ca" { ca_hook(&loaded, &base) } else { cert_hook(&loaded.real, &base) } {
        Ok(hooked) => hooked,
        Err(message) => return user_exception(&message, "Certificate error"),
    };
    let mut item = posted.clone();
    for (key, value) in &hooked.fields {
        item.insert((*key).to_string(), json!(value));
    }
    let mut final_body = body.clone();
    final_body[tag] = Value::Object(item);
    let mut result = match uuid {
        None => api.add(&loaded.model, &mut loaded.view, &final_body),
        Some(uuid) => api.set(&loaded.model, &mut loaded.view, uuid, &final_body),
    };
    if result["result"] != "saved" {
        return result;
    }
    let refid = hooked.fields.iter().find(|(key, _)| *key == "refid").map(|(_, value)| value.clone()).unwrap_or_default();
    if let Some((caref, serial)) = &hooked.serial {
        let holder = if tag == "ca" { loaded.view.root.child_mut("plusview") } else { &mut loaded.real.root };
        if let Some(ca) = holder.child_where_mut("ca", |ca| text(ca, "refid") == *caref) {
            ca.child_mut("serial").set_text(&serial.to_string());
        }
    }
    if tag == "ca" {
        let holder = loaded.view.root.child_mut("plusview");
        for other in &hooked.issued_cas {
            if let Some(ca) = holder.child_where_mut("ca", |ca| text(ca, "refid") == *other) {
                ca.child_mut("caref").set_text(&refid);
            }
        }
        if base.get("action").map(value_text).as_deref() == Some("existing") {
            // `$certmdl->linkCaRefs(null, $this->getModel())`, saved with the CA.
            let authorities: Vec<Element> = loaded.view.root.child("plusview").map(|holder| holder.children_named("ca").cloned().collect()).unwrap_or_default();
            let links = authority_subjects(authorities.iter());
            let certs: Vec<(String, String)> = loaded.real.root.children_named("cert").map(|cert| (text(cert, "refid"), decode_b64(&text(cert, "crt")))).collect();
            for (cert_refid, crt) in certs {
                if let Some(caref) = link_ca(&links, &crt) {
                    if let Some(cert) = loaded.real.root.child_where_mut("cert", |cert| text(cert, "refid") == cert_refid) {
                        cert.child_mut("caref").set_text(&caref);
                    }
                }
            }
        }
    }
    if let Err(message) = loaded.commit(app) {
        return json!({"result": "failed", "errorMessage": message});
    }
    if let Some(key) = hooked.private_key {
        result["private_key"] = json!(key);
    }
    result
}

/// A new item's model defaults (`$mdl->cert->Add()`), option keys selected.
fn defaults(loaded: &Loaded, tag: &str) -> Map<String, Value> {
    let Ok((_, children)) = loaded.model.new_item(tag) else { return Map::new() };
    let mut map = Map::new();
    for (name, value) in children {
        if let opn_model::NodeValue::Leaf(text) = value {
            map.insert(name, json!(text));
        }
    }
    map
}

fn field(node: &Map<String, Value>, key: &str) -> String {
    node.get(key).map(value_text).unwrap_or_default()
}

/// `CertificateContainerField::dn()` as (short name, value) pairs.
fn dn(node: &Map<String, Value>) -> Vec<(String, String)> {
    store::DN_FIELDS.iter().filter_map(|(source, short)| Some(field(node, source)).filter(|value| !value.is_empty()).map(|value| ((*short).to_string(), value))).collect()
}

/// `CertificateContainerField::extns()`: `subjectAltName` from the altnames lines.
fn extns(node: &Map<String, Value>) -> Vec<(String, String)> {
    let mut parts = Vec::new();
    for topic in ["DNS", "IP", "email", "URI"] {
        let value = field(node, &format!("altnames_{}", topic.to_lowercase()));
        if !value.trim().is_empty() {
            parts.extend(value.split('\n').filter(|line| !line.is_empty()).map(|line| format!("{topic}:{line}")));
        }
    }
    if parts.is_empty() {
        Vec::new()
    } else {
        vec![("subjectAltName".into(), parts.join(","))]
    }
}

/// `Store::getCA` + the key checks of `_signCert`, with the next serial.
fn authority(document: &Document, caref: &str) -> Result<Authority, String> {
    let ca = document.root.children_named("ca").find(|ca| ca.child("refid").is_some() && text(ca, "refid") == caref);
    let Some(ca) = ca.filter(|ca| !text(ca, "prv").is_empty()) else { return Err("missing CA key".into()) };
    let prv = decode_b64(&text(ca, "prv"));
    if !store::private_key_ok(&prv) {
        return Err("invalid CA".into());
    }
    let serial = text(ca, "serial").trim().parse::<i64>().unwrap_or(0) + 1;
    Ok(Authority { crt: decode_b64(&text(ca, "crt")), prv, serial })
}

/// `CertController::setBaseHook`.
fn cert_hook(document: &Document, node: &Map<String, Value>) -> Result<Hooked, String> {
    let mut hooked = Hooked::default();
    let refid = Some(field(node, "refid")).filter(|refid| !refid.is_empty()).unwrap_or_else(uniqid);
    hooked.fields.push(("refid", refid));
    let prv_payload = field(node, "prv_payload");
    if !prv_payload.is_empty() {
        hooked.fields.push(("prv", encode_b64(prv_payload.as_bytes())));
    }
    let (key_type, lifetime, digest, caref, cert_type) = (field(node, "key_type"), field(node, "lifetime"), field(node, "digest"), field(node, "caref"), field(node, "cert_type"));
    let (crt_payload, csr_payload) = (field(node, "crt_payload"), field(node, "csr_payload"));
    let (subject, extns) = (dn(node), extns(node));
    let options = |section: &'static str| Options { key_type: &key_type, lifetime: &lifetime, digest: &digest, section, extns: &extns };
    let section = section_name(&cert_type);
    match field(node, "action").as_str() {
        "internal" => {
            let signer = if caref.is_empty() { None } else { Some(authority(document, &caref)?) };
            let created = store::create_cert(&options(section), &subject, Some(signer.as_ref()))?;
            if let Some(signer) = signer {
                hooked.serial = Some((caref.clone(), signer.serial));
            }
            hooked.fields.push(("crt", encode_b64(created.crt.as_bytes())));
            if field(node, "private_key_location") == "local" {
                hooked.private_key = Some(created.prv);
            } else {
                hooked.fields.push(("prv", encode_b64(created.prv.as_bytes())));
            }
        }
        "external" => {
            let created = store::create_cert(&options("v3_req"), &subject, None)?;
            hooked.fields.push(("csr", encode_b64(created.csr.as_bytes())));
            hooked.fields.push(("prv", encode_b64(created.prv.as_bytes())));
        }
        "import" => {
            if parse_x509(&crt_payload).is_none() {
                return Err("Invalid X509 certificate provided".into());
            }
            hooked.fields.push(("crt", encode_b64(crt_payload.as_bytes())));
            if !prv_payload.trim().is_empty() {
                if !store::private_key_ok(&prv_payload) {
                    return Err("Invalid private key provided: cannot parse private key data".into());
                }
                if !store::key_matches(&crt_payload, &prv_payload) {
                    return Err("Invalid private key provided: private key does not match certificate data".into());
                }
            }
        }
        "import_csr" => {
            let verdict = store::verify(&crt_payload);
            if verdict.status == 0 {
                hooked.fields.push(("crt", encode_b64(crt_payload.as_bytes())));
            } else {
                let parts: Vec<&str> = verdict.stderr.split('\n').collect();
                let message = if parts.len() > 2 { parts[1] } else { "" };
                return Err(format!("Invalid X509 certificate provided : {message}"));
            }
        }
        "sign_csr" => {
            let signer = authority(document, &caref)?;
            let crt = store::sign_csr(&options(section), &csr_payload, &signer)?;
            hooked.serial = Some((caref.clone(), signer.serial));
            hooked.fields.push(("crt", encode_b64(crt.as_bytes())));
            hooked.fields.push(("csr", encode_b64(csr_payload.as_bytes())));
        }
        "reissue" => {
            // reIssueCert passes the caref string itself: a self-signed
            // certificate has none, which `_signCert` reports as a missing key.
            let signer = authority(document, &caref)?;
            let crt = store::reissue(&options(section), &subject, &prv_payload, &signer)?;
            hooked.serial = Some((caref.clone(), signer.serial));
            hooked.fields.push(("crt", encode_b64(crt.as_bytes())));
        }
        "manual" if !crt_payload.is_empty() => hooked.fields.push(("crt", encode_b64(crt_payload.as_bytes()))),
        _ => {}
    }
    // `linkCaRefs($node->refid)` reads the node's (posted) crt_payload.
    let links = authority_subjects(document.root.children_named("ca"));
    if let Some(caref) = link_ca(&links, &crt_payload) {
        hooked.fields.push(("caref", caref));
    }
    Ok(hooked)
}

/// `CaController::setBaseHook`.
fn ca_hook(loaded: &Loaded, node: &Map<String, Value>) -> Result<Hooked, String> {
    let mut hooked = Hooked::default();
    let refid = Some(field(node, "refid")).filter(|refid| !refid.is_empty()).unwrap_or_else(uniqid);
    hooked.fields.push(("refid", refid.clone()));
    let prv_payload = field(node, "prv_payload");
    if !prv_payload.is_empty() {
        hooked.fields.push(("prv", encode_b64(prv_payload.as_bytes())));
    }
    let crt_payload = field(node, "crt_payload");
    let action = field(node, "action");
    match action.as_str() {
        "internal" | "ocsp" => {
            let ocsp = field(node, "ocsp_uri");
            let extns = if ocsp.is_empty() { Vec::new() } else { vec![("authorityInfoAccess".to_string(), format!("OCSP;URI:{ocsp}"))] };
            let (key_type, lifetime, digest, caref) = (field(node, "key_type"), field(node, "lifetime"), field(node, "digest"), field(node, "caref"));
            let section = if action == "internal" { "v3_ca" } else { "ocsp" };
            let options = Options { key_type: &key_type, lifetime: &lifetime, digest: &digest, section, extns: &extns };
            let signer = if caref.is_empty() { None } else { Some(authority(&loaded.real, &caref)?) };
            let created = store::create_cert(&options, &dn(node), Some(signer.as_ref()))?;
            if let Some(signer) = signer {
                hooked.serial = Some((caref, signer.serial));
            }
            hooked.fields.push(("crt", encode_b64(created.crt.as_bytes())));
            hooked.fields.push(("prv", encode_b64(created.prv.as_bytes())));
        }
        "existing" => {
            let Some((subject, issuer)) = store::x509_names(&crt_payload) else { return Err("Invalid X509 certificate provided".into()) };
            hooked.fields.push(("crt", encode_b64(crt_payload.as_bytes())));
            if !prv_payload.trim().is_empty() && !store::private_key_ok(&prv_payload) {
                return Err("Invalid private key provided".into());
            }
            if !same_name(&subject, &issuer) {
                let holder = loaded.view.root.child("plusview");
                for ca in holder.into_iter().flat_map(|holder| holder.children_named("ca")) {
                    let other_refid = text(ca, "refid");
                    if other_refid == refid {
                        continue;
                    }
                    let Some((other_subject, other_issuer)) = store::x509_names(&decode_b64(&text(ca, "crt"))) else { continue };
                    if store::subject_within(&other_subject, &issuer) {
                        hooked.fields.retain(|(key, _)| *key != "caref");
                        hooked.fields.push(("caref", other_refid));
                    } else if same_name(&other_issuer, &subject) {
                        hooked.issued_cas.push(other_refid);
                    }
                }
            }
        }
        _ => {}
    }
    Ok(hooked)
}

/// PHP `==` on two name arrays: the same pairs, in any order.
fn same_name(left: &[(String, String)], right: &[(String, String)]) -> bool {
    left.len() == right.len() && left.iter().all(|pair| right.contains(pair))
}

/// The template section for a `cert_type` (they share names).
fn section_name(cert_type: &str) -> &'static str {
    match cert_type {
        "server_cert" => "server_cert",
        "combined_server_client" => "combined_server_client",
        "v3_ca" => "v3_ca",
        _ => "usr_cert",
    }
}

/// CA subjects for `linkCaRefs`, longest subject first, then refid descending
/// (`krsort` on `%04d-<refid>`).
fn authority_subjects<'a>(authorities: impl Iterator<Item = &'a Element>) -> Vec<(Name, String)> {
    let mut subjects: Vec<(String, Name, String)> = Vec::new();
    for ca in authorities {
        let Some((subject, _)) = store::x509_names(&decode_b64(&text(ca, "crt"))) else { continue };
        let mut keys: Vec<&str> = subject.iter().map(|(key, _)| key.as_str()).collect();
        keys.dedup();
        let refid = text(ca, "refid");
        subjects.push((format!("{:04}-{refid}", keys.len()), subject, refid));
    }
    subjects.sort_by(|left, right| right.0.cmp(&left.0));
    subjects.into_iter().map(|(_, subject, refid)| (subject, refid)).collect()
}

/// The authority whose subject lies within the certificate's issuer.
fn link_ca(links: &[(Name, String)], crt: &str) -> Option<String> {
    if links.is_empty() || crt.trim().is_empty() {
        return None;
    }
    let (_, issuer) = store::x509_names(crt)?;
    links.iter().find(|(subject, _)| store::subject_within(subject, &issuer)).map(|(_, refid)| refid.clone())
}

/// PHP `uniqid()`: 13 hex digits of the current time in microseconds.
pub(super) fn uniqid() -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    format!("{:08x}{:05x}", now.as_secs(), now.subsec_micros())
}

/// `Store::cleanCert`: drop empty lines and carriage returns, end with a newline.
fn clean_cert(text: &str) -> String {
    let lines: Vec<&str> = text.split('\n').map(|line| line.trim_end_matches('\r')).filter(|line| !line.is_empty()).collect();
    format!("{}\n", lines.join("\n"))
}

pub(super) fn text(element: &Element, name: &str) -> String {
    element.child(name).map(|node| node.text()).unwrap_or_default()
}

fn usernames(document: &Document) -> Vec<String> {
    document.root.child("system").map(|system| system.children_named("user").map(|user| text(user, "name")).filter(|name| !name.is_empty()).collect()).unwrap_or_default()
}

/// `CertificatesField`/`CAsField::actionPostLoadingEvent`: payloads, the
/// X509 (or CSR) fields the model has, `action`, and `in_use`/`is_user`
/// (certificates) or `refcount` (authorities).
fn enrich(document: &Document, usernames: &[String], tag: &str, row: &mut Map<String, Value>) {
    let crt = decode_b64(&row.get("crt").map(value_text).unwrap_or_default());
    let csr = if tag == "cert" { decode_b64(&row.get("csr").map(value_text).unwrap_or_default()) } else { String::new() };
    let prv = decode_b64(&row.get("prv").map(value_text).unwrap_or_default());
    row.insert("crt_payload".into(), json!(crt));
    if tag == "cert" {
        row.insert("csr_payload".into(), json!(csr));
    }
    let parsed = if !crt.is_empty() { parse_x509(&crt) } else if !csr.is_empty() { store::parse_csr(&csr) } else { None };
    if let Some(parsed) = parsed {
        for (key, value) in parsed {
            // Only keys the model has (`isset($node->$key)`).
            let ca_only = ["ocsp_uri"];
            let cert_only = ["altnames_ip", "altnames_dns", "altnames_email", "altnames_uri", "rfc3280_purpose", "cert_type", "ocsp_uri"];
            let shared = ["valid_from", "valid_to", "name", "key_type", "digest", "city", "state", "organization", "organizationalunit", "country", "email", "commonname"];
            let known = shared.contains(&key.as_str()) || if tag == "ca" { ca_only.contains(&key.as_str()) } else { cert_only.contains(&key.as_str()) };
            if known {
                row.insert(key, value);
            }
        }
    }
    row.insert("prv_payload".into(), json!(prv));
    let refid = row.get("refid").map(value_text).unwrap_or_default();
    let valid_refid = refid.len() == 13 && refid.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'));
    if tag == "ca" {
        if !crt.is_empty() {
            row.insert("action".into(), json!("existing"));
        }
        let count = if valid_refid { count_text(&document.root, &refid).saturating_sub(1) } else { 0 };
        row.insert("refcount".into(), json!(count.to_string()));
        return;
    }
    let action = if !csr.is_empty() && !prv.is_empty() {
        "import_csr"
    } else if !csr.is_empty() {
        "sign_csr"
    } else if !crt.is_empty() && !prv.is_empty() {
        "reissue"
    } else if !crt.is_empty() {
        "manual"
    } else {
        ""
    };
    if !action.is_empty() {
        row.insert("action".into(), json!(action));
    }
    let used = valid_refid && in_use(document, &refid, false).is_some();
    row.insert("in_use".into(), json!(if used { "1" } else { "0" }));
    let common = row.get("commonname").map(value_text).unwrap_or_default();
    row.insert("is_user".into(), json!(if usernames.contains(&common) { "1" } else { "0" }));
}

/// `count(xpath("//*[text() = '<refid>']"))`.
fn count_text(element: &Element, needle: &str) -> usize {
    element.element_children().map(|child| usize::from(!child.has_element_child() && child.text() == needle) + count_text(child, needle)).sum()
}

/// The first config node holding `refid` outside the item's own list
/// (`cert` and `system.user` for certificates, `ca` for authorities), as the
/// `grandparent.parent` path PHP reports.
fn in_use(document: &Document, refid: &str, is_ca: bool) -> Option<String> {
    fn walk(element: &Element, ancestors: &mut Vec<String>, refid: &str, skip: &[&str]) -> Option<String> {
        for child in element.element_children() {
            if !child.has_element_child() && child.text() == refid && !ancestors.is_empty() {
                let start = ancestors.len().saturating_sub(2);
                let path = ancestors[start..].join(".");
                if !skip.contains(&path.as_str()) {
                    return Some(path);
                }
            }
            ancestors.push(child.name.clone());
            let found = walk(child, ancestors, refid, skip);
            ancestors.pop();
            if found.is_some() {
                return found;
            }
        }
        None
    }
    let skip: &[&str] = if is_ca { &["ca"] } else { &["system.user", "cert"] };
    walk(&document.root, &mut Vec::new(), refid, skip)
}

/// `checkAndThrowValueInUse($token, false, false, $exclude)`: every element
/// whose text is `token`, reported as `module - description {reference}`.
fn value_in_use(document: &Document, token: &str, exclude: &[&str]) -> Result<(), String> {
    fn walk<'a>(element: &'a Element, chain: &mut Vec<&'a Element>, token: &str, exclude: &[&str], out: &mut String) {
        for child in element.element_children() {
            if !child.has_element_child() && child.text() == token && !chain.is_empty() {
                usage(chain, exclude, out);
            }
            chain.push(child);
            walk(child, chain, token, exclude, out);
            chain.pop();
        }
    }
    // `chain` is root's children down to the referring node (the parent of the match).
    fn usage(chain: &[&Element], exclude: &[&str], out: &mut String) {
        let referring = chain[chain.len() - 1];
        let mut path = vec![referring.name.clone()];
        let mut model_root = false;
        for parent in chain[..chain.len() - 1].iter().rev() {
            path.push(parent.name.clone());
            if parent.attr("version").is_some() {
                model_root = true;
                break;
            }
        }
        path.reverse();
        let backref = path.join(".");
        let description = ["description", "descr", "name"].iter().map(|key| text(referring, key)).find(|value| !value.is_empty()).unwrap_or_default();
        if exclude.contains(&backref.as_str()) {
            return;
        }
        match (model_root, referring.attr("uuid")) {
            (true, Some(uuid)) if !uuid.is_empty() => out.push_str(&format!("{} - {description} {{{backref}.{uuid}}}\n", path[0])),
            _ => out.push_str(&format!("{} - {description} {{{backref}}}\n", referring.name)),
        }
    }
    let mut message = String::new();
    walk(&document.root, &mut Vec::new(), token, exclude, &mut message);
    if message.is_empty() {
        Ok(())
    } else {
        Err(message)
    }
}

/// `Store::parseX509` through `openssl x509`: dates (epoch), subject parts,
/// altnames, OCSP uri, purpose, key type and digest.
pub(super) fn parse_x509(pem: &str) -> Option<Map<String, Value>> {
    let scratch = store::Scratch::new().ok()?;
    let run = store::exec(&["x509", "-noout", "-subject", "-issuer", "-startdate", "-enddate", "-serial", "-nameopt", "compat", "-ext", "subjectAltName,extendedKeyUsage,keyUsage,basicConstraints,authorityInfoAccess"], pem.as_bytes(), scratch.dir());
    if !run.ok() {
        return None;
    }
    let mut parsed = parse_openssl_text(&run.text());
    let key = store::exec(&["x509", "-noout", "-text", "-certopt", "no_header,no_version,no_serial,no_validity,no_subject,no_issuer,no_extensions,no_sigdump,no_aux"], pem.as_bytes(), scratch.dir());
    if key.ok() {
        for (name, value) in key_details(&key.text()) {
            parsed.insert(name.into(), value);
        }
    }
    Some(parsed)
}

/// `key_type` (RSA bits or curve name) and `digest` from `x509 -text`.
fn key_details(text: &str) -> Vec<(&'static str, Value)> {
    let mut out = Vec::new();
    for line in text.lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix("Public-Key: (").or_else(|| line.strip_prefix("RSA Public-Key: (")) {
            if text.contains("rsaEncryption") {
                if let Some(bits) = rest.split_whitespace().next().and_then(|bits| bits.parse::<i64>().ok()) {
                    out.push(("key_type", json!(bits)));
                }
            }
        } else if let Some(curve) = line.strip_prefix("ASN1 OID: ") {
            out.push(("key_type", json!(curve.trim())));
        } else if let Some(algorithm) = line.strip_prefix("Signature Algorithm: ") {
            if out.iter().any(|(name, _)| *name == "digest") {
                continue;
            }
            let algorithm = algorithm.trim();
            let digest = if let Some((hash, _)) = algorithm.split_once("WithRSAEncryption") {
                Some(hash.to_lowercase())
            } else {
                algorithm.strip_prefix("ecdsa-with-").map(str::to_lowercase)
            };
            if let Some(digest) = digest {
                out.push(("digest", json!(digest)));
            }
        }
    }
    out
}

const SUBJECT_MAP: [(&str, &str); 7] = [("CN", "commonname"), ("C", "country"), ("ST", "state"), ("L", "city"), ("O", "organization"), ("OU", "organizationalunit"), ("emailAddress", "email")];

pub(super) fn parse_openssl_text(text: &str) -> Map<String, Value> {
    let mut result = Map::new();
    let mut section = String::new();
    let mut extensions: Vec<(String, String)> = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(subject) = line.strip_prefix("subject=") {
            let name = subject.trim();
            result.insert("name".into(), json!(name));
            for (key, value) in dn_parts(name) {
                if let Some((_, target)) = SUBJECT_MAP.iter().find(|(short, _)| *short == key) {
                    result.insert((*target).to_string(), json!(value));
                }
            }
        } else if let Some(date) = line.strip_prefix("notBefore=") {
            result.insert("valid_from".into(), json!(epoch(date.trim())));
        } else if let Some(date) = line.strip_prefix("notAfter=") {
            result.insert("valid_to".into(), json!(epoch(date.trim())));
        } else if let Some(serial) = line.strip_prefix("serial=") {
            result.insert("serialNumber".into(), json!(serial.trim()));
        } else if trimmed.starts_with("X509v3 ") || trimmed.starts_with("Authority Information Access") {
            section = trimmed.trim_start_matches("X509v3 ").trim_end_matches(':').trim_end_matches(": critical").trim_end_matches(':').to_string();
        } else if !section.is_empty() && !trimmed.is_empty() && line.starts_with(' ') {
            extensions.push((section.clone(), trimmed.to_string()));
        }
    }
    let ext = |name: &str| -> Vec<String> {
        extensions.iter().filter(|(section, _)| section.starts_with(name)).flat_map(|(_, value)| value.split(',').map(|item| item.trim().to_string()).collect::<Vec<_>>()).collect()
    };
    for line in ext("Authority Information Access") {
        if line.starts_with("OCSP - URI") {
            if let Some((_, uri)) = line.split_once(':') {
                result.insert("ocsp_uri".into(), json!(uri));
            }
        }
    }
    let mut alt: Vec<(&str, Vec<String>)> = vec![("altnames_ip", Vec::new()), ("altnames_dns", Vec::new()), ("altnames_email", Vec::new()), ("altnames_uri", Vec::new())];
    for item in ext("Subject Alternative Name") {
        let (kind, value) = item.split_once(':').unwrap_or((item.as_str(), ""));
        let target = match kind {
            "IP Address" => "altnames_ip",
            "DNS" => "altnames_dns",
            "email" => "altnames_email",
            "URI" => "altnames_uri",
            _ => continue,
        };
        if let Some((_, list)) = alt.iter_mut().find(|(key, _)| *key == target) {
            list.push(value.to_string());
        }
    }
    for (key, values) in alt {
        if !values.is_empty() {
            result.insert(key.into(), json!(values.join("\n")));
        }
    }
    let eku = ext("Extended Key Usage");
    let ku = ext("Key Usage");
    let has = |list: &[String], item: &str| list.iter().any(|value| value == item);
    let purpose = if has(&eku, "TLS Web Server Authentication") && has(&ku, "Digital Signature") && (has(&ku, "Key Encipherment") || has(&ku, "Key Agreement")) {
        result.insert("cert_type".into(), json!(if has(&eku, "TLS Web Client Authentication") { "combined_server_client" } else { "server_cert" }));
        "id-kp-serverAuth"
    } else if has(&eku, "TLS Web Client Authentication") && has(&ku, "Digital Signature") {
        result.insert("cert_type".into(), json!("usr_cert"));
        "id-kp-clientAuth"
    } else if has(&eku, "OCSP Signing") && has(&ku, "Digital Signature") {
        "id-kp-OCSPSigning"
    } else {
        ""
    };
    result.insert("rfc3280_purpose".into(), json!(purpose));
    result
}

/// `/C=NL/ST=x/CN=y` (compat) or `C = NL, CN = y` into (key, value) pairs.
fn dn_parts(name: &str) -> Vec<(String, String)> {
    let pieces: Vec<String> = if name.starts_with('/') {
        // compat escapes `/` and `+` inside values with a backslash.
        let mut parts = Vec::new();
        let mut current = String::new();
        let mut chars = name.chars().skip(1);
        while let Some(ch) = chars.next() {
            match ch {
                '\\' => current.extend(chars.next()),
                '/' => parts.push(std::mem::take(&mut current)),
                other => current.push(other),
            }
        }
        parts.push(current);
        parts
    } else {
        name.split(", ").map(str::to_string).collect()
    };
    pieces.iter().filter_map(|part| part.split_once('=').map(|(key, value)| (key.trim().to_string(), value.trim().to_string()))).collect()
}

/// `Nov 15 03:00:00 2026 GMT` to a unix timestamp.
pub(super) fn epoch(date: &str) -> i64 {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let parts: Vec<&str> = date.split_whitespace().collect();
    if parts.len() < 4 {
        return 0;
    }
    let month = MONTHS.iter().position(|name| *name == parts[0]).map(|index| index as i64 + 1).unwrap_or(1);
    let day: i64 = parts[1].parse().unwrap_or(1);
    let time: Vec<i64> = parts[2].split(':').map(|piece| piece.parse().unwrap_or(0)).collect();
    let year: i64 = parts[3].parse().unwrap_or(1970);
    let (y, m) = if month <= 2 { (year - 1, month + 9) } else { (year, month - 3) };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * m + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    days * 86400 + time.first().copied().unwrap_or(0) * 3600 + time.get(1).copied().unwrap_or(0) * 60 + time.get(2).copied().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{send, uuid_nonce};

    #[test]
    fn openssl_output_maps_to_php_fields() {
        let text = "subject=/C=NL/O=lab/CN=fw.lab\nissuer=/CN=lab-ca\nnotBefore=Nov 15 03:00:00 2026 GMT\nnotAfter=Jan  1 00:00:00 2030 GMT\nserial=01\nX509v3 Subject Alternative Name: \n    DNS:fw.lab, IP Address:10.0.2.15\nX509v3 Extended Key Usage: \n    TLS Web Server Authentication\nX509v3 Key Usage: critical\n    Digital Signature, Key Encipherment\nAuthority Information Access: \n    OCSP - URI:http://ocsp.lab/\n";
        let parsed = parse_openssl_text(text);
        assert_eq!(parsed["commonname"], "fw.lab");
        assert_eq!(parsed["country"], "NL");
        assert_eq!(parsed["name"], "/C=NL/O=lab/CN=fw.lab");
        assert_eq!(parsed["valid_from"], 1794711600);
        assert_eq!(parsed["valid_to"], 1893456000);
        assert_eq!(parsed["altnames_dns"], "fw.lab");
        assert_eq!(parsed["altnames_ip"], "10.0.2.15");
        assert_eq!(parsed["rfc3280_purpose"], "id-kp-serverAuth");
        assert_eq!(parsed["cert_type"], "server_cert");
        assert_eq!(parsed["ocsp_uri"], "http://ocsp.lab/");
        assert_eq!(dn_parts("/ST=Zuid\\/Holland/O=a\\+b"), vec![("ST".to_string(), "Zuid/Holland".to_string()), ("O".to_string(), "a+b".to_string())]);
    }

    #[test]
    fn key_type_and_digest_come_from_the_key_and_signature() {
        let rsa = "        Signature Algorithm: sha384WithRSAEncryption\n        Subject Public Key Info:\n            Public Key Algorithm: rsaEncryption\n                Public-Key: (2048 bit)\n";
        assert_eq!(key_details(rsa), vec![("digest", json!("sha384")), ("key_type", json!(2048))]);
        let ec = "        Signature Algorithm: ecdsa-with-SHA256\n            Public Key Algorithm: id-ecPublicKey\n                Public-Key: (256 bit)\n                ASN1 OID: prime256v1\n";
        assert_eq!(key_details(ec), vec![("digest", json!("sha256")), ("key_type", json!("prime256v1"))]);
    }

    #[test]
    fn refids_in_use_outside_their_own_lists() {
        let document = Document::parse("<opnsense><system><webgui><ssl-certref>65f0a1b2c3d4e</ssl-certref></webgui><user><cert>aaaaaaaaaaaaa</cert></user></system><OPNsense><IPsec version=\"1.0.0\"><connections><connection uuid=\"u-1\"><description>tunnel</description><cert>bbbbbbbbbbbbb</cert></connection></connections></IPsec></OPNsense><cert><refid>65f0a1b2c3d4e</refid></cert><cert><refid>aaaaaaaaaaaaa</refid></cert></opnsense>").unwrap();
        assert_eq!(in_use(&document, "65f0a1b2c3d4e", false).as_deref(), Some("system.webgui"));
        assert_eq!(in_use(&document, "aaaaaaaaaaaaa", false), None);
        assert_eq!(value_in_use(&document, "65f0a1b2c3d4e", &["cert", "system.user"]), Err("webgui -  {system.webgui}\n".to_string()));
        assert_eq!(value_in_use(&document, "aaaaaaaaaaaaa", &["cert", "system.user"]), Ok(()));
        assert_eq!(value_in_use(&document, "bbbbbbbbbbbbb", &[]), Err("IPsec - tunnel {IPsec.connections.connection.u-1}\n".to_string()));
        assert_eq!(count_text(&document.root, "aaaaaaaaaaaaa"), 2);
    }

    fn app() -> (App, std::path::PathBuf) {
        let socket = std::env::temp_dir().join(format!("opn-trust-nosock-{}", uuid_nonce()));
        super::super::testing::app_with("<?xml version=\"1.0\"?>\n<opnsense><system><hostname>fw</hostname><user><name>root</name></user><webgui><ssl-certref>none</ssl-certref></webgui></system><marker>keep-me</marker></opnsense>\n", socket)
    }

    fn config(dir: &std::path::Path) -> Document {
        Document::load_file(dir.join("config.xml")).unwrap()
    }

    /// The CertController flows against real openssl: an authority, an internal
    /// server certificate (serial bump, linked caref), a CSR, signing it,
    /// reissue, the local private key, import checks, PKCS#12 and the dumps.
    #[tokio::test]
    async fn certificate_methods_follow_set_base_hook() {
        if crate::load_feature(CERT).is_err() {
            eprintln!("Trust models not available; skipping");
            return;
        }
        let (app, dir) = app();
        let ca = send(&app, "POST", "/api/trust/ca/add", r#"{"ca":{"action":"internal","descr":"lab-ca","key_type":"2048","digest":"sha256","lifetime":"3650","country":"NL","commonname":"lab-ca"}}"#).await;
        assert_eq!(ca["result"], "saved", "{ca}");
        let document = config(&dir);
        let authority = document.root.child("ca").unwrap();
        let caref = text(authority, "refid");
        assert_eq!(caref.len(), 13);
        assert!(decode_b64(&text(authority, "crt")).contains("BEGIN CERTIFICATE"));
        let ca_rows = send(&app, "POST", "/api/trust/ca/search", "{}").await;
        assert_eq!(ca_rows["rows"][0]["action"], "existing", "{ca_rows}");
        assert_eq!(ca_rows["rows"][0]["refcount"], "0", "{ca_rows}");
        // Parsed values are assigned to the model nodes, so they are strings and
        // the `%` descriptions follow them (PHP 26.7: "4096" / "RSA-4096").
        assert_eq!(ca_rows["rows"][0]["key_type"], "2048", "{ca_rows}");
        assert_eq!(ca_rows["rows"][0]["%key_type"], "RSA-2048", "{ca_rows}");
        assert!(ca_rows["rows"][0]["valid_to"].is_string(), "{ca_rows}");

        // A validation failure runs no hook: nothing is written, no serial used.
        let before = std::fs::read_to_string(dir.join("config.xml")).unwrap();
        let invalid = send(&app, "POST", "/api/trust/cert/add", &format!(r#"{{"cert":{{"action":"internal","descr":"","caref":"{caref}"}}}}"#)).await;
        assert_eq!(invalid["result"], "failed", "{invalid}");
        assert!(invalid["validations"]["cert.descr"].is_string(), "{invalid}");
        assert_eq!(std::fs::read_to_string(dir.join("config.xml")).unwrap(), before);

        let server = send(&app, "POST", "/api/trust/cert/add", &format!(r#"{{"cert":{{"action":"internal","descr":"fw","caref":"{caref}","cert_type":"server_cert","key_type":"2048","digest":"sha256","lifetime":"397","private_key_location":"firewall","country":"NL","commonname":"fw.lab","altnames_dns":"fw.lab\nwww.lab","altnames_ip":"10.0.2.15"}}}}"#)).await;
        assert_eq!(server["result"], "saved", "{server}");
        assert!(server.get("private_key").is_none());
        let server_uuid = server["uuid"].as_str().unwrap().to_string();
        let document = config(&dir);
        assert_eq!(text(document.root.child("ca").unwrap(), "serial"), "1", "the authority serial is stored");
        assert!(document.root.child("marker").is_some());
        let got = send(&app, "GET", &format!("/api/trust/cert/get/{server_uuid}"), "").await;
        let cert = &got["cert"];
        assert_eq!(cert["commonname"], "fw.lab", "{got}");
        assert_eq!(cert["altnames_dns"], "fw.lab\nwww.lab");
        assert_eq!(cert["cert_type"]["server_cert"]["selected"], 1, "{got}");
        assert_eq!(cert["action"]["reissue"]["selected"], 1, "{got}");
        assert_eq!(cert["caref"][&caref]["selected"], 1, "{got}");

        // Reissue with the stored key: serial 2, same key, new name.
        let mut repost = Map::new();
        for (key, value) in cert.as_object().unwrap() {
            let flat = match value {
                Value::Object(options) => options.iter().filter(|(_, entry)| entry["selected"] == 1).map(|(key, _)| key.clone()).collect::<Vec<_>>().join(","),
                other => value_text(other),
            };
            repost.insert(key.clone(), json!(flat));
        }
        repost.insert("commonname".into(), json!("fw2.lab"));
        let reissued = send(&app, "POST", &format!("/api/trust/cert/set/{server_uuid}"), &json!({"cert": repost}).to_string()).await;
        assert_eq!(reissued["result"], "saved", "{reissued}");
        let document = config(&dir);
        assert_eq!(text(document.root.child("ca").unwrap(), "serial"), "2");
        let stored = document.root.children_named("cert").find(|item| item.attr("uuid") == Some(server_uuid.as_str())).unwrap();
        let (crt, prv) = (decode_b64(&text(stored, "crt")), decode_b64(&text(stored, "prv")));
        assert!(store::key_matches(&crt, &prv));
        assert_eq!(parse_x509(&crt).unwrap()["commonname"], "fw2.lab");

        // A self-signed certificate with the key kept off the firewall.
        let local = send(&app, "POST", "/api/trust/cert/add", r#"{"cert":{"action":"internal","descr":"self","caref":"","cert_type":"usr_cert","key_type":"prime256v1","digest":"sha384","lifetime":"30","private_key_location":"local","country":"NL","commonname":"root"}}"#).await;
        assert_eq!(local["result"], "saved", "{local}");
        assert!(local["private_key"].as_str().unwrap().contains("PRIVATE KEY"), "{local}");
        let rows = send(&app, "POST", "/api/trust/cert/search", r#"{"user":["root"]}"#).await;
        assert_eq!(rows["total"], 1, "{rows}");
        assert_eq!(rows["rows"][0]["is_user"], "1");
        assert_eq!(rows["rows"][0]["prv_payload"], "");
        assert_eq!(rows["rows"][0]["action"], "manual");
        assert_eq!(rows["rows"][0]["key_type"], "prime256v1");
        assert_eq!(rows["rows"][0]["digest"], "sha384");
        // Reissuing a self-signed certificate has no authority key, as in PHP.
        let local_uuid = local["uuid"].as_str().unwrap();
        let no_ca = send(&app, "POST", &format!("/api/trust/cert/set/{local_uuid}"), r#"{"cert":{"action":"reissue","descr":"self","caref":"","prv_payload":"x"}}"#).await;
        assert_eq!(no_ca["errorMessage"], "missing CA key", "{no_ca}");

        // External: a CSR + key; then sign it with the authority.
        let external = send(&app, "POST", "/api/trust/cert/add", r#"{"cert":{"action":"external","descr":"csr","key_type":"2048","digest":"sha256","lifetime":"397","country":"NL","commonname":"ext.lab","altnames_dns":"ext.lab"}}"#).await;
        assert_eq!(external["result"], "saved", "{external}");
        let csr_rows = send(&app, "POST", "/api/trust/cert/search", r#"{"searchPhrase":"ext.lab"}"#).await;
        let csr_row = &csr_rows["rows"][0];
        assert_eq!(csr_row["action"], "import_csr", "{csr_rows}");
        assert_eq!(csr_row["name"], "/C=NL/CN=ext.lab");
        let csr = csr_row["csr_payload"].as_str().unwrap().to_string();
        let dumped = send(&app, "GET", &format!("/api/trust/cert/raw_dump/{}", csr_row["uuid"].as_str().unwrap()), "").await;
        assert_eq!(dumped["exit_status"], 0, "{dumped}");
        assert!(dumped["stdout"].as_str().unwrap().contains("Certificate Request"), "{dumped}");
        let file = send(&app, "POST", &format!("/api/trust/cert/generate_file/{}/csr", csr_row["uuid"].as_str().unwrap()), "{}").await;
        assert_eq!(file["payload"], csr, "{file}");
        let signed = send(&app, "POST", "/api/trust/cert/add", &json!({"cert": {"action": "sign_csr", "descr": "signed", "caref": caref, "cert_type": "usr_cert", "key_type": "2048", "digest": "sha256", "lifetime": "30", "csr_payload": csr}}).to_string()).await;
        assert_eq!(signed["result"], "saved", "{signed}");
        let document = config(&dir);
        assert_eq!(text(document.root.child("ca").unwrap(), "serial"), "3");
        let stored = document.root.children_named("cert").find(|item| text(item, "descr") == "signed").unwrap();
        assert_eq!(decode_b64(&text(stored, "csr")), csr);
        assert_eq!(text(stored, "caref"), caref);
        let signed_crt = decode_b64(&text(stored, "crt"));
        assert_eq!(parse_x509(&signed_crt).unwrap()["serialNumber"], "03");
        let bad_csr = send(&app, "POST", "/api/trust/cert/add", &json!({"cert": {"action": "sign_csr", "descr": "bad", "caref": caref, "csr_payload": "nope"}}).to_string()).await;
        assert_eq!(bad_csr["errorTitle"], "Certificate error", "{bad_csr}");
        assert_eq!(text(config(&dir).root.child("ca").unwrap(), "serial"), "3", "a failed signature is not saved");

        // Import: a key must parse and match; caref links to the issuer.
        let wrong_key = send(&app, "POST", "/api/trust/cert/add", &json!({"cert": {"action": "import", "descr": "imp", "crt_payload": signed_crt, "prv_payload": prv}}).to_string()).await;
        assert_eq!(wrong_key["errorMessage"], "Invalid private key provided: private key does not match certificate data", "{wrong_key}");
        let garbage = send(&app, "POST", "/api/trust/cert/add", r#"{"cert":{"action":"import","descr":"imp","crt_payload":"junk"}}"#).await;
        assert_eq!(garbage["errorMessage"], "Invalid X509 certificate provided");
        let imported = send(&app, "POST", "/api/trust/cert/add", &json!({"cert": {"action": "import", "descr": "imp", "crt_payload": signed_crt}}).to_string()).await;
        assert_eq!(imported["result"], "saved", "{imported}");
        let document = config(&dir);
        let stored = document.root.children_named("cert").find(|item| text(item, "descr") == "imp").unwrap();
        assert_eq!(text(stored, "caref"), caref, "linkCaRefs found the issuer");
        let unsigned = send(&app, "POST", "/api/trust/cert/add", &json!({"cert": {"action": "import_csr", "descr": "x", "crt_payload": signed_crt}}).to_string()).await;
        assert!(unsigned["errorMessage"].as_str().unwrap().starts_with("Invalid X509 certificate provided : "), "{unsigned}");

        // PKCS#12 with the chain; info dumps; the authority's own downloads.
        let p12 = send(&app, "POST", &format!("/api/trust/cert/generate_file/{server_uuid}/pkcs12"), r#"{"password":"pw"}"#).await;
        assert_eq!(p12["status"], "ok", "{p12}");
        assert_eq!(p12["descr"], "fw");
        assert!(p12["payload_b64"].as_str().unwrap().len() > 100);
        let no_key = send(&app, "POST", &format!("/api/trust/cert/generate_file/{local_uuid}/pkcs12"), "{}").await;
        assert_eq!(no_key["status"], "failed", "{no_key}");
        assert!(no_key["error"].is_string());
        let ca_uuid = config(&dir).root.child("ca").unwrap().attr("uuid").unwrap().to_string();
        let ca_p12 = send(&app, "POST", &format!("/api/trust/ca/generate_file/{ca_uuid}/pkcs12"), "{}").await;
        assert_eq!(ca_p12, json!({"status": "failed", "descr": "lab-ca"}));
        let ca_dump = send(&app, "GET", &format!("/api/trust/ca/raw_dump/{ca_uuid}"), "").await;
        assert!(ca_dump["stdout"].as_str().unwrap().contains("CA:TRUE"), "{ca_dump}");
        let info = send(&app, "GET", &format!("/api/trust/cert/ca_info/{caref}"), "").await;
        assert_eq!(info["commonname"], "lab-ca", "{info}");

        // In use: a certificate referenced by the web GUI is not deleted.
        let mut document = config(&dir);
        let refid = text(document.root.children_named("cert").find(|item| item.attr("uuid") == Some(server_uuid.as_str())).unwrap(), "refid");
        document.root.child_mut("system").child_mut("webgui").child_mut("ssl-certref").set_text(&refid);
        document.save_file(dir.join("config.xml")).unwrap();
        let refused = send(&app, "POST", &format!("/api/trust/cert/del/{server_uuid}"), "{}").await;
        assert_eq!(refused, json!({"errorMessage": "webgui -  {system.webgui}\n", "errorTitle": "Item in use by"}));
        let ca_rows = send(&app, "POST", "/api/trust/ca/search", "{}").await;
        assert_eq!(ca_rows["rows"][0]["refcount"], "3", "{ca_rows}");
        let deleted = send(&app, "POST", &format!("/api/trust/cert/del/{local_uuid}"), "{}").await;
        assert_eq!(deleted["result"], "deleted", "{deleted}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn existing_authority_links_certificates_and_subordinates() {
        if crate::load_feature(CA).is_err() {
            return;
        }
        let (app, dir) = app();
        // root -> inter -> sub: import the root, then sub (its issuer is not known yet), then inter.
        let opts = |section| Options { key_type: "2048", lifetime: "30", digest: "sha256", section, extns: &[] };
        let root = store::create_cert(&opts("v3_ca"), &[("CN".into(), "root-ca".into())], Some(None)).unwrap();
        let root_auth = Authority { crt: root.crt.clone(), prv: root.prv.clone(), serial: 1 };
        let inter = store::create_cert(&opts("v3_ca"), &[("O".into(), "lab".into()), ("CN".into(), "inter-ca".into())], Some(Some(&root_auth))).unwrap();
        let inter_auth = Authority { crt: inter.crt.clone(), prv: inter.prv.clone(), serial: 1 };
        let sub = store::create_cert(&opts("v3_ca"), &[("CN".into(), "sub-ca".into())], Some(Some(&inter_auth))).unwrap();
        let leaf = store::create_cert(&opts("usr_cert"), &[("CN".into(), "leaf".into())], Some(Some(&inter_auth))).unwrap();
        let leaf_saved = send(&app, "POST", "/api/trust/cert/add", &json!({"cert": {"action": "import", "descr": "leaf", "crt_payload": leaf.crt}}).to_string()).await;
        assert_eq!(leaf_saved["result"], "saved", "{leaf_saved}");
        for (descr, crt) in [("root", &root.crt), ("sub", &sub.crt)] {
            let saved = send(&app, "POST", "/api/trust/ca/add", &json!({"ca": {"action": "existing", "descr": descr, "crt_payload": crt}}).to_string()).await;
            assert_eq!(saved["result"], "saved", "{saved}");
        }
        let saved = send(&app, "POST", "/api/trust/ca/add", &json!({"ca": {"action": "existing", "descr": "inter", "crt_payload": inter.crt, "prv_payload": inter.prv}}).to_string()).await;
        assert_eq!(saved["result"], "saved", "{saved}");
        let bad = send(&app, "POST", "/api/trust/ca/add", &json!({"ca": {"action": "existing", "descr": "x", "crt_payload": root.crt, "prv_payload": "junk"}}).to_string()).await;
        assert_eq!(bad["errorMessage"], "Invalid private key provided", "{bad}");
        let document = config(&dir);
        let find = |descr: &str| document.root.children_named("ca").find(|ca| text(ca, "descr") == descr).unwrap();
        let (root_ca, inter_ca, sub_ca) = (find("root"), find("inter"), find("sub"));
        assert_eq!(text(root_ca, "caref"), "");
        assert_eq!(text(inter_ca, "caref"), text(root_ca, "refid"), "an imported CA links to its issuer");
        assert_eq!(text(sub_ca, "caref"), text(inter_ca, "refid"), "and CAs it issued link to it");
        let leaf_cert = document.root.child("cert").unwrap();
        assert_eq!(text(leaf_cert, "caref"), text(inter_ca, "refid"), "certificates are linked on CA import");
        assert_eq!(ca_chain(&document, &text(sub_ca, "refid")).len(), 3);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
