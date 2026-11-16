//! `OPNsense\IPsec\Api\*Controller`: connections (with locals, remotes and
//! children), pools, VTIs, manual SPDs, pre-shared keys, key pairs, settings,
//! the service, and the live status pages (sessions, leases, SAD, SPD).

use axum::response::Response;
use opn_model::{ArrayItem, Document, NodeValue};
use serde_json::{json, Map, Value};

use super::meta::{leaf_text, set_leaf};
use super::mvc::{self, Search, IPSEC, SWANCTL};
use super::ossl;
use super::php::{configdp, param, reply, respond, search_recordset, text, J};
use crate::areas::Request;
use crate::App;

const CONN: &str = "Connections.Connection";
const SUBS: [&str; 3] = ["locals.local", "remotes.remote", "children.child"];

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    let body = request.body;
    let arg = request.arg(0);
    let uuid = arg.unwrap_or("");
    let post = !request.is_get;
    let query = request.uri.query();
    Some(match (request.controller, request.action) {
        ("connections", "search_connection") => reply(mvc::search(
            app,
            SWANCTL,
            Search { fields: Some(&["description", "enabled", "local_addrs", "remote_addrs", "local_ts", "remote_ts"]), ..Search::new(CONN) },
            body,
        )),
        ("connections", "get_connection") => respond(&get_connection(app, arg, body, query)),
        ("connections", "add_connection") if post => reply(mvc::add(app, SWANCTL, "connection", CONN, body)),
        ("connections", "set_connection") if post => reply(set_connection(app, arg, body)),
        ("connections", "toggle_connection") if post => reply(mvc::toggle(app, SWANCTL, CONN, uuid, request.arg(1))),
        ("connections", "del_connection") if post => reply(del_connection(app, uuid)),
        ("connections", "connection_exists") => {
            let exists = mvc::load(app, SWANCTL).ok().is_some_and(|loaded| loaded.model.array(&loaded.bound, CONN).is_ok_and(|items| items.iter().any(|item| item.uuid == uuid)));
            reply(json!({"exists": exists}))
        }
        ("connections", action) if sub_action(action).is_some() => {
            let (verb, key, path) = sub_action(action)?;
            match verb {
                "search" => {
                    let connection = param(body, query, "connection").map(|value| text(Some(&value))).unwrap_or_default();
                    let filter = move |item: &ArrayItem| leaf_text(&item.children, "connection") == connection;
                    let fields: &[&str] = if key == "child" { &["description", "enabled", "local_ts", "remote_ts"] } else { &["description", "round", "auth", "enabled"] };
                    let wanted = !text(param(body, query, "connection").as_ref()).is_empty();
                    let spec = Search { fields: Some(fields), default_sort: Some("description"), filter: if wanted { Some(&filter) } else { None }, ..Search::new(path) };
                    reply(mvc::search(app, SWANCTL, spec, body))
                }
                "get" => {
                    let mut result = mvc::get(app, SWANCTL, key, path, arg);
                    let connection = text(param(body, query, "connection").as_ref());
                    if !connection.is_empty() {
                        select_connection(&mut result, &connection);
                    }
                    respond(&result)
                }
                "set" if post => reply(mvc::set(app, SWANCTL, key, path, uuid, body)),
                "add" if post => reply(mvc::add(app, SWANCTL, key, path, body)),
                "toggle" if post => reply(mvc::toggle(app, SWANCTL, path, uuid, request.arg(1))),
                "del" if post => reply(mvc::del(app, SWANCTL, path, uuid)),
                _ => return None,
            }
        }
        ("connections", "is_enabled") => reply(json!({"enabled": legacy_enabled(app)})),
        ("connections", "toggle") => reply(toggle_ipsec(app, post, arg)),
        ("connections", "swanctl") => reply(swanctl(app).await),
        ("pools", _) => model_grid(app, request, "pool", "Pools.Pool", Some(&["name", "enabled"]))?,
        ("vti", "search") => reply(vti_search(app, body).await),
        ("vti", _) => model_grid(app, request, "vti", "VTIs.VTI", None)?,
        ("manual_spd", "search") => reply(spd_manual_search(app, body)),
        ("manual_spd", _) => model_grid(app, request, "spd", "SPDs.SPD", None)?,
        ("pre_shared_keys", "search_item") => reply(mvc::search(app, IPSEC, Search::new("preSharedKeys.preSharedKey"), body)),
        ("pre_shared_keys", "get_item") => respond(&mvc::get(app, IPSEC, "preSharedKey", "preSharedKeys.preSharedKey", arg)),
        ("pre_shared_keys", "add_item") if post => reply(mvc::add(app, IPSEC, "preSharedKey", "preSharedKeys.preSharedKey", body)),
        ("pre_shared_keys", "set_item") if post => reply(mvc::set(app, IPSEC, "preSharedKey", "preSharedKeys.preSharedKey", uuid, body)),
        ("pre_shared_keys", "del_item") if post => reply(mvc::del(app, IPSEC, "preSharedKeys.preSharedKey", uuid)),
        ("key_pairs", "search_item") => reply(mvc::search(app, IPSEC, Search::new("keyPairs.keyPair"), body)),
        ("key_pairs", "get_item") => respond(&mvc::get(app, IPSEC, "keyPair", "keyPairs.keyPair", arg)),
        ("key_pairs", "add_item") if post => reply(mark_dirty(key_pair_write(app, None, body).await, "saved")),
        ("key_pairs", "set_item") if post => reply(mark_dirty(key_pair_write(app, Some(uuid), body).await, "saved")),
        ("key_pairs", "del_item") if post => reply(mark_dirty(mvc::del(app, IPSEC, "keyPairs.keyPair", uuid), "deleted")),
        ("key_pairs", "gen_key_pair") => reply(gen_key_pair(app, uuid, request.arg(1)).await),
        ("settings", "get") => respond(&mvc::settings_get(app, IPSEC, "ipsec", Some(&["general", "charon"]))),
        // The inherited `getAction`: the whole `ipsec` model.
        ("key_pairs" | "pre_shared_keys", "get") if request.args.is_empty() => respond(&mvc::settings_get(app, IPSEC, "ipsec", None)),
        ("settings", "set") if post => reply(mvc::settings_set(app, IPSEC, "ipsec", body)),
        ("service", "status") => reply(service_status(app).await),
        ("service", action @ ("start" | "stop" | "restart")) => {
            if !post {
                reply(json!({"response": []}))
            } else {
                let response = crate::configd::run(&app.inner.configd_socket, &format!("'ipsec' {action}")).await.unwrap_or_default();
                reply(json!({"response": response.trim()}))
            }
        }
        ("service", "reconfigure") => reply(reconfigure(app, post).await),
        ("legacy_subsystem", "status") => reply(json!({"enabled": legacy_enabled(app), "isDirty": std::path::Path::new(DIRTY).exists()})),
        ("legacy_subsystem", "apply_config") => reply(apply_config(app, post).await),
        ("leases", "search") => reply(leases_search(app, body, query).await),
        ("leases", "pools") => reply(leases_pools(app).await),
        ("sad", "search") => reply(sad_spd_search(app, "ipsec list sad", body).await),
        ("spd", "search") => reply(sad_spd_search(app, "ipsec list spd", body).await),
        ("sad", "delete") => reply(delete_entry(app, post, "ipsec saddelete", uuid).await),
        ("spd", "delete") => reply(delete_entry(app, post, "ipsec spddelete", uuid).await),
        ("sessions", "search_phase1") => reply(phase1(app, body).await),
        ("sessions", "search_phase2") => reply(phase2(app, body).await),
        ("sessions", action @ ("connect" | "disconnect")) => {
            if post {
                let _ = crate::configd::run(&app.inner.configd_socket, &configdp(&format!("ipsec {action}"), &[uuid])).await;
                reply(json!({"result": "ok"}))
            } else {
                reply(json!({"result": "failed"}))
            }
        }
        _ => return None,
    })
}

const DIRTY: &str = "/tmp/ipsec.dirty";

fn mark_dirty(result: Value, when: &str) -> Value {
    if result["result"] == when {
        let _ = std::fs::OpenOptions::new().create(true).append(true).open(DIRTY);
    }
    result
}

fn sub_action(action: &str) -> Option<(&'static str, &'static str, &'static str)> {
    let (verb, noun) = action.split_once('_')?;
    let verb = ["search", "get", "set", "add", "toggle", "del"].into_iter().find(|candidate| *candidate == verb)?;
    let (key, path) = match noun {
        "local" => ("local", SUBS[0]),
        "remote" => ("remote", SUBS[1]),
        "child" => ("child", SUBS[2]),
        _ => return None,
    };
    Some((verb, key, path))
}

fn model_grid(app: &App, request: &Request<'_>, key: &str, path: &str, fields: Option<&'static [&'static str]>) -> Option<Response> {
    let (post, body, uuid, enabled) = (!request.is_get, request.body, request.arg(0).unwrap_or(""), request.arg(1));
    Some(match request.action {
        "search" => reply(mvc::search(app, SWANCTL, Search { fields, ..Search::new(path) }, body)),
        "get" => respond(&mvc::get(app, SWANCTL, key, path, if uuid.is_empty() { None } else { Some(uuid) })),
        "set" if post => reply(mvc::set(app, SWANCTL, key, path, uuid, body)),
        "add" if post => reply(mvc::add(app, SWANCTL, key, path, body)),
        "toggle" if post => reply(mvc::toggle(app, SWANCTL, path, uuid, enabled)),
        "del" if post => reply(mvc::del(app, SWANCTL, path, uuid)),
        _ => return None,
    })
}

/// `wrapDefaults`: mark the requested connection as the selected one.
fn select_connection(result: &mut J, connection: &str) {
    let J::Obj(pairs) = result else {
        return;
    };
    let Some((_, J::Obj(fields))) = pairs.first_mut() else {
        return;
    };
    let Some((_, J::Obj(options))) = fields.iter_mut().find(|(key, _)| key == "connection") else {
        return;
    };
    for (key, option) in options.iter_mut() {
        if let J::Obj(entry) = option {
            if let Some(slot) = entry.iter_mut().find(|(name, _)| name == "selected") {
                slot.1 = J::Int(i64::from(key == connection));
            }
        }
    }
}

fn get_connection(app: &App, uuid: Option<&str>, body: Option<&Value>, query: Option<&str>) -> J {
    let mut result = mvc::get(app, SWANCTL, "connection", CONN, uuid);
    let copy = text(param(body, query, "fetchmode").as_ref()) == "copy";
    if let J::Obj(pairs) = &mut result {
        if let Some((_, J::Obj(fields))) = pairs.first_mut() {
            let uuid = uuid.filter(|uuid| !uuid.is_empty());
            fields.push(("org_uuid".into(), uuid.map(J::str).unwrap_or(J::Null)));
            let own = match uuid {
                Some(uuid) if !copy => uuid.to_string(),
                _ => opn_model::Model::parse("<model><mount>//x</mount><items><a type=\"ArrayField\"><b type=\"TextField\"/></a></items></model>")
                    .ok()
                    .and_then(|model| model.new_item("a").ok())
                    .map(|(uuid, _)| uuid)
                    .unwrap_or_default(),
            };
            fields.push(("uuid".into(), J::Str(own)));
        }
    }
    result
}

/// `setConnectionAction`: a form-provided uuid, then copy locals/remotes/children of `org_uuid`.
fn set_connection(app: &App, uuid: Option<&str>, body: Option<&Value>) -> Value {
    let posted = mvc::posted(body, "connection").cloned();
    let mut uuid = uuid.unwrap_or("").to_string();
    let mut copy = None;
    if uuid.is_empty() {
        if let Some(posted) = &posted {
            let own = text(posted.get("uuid"));
            if !own.is_empty() {
                uuid = own;
                copy = Some(text(posted.get("org_uuid"))).filter(|value| !value.is_empty());
            }
        }
    }
    if posted.is_none() || uuid.is_empty() {
        return json!({"result": "failed"});
    }
    let body = body.cloned().unwrap_or(Value::Null);
    mvc::write(app, SWANCTL, |model, document| {
        let result = mvc::set_in(model, document, "connection", CONN, &uuid, &body);
        if result["result"] == "failed" {
            return result;
        }
        if let Some(original) = copy {
            let mut bound = model.bind(document);
            for path in SUBS {
                let mut items = model.array(&bound, path).cloned().unwrap_or_default();
                if items.iter().any(|item| leaf_text(&item.children, "connection") == uuid) {
                    continue;
                }
                let copies: Vec<ArrayItem> = items
                    .iter()
                    .filter(|item| leaf_text(&item.children, "connection") == original)
                    .map(|item| {
                        let mut children = item.children.clone();
                        set_leaf(&mut children, "connection", &uuid);
                        let fresh = model.new_item(path).map(|(uuid, _)| uuid).unwrap_or_default();
                        ArrayItem { uuid: fresh, children }
                    })
                    .collect();
                items.extend(copies);
                let _ = model.replace_items(&mut bound, path, items);
            }
            model.write(document, &bound);
        }
        result
    })
}

fn del_connection(app: &App, uuid: &str) -> Value {
    mvc::write(app, SWANCTL, |model, document| {
        let mut bound = model.bind(document);
        for path in SUBS {
            let items: Vec<ArrayItem> = model.array(&bound, path).cloned().unwrap_or_default().into_iter().filter(|item| leaf_text(&item.children, "connection") != uuid).collect();
            let _ = model.replace_items(&mut bound, path, items);
        }
        model.write(document, &bound);
        mvc::del_in(model, document, CONN, uuid)
    })
}

fn legacy_enabled(app: &App) -> bool {
    crate::load_config(app).ok().is_some_and(|document| document.root.child("ipsec").and_then(|ipsec| ipsec.child("enable")).is_some())
}

/// `ConnectionsController::toggleAction`: the legacy `ipsec/enable` flag.
fn toggle_ipsec(app: &App, post: bool, enabled: Option<&str>) -> Value {
    if !post {
        return json!({"status": "failed"});
    }
    let _guard = app.inner.gate.lock().expect("lock");
    let Ok(mut document) = crate::load_config(app) else {
        return json!({"status": "failed"});
    };
    super::tunnel::set_legacy_enable(&mut document, enabled);
    match crate::store_config(app, &document) {
        Ok(()) => json!({"status": "ok"}),
        Err(message) => json!({"status": "failed", "message": message}),
    }
}

async fn swanctl(app: &App) -> Value {
    let reply = crate::configd::run(&app.inner.configd_socket, "ipsec get swanctl").await.unwrap_or_default();
    let data: Value = serde_json::from_str(reply.trim()).unwrap_or(Value::Null);
    if data.get("error").is_some() {
        return json!({"status": "failed", "message": data.get("message").cloned().unwrap_or(Value::Null)});
    }
    json!({"status": "success", "content": data.get("content").cloned().unwrap_or(Value::Null)})
}

/// Legacy (`ipsec list legacy_vti`) tunnels shown next to the model's VTIs.
async fn vti_search(app: &App, body: Option<&Value>) -> Value {
    let legacy = crate::configd::run(&app.inner.configd_socket, "ipsec list legacy_vti").await.ok().and_then(|reply| serde_json::from_str::<Value>(reply.trim()).ok());
    let Ok(loaded) = mvc::load(app, SWANCTL) else {
        return json!({"rows": [], "rowCount": 0, "total": 0, "current": 1});
    };
    let mut statics = Vec::new();
    for vti in legacy.as_ref().and_then(Value::as_array).cloned().unwrap_or_default() {
        let Ok((_, mut children)) = loaded.model.new_item("VTIs.VTI") else {
            continue;
        };
        if let Some(map) = vti.as_object() {
            for (key, value) in map {
                set_leaf(&mut children, key, &text(Some(value)));
            }
        }
        set_leaf(&mut children, "enabled", "1");
        set_leaf(&mut children, "origin", "legacy");
        statics.push(ArrayItem { uuid: format!("ipsec{}", text(vti.get("reqid"))), children });
    }
    mvc::search_loaded(&loaded, SWANCTL, Search { statics, ..Search::new("VTIs.VTI") }, body)
}

/// Legacy phase 2 `spd` entries (`SPDField::getStaticChildren`) next to the model's SPDs.
fn spd_manual_search(app: &App, body: Option<&Value>) -> Value {
    let Ok(loaded) = mvc::load(app, SWANCTL) else {
        return json!({"rows": [], "rowCount": 0, "total": 0, "current": 1});
    };
    let statics = legacy_spds(&loaded.document, &loaded.model);
    mvc::search_loaded(&loaded, SWANCTL, Search { statics, ..Search::new("SPDs.SPD") }, body)
}

fn legacy_spds(document: &Document, model: &opn_model::Model) -> Vec<ArrayItem> {
    let Some(ipsec) = document.root.child("ipsec") else {
        return Vec::new();
    };
    let phase1s: Vec<String> = ipsec.children_named("phase1").map(|p1| p1.child("ikeid").map(|node| node.text()).unwrap_or_default()).filter(|id| !id.is_empty()).collect();
    let mut out = Vec::new();
    for (index, p2) in ipsec.children_named("phase2").enumerate() {
        let field = |name: &str| p2.child(name).map(|node| node.text()).unwrap_or_default();
        if field("spd").is_empty() || !phase1s.contains(&field("ikeid")) {
            continue;
        }
        let reqid = if field("reqid").is_empty() { "0".to_string() } else { field("reqid") };
        for (sub, spd) in field("spd").split(',').enumerate() {
            let Ok((_, mut children)) = model.new_item("SPDs.SPD") else {
                continue;
            };
            set_leaf(&mut children, "enabled", "1");
            set_leaf(&mut children, "reqid", &reqid);
            set_leaf(&mut children, "source", spd);
            set_leaf(&mut children, "description", &field("descr"));
            set_leaf(&mut children, "origin", "legacy");
            out.push(ArrayItem { uuid: format!("spd_{}_{}_{}", field("ikeid"), index + 1, sub), children });
        }
    }
    out
}

/// `genKeyPairAction($type, $size)`: `openssl_pkey_new()` done with `/usr/bin/openssl`.
async fn gen_key_pair(app: &App, kind: &str, size: Option<&str>) -> Value {
    let _ = app;
    let given = size.filter(|size| !size.is_empty());
    let (rsa_bits, curve) = match kind {
        "rsa" => {
            if given.is_some_and(|size| !["1024", "2048", "3072", "4096", "8192"].contains(&size)) {
                return json!({"status": "failed", "message": format!("invalid key size {}", size.unwrap_or(""))});
            }
            (Some(given.and_then(|size| size.parse().ok()).unwrap_or(2048u32)), None)
        }
        "ecdsa" => {
            if given.is_some_and(|size| !["256", "384", "521"].contains(&size)) {
                return json!({"status": "failed", "message": format!("invalid key size {}", size.unwrap_or(""))});
            }
            // `switch ($size ?? '384')`: an empty size matches no curve and the key fails.
            let curve = match size.unwrap_or("384") {
                "256" => Some("prime256v1"),
                "384" => Some("secp384r1"),
                "521" => Some("secp521r1"),
                _ => None,
            };
            (None, curve)
        }
        _ => return json!({"status": "failed", "message": format!("invalid type {kind}")}),
    };
    if rsa_bits.is_none() && curve.is_none() {
        return json!({"status": "failed", "message": "unable to generate key"});
    }
    let curve = curve.map(str::to_string);
    let generated = tokio::task::spawn_blocking(move || ossl::generate_key(rsa_bits, curve.as_deref())).await;
    match generated {
        Ok(Ok((public, private))) => json!({"pubkey": public, "privkey": private, "status": "ok"}),
        _ => json!({"status": "failed", "message": "unable to generate key"}),
    }
}

/// `IPsec::parseCryptographicKey()`: (size, fingerprint) or the message PHP raises.
fn parse_cryptographic_key(text: &str, public: bool) -> Result<(u64, String), String> {
    let kind = if public { "public" } else { "private" };
    let details = ossl::load_key(text, public).map_err(|error| format!("Could not load potentially invalid {kind} key: {error}"))?;
    if details.kind != 0 && details.kind != 3 {
        return Err(format!("Unsupported OpenSSL key type [{}] for {kind} key, expected RSA or EC.", details.kind));
    }
    Ok((details.bits, ossl::fingerprint(&details.public_pem)))
}

/// `IPsec::validateKeyPair()`: messages per field plus the keySize and
/// keyFingerprint the validation stores on the node.
pub fn validate_key_pair(public_key: &str, private_key: &str) -> (Vec<(String, String)>, String, String) {
    let mut messages = Vec::new();
    let mut keys: [Option<(u64, String)>; 2] = [None, None];
    for (slot, (field, text, public)) in [("publicKey", public_key, true), ("privateKey", private_key, false)].into_iter().enumerate() {
        if !text.is_empty() {
            match parse_cryptographic_key(text, public) {
                Ok(parsed) => keys[slot] = Some(parsed),
                Err(message) => messages.push((field.to_string(), message)),
            }
        }
    }
    if let (Some(public), Some(private)) = (&keys[0], &keys[1]) {
        if public.1 != private.1 {
            messages.push(("privateKey".to_string(), "This private key does not belong to the given public key.".to_string()));
        }
    }
    let (size, fingerprint) = keys[0].clone().map(|(size, fingerprint)| (size.to_string(), fingerprint)).unwrap_or_else(|| ("0".to_string(), String::new()));
    (messages, size, fingerprint)
}

/// `addItemAction` / `setItemAction` of the key pairs: `setBase`/`addBase`
/// plus `IPsec::performValidation()`, which checks (and measures) the keys
/// of a pair whose keyType, publicKey or privateKey changed.
async fn key_pair_write(app: &App, uuid: Option<&str>, body: Option<&Value>) -> Value {
    const PATH: &str = "keyPairs.keyPair";
    let Some(posted) = mvc::posted(body, "keyPair").cloned() else {
        return json!({"result": "failed"});
    };
    if uuid.is_some_and(str::is_empty) {
        return json!({"result": "failed"});
    }
    let current: Option<Vec<(String, NodeValue)>> = mvc::load(app, IPSEC).ok().and_then(|loaded| {
        let items = loaded.model.array(&loaded.bound, PATH).ok()?;
        match uuid.and_then(|uuid| items.iter().find(|item| item.uuid == uuid)) {
            Some(item) => Some(item.children.clone()),
            None => loaded.model.new_item(PATH).ok().map(|(_, children)| children),
        }
    });
    let current = current.unwrap_or_default();
    let value = |name: &str| posted.get(name).map(|value| text(Some(value))).unwrap_or_else(|| leaf_text(&current, name));
    let changed = ["keyType", "publicKey", "privateKey"].iter().any(|name| value(name) != leaf_text(&current, name));
    let mut body = body.cloned().unwrap_or(Value::Null);
    let mut messages = Vec::new();
    if changed && !value("keyType").is_empty() {
        let (public, private) = (value("publicKey"), value("privateKey"));
        let checked = tokio::task::spawn_blocking(move || validate_key_pair(&public, &private)).await.unwrap_or_default();
        messages = checked.0;
        body["keyPair"]["keySize"] = json!(checked.1);
        body["keyPair"]["keyFingerprint"] = json!(checked.2);
    }
    mvc::write(app, IPSEC, |model, document| {
        let result = match uuid {
            Some(uuid) => mvc::set_in(model, document, "keyPair", PATH, uuid, &body),
            None => mvc::add_in(model, document, "keyPair", PATH, &body),
        };
        if messages.is_empty() {
            return result;
        }
        let mut validations = result.get("validations").and_then(Value::as_object).cloned().unwrap_or_default();
        for (field, message) in &messages {
            let entry = validations.entry(format!("keyPair.{field}")).or_insert(Value::Null);
            *entry = match entry.take() {
                Value::Null => Value::String(message.clone()),
                Value::String(first) => json!([first, message]),
                Value::Array(mut list) => {
                    list.push(Value::String(message.clone()));
                    Value::Array(list)
                }
                other => other,
            };
        }
        json!({"result": "failed", "validations": validations})
    })
}

/// `ApiMutableServiceControllerBase::statusAction` for `ipsec`.
async fn service_status(app: &App) -> Value {
    let response = crate::configd::run(&app.inner.configd_socket, "'ipsec' status").await.unwrap_or_default();
    let enabled = service_enabled(app);
    let status = if response.find("not running").is_some_and(|at| at > 0) {
        if enabled {
            "stopped"
        } else {
            "disabled"
        }
    } else if response.find("is running").is_some_and(|at| at > 0) {
        "running"
    } else if !enabled {
        "disabled"
    } else {
        "unknown"
    };
    json!({"status": status, "widget": {"caption_restart": "Restart", "caption_start": "Start", "caption_stop": "Stop"}})
}

/// `general.enabled` is a LegacyLinkField onto `ipsec/enable`.
fn service_enabled(app: &App) -> bool {
    mvc::load(app, IPSEC).ok().is_some_and(|loaded| {
        loaded
            .bound
            .nodes
            .iter()
            .find(|(name, _)| name == "general")
            .and_then(|(_, value)| match value {
                NodeValue::Container(children) => Some(leaf_text(children, "enabled") == "1"),
                _ => None,
            })
            .unwrap_or(false)
    })
}

/// `reconfigureAction` with force-restart off, registration and filter reload on.
async fn reconfigure(app: &App, post: bool) -> Value {
    if !post {
        return json!({"status": "failed"});
    }
    let socket = &app.inner.configd_socket;
    let enabled = service_enabled(app);
    if !enabled {
        let _ = crate::configd::run(socket, "'ipsec' stop").await;
    }
    let _ = crate::configd::run(socket, "interface invoke registration").await;
    let _ = crate::configd::run(socket, "filter reload skip_alias").await;
    let rendered = crate::configd::run(socket, &configdp("template reload", &["OPNsense/IPsec"])).await.unwrap_or_default();
    if rendered.trim() != "OK" {
        return json!({"errorMessage": "Template generation failed for internal service \"ipsec\". See backend log for details.", "errorTitle": "Configuration exception"});
    }
    if enabled {
        if service_status(app).await["status"] != "running" {
            let _ = crate::configd::run(socket, "'ipsec' start").await;
        } else {
            let _ = crate::configd::run(socket, "'ipsec' reload").await;
        }
    }
    json!({"status": "ok"})
}

async fn apply_config(app: &App, post: bool) -> Value {
    if !post {
        return json!({"status": "failed"});
    }
    let reply = crate::configd::run(&app.inner.configd_socket, "ipsec reload").await.unwrap_or_default();
    if reply.trim() == "OK" {
        let _ = std::fs::remove_file(DIRTY);
        return json!({"status": "ok", "message": "The changes have been applied successfully."});
    }
    json!({"status": "failed"})
}

async fn configd_json(app: &App, event: &str) -> Option<Value> {
    let reply = crate::configd::run(&app.inner.configd_socket, event).await.ok()?;
    serde_json::from_str(reply.trim()).ok()
}

fn php_empty(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => true,
        Some(Value::Array(items)) => items.is_empty(),
        Some(Value::Object(map)) => map.is_empty(),
        Some(Value::String(text)) => text.is_empty() || text == "0",
        Some(Value::Bool(flag)) => !flag,
        Some(Value::Number(number)) => number.as_f64() == Some(0.0),
    }
}

fn records_of(value: Option<&Value>) -> Vec<Map<String, Value>> {
    match value {
        Some(Value::Array(items)) => items.iter().filter_map(|item| item.as_object().cloned()).collect(),
        Some(Value::Object(map)) => map.values().filter_map(|item| item.as_object().cloned()).collect(),
        _ => Vec::new(),
    }
}

async fn leases_search(app: &App, body: Option<&Value>, query: Option<&str>) -> Value {
    let data = configd_json(app, "ipsec list leases").await;
    let records = if php_empty(data.as_ref()) || php_empty(data.as_ref().and_then(|data| data.get("leases"))) { Vec::new() } else { records_of(data.as_ref().and_then(|data| data.get("leases"))) };
    let pools: Vec<String> = match param(body, query, "pool") {
        Some(Value::Array(items)) => items.iter().map(|item| text(Some(item))).collect(),
        Some(Value::String(single)) if !single.is_empty() => vec![single],
        _ => Vec::new(),
    };
    if pools.is_empty() {
        return search_recordset(records, body, None);
    }
    let filter = |record: &Map<String, Value>| pools.contains(&text(record.get("pool")));
    search_recordset(records, body, Some(&filter))
}

async fn leases_pools(app: &App) -> Value {
    let data = configd_json(app, "ipsec list leases").await;
    match data {
        Some(data) if !php_empty(Some(&data)) && !php_empty(data.get("pools")) => data,
        _ => json!({"pools": []}),
    }
}

/// Legacy phase1/phase2 and swanctl children by reqid, as SAD/SPD searches link them.
fn reqid_links(app: &App) -> Vec<(String, Map<String, Value>)> {
    let Ok(loaded) = mvc::load(app, SWANCTL) else {
        return Vec::new();
    };
    let mut links: Vec<(String, Map<String, Value>)> = Vec::new();
    if let Some(ipsec) = loaded.document.root.child("ipsec") {
        let phase1s: Vec<(String, String)> = ipsec
            .children_named("phase1")
            .map(|p1| (p1.child("ikeid").map(|node| node.text()).unwrap_or_default(), p1.child("descr").map(|node| node.text()).unwrap_or_default()))
            .filter(|(id, _)| !id.is_empty())
            .collect();
        for p2 in ipsec.children_named("phase2") {
            let field = |name: &str| p2.child(name).map(|node| node.text()).unwrap_or_default();
            if let Some((_, p1descr)) = phase1s.iter().find(|(id, _)| *id == field("ikeid")) {
                if !field("reqid").is_empty() {
                    let mut map = Map::new();
                    map.insert("ikeid".into(), json!(field("ikeid")));
                    map.insert("phase1desc".into(), json!(p1descr));
                    map.insert("phase2desc".into(), json!(field("descr")));
                    links.push((field("reqid"), map));
                }
            }
        }
    }
    let connections = loaded.model.array(&loaded.bound, CONN).cloned().unwrap_or_default();
    for child in loaded.model.array(&loaded.bound, "children.child").cloned().unwrap_or_default() {
        let reqid = leaf_text(&child.children, "reqid");
        if reqid.is_empty() || links.iter().any(|(id, _)| *id == reqid) {
            continue;
        }
        let connection = leaf_text(&child.children, "connection");
        let description = connections.iter().find(|item| item.uuid == connection).map(|item| leaf_text(&item.children, "description")).unwrap_or_default();
        let mut map = Map::new();
        map.insert("ikeid".into(), json!(connection));
        map.insert("phase1desc".into(), json!(description));
        map.insert("phase2desc".into(), json!(leaf_text(&child.children, "description")));
        links.push((reqid, map));
    }
    links
}

async fn sad_spd_search(app: &App, event: &str, body: Option<&Value>) -> Value {
    let data = configd_json(app, event).await;
    let mut records = if php_empty(data.as_ref()) || php_empty(data.as_ref().and_then(|data| data.get("records"))) { Vec::new() } else { records_of(data.as_ref().and_then(|data| data.get("records"))) };
    let links = reqid_links(app);
    for record in records.iter_mut() {
        let reqid = text(record.get("reqid"));
        match links.iter().find(|(id, _)| !reqid.is_empty() && reqid != "0" && *id == reqid) {
            Some((_, link)) => {
                for (key, value) in link {
                    record.insert(key.clone(), value.clone());
                }
            }
            None => {
                for key in ["ikeid", "phase1desc", "phase2desc"] {
                    record.insert(key.into(), Value::Null);
                }
            }
        }
    }
    search_recordset(records, body, None)
}

async fn delete_entry(app: &App, post: bool, event: &str, id: &str) -> Value {
    if !post {
        return json!({"result": "failed"});
    }
    match configd_json(app, &configdp(event, &[id])).await {
        Some(Value::Object(mut map)) if !map.is_empty() => {
            map.insert("result".into(), json!("ok"));
            Value::Object(map)
        }
        _ => json!({"result": "failed"}),
    }
}

fn is_v4_uuid(text: &str) -> bool {
    let parts: Vec<&str> = text.split('-').collect();
    parts.len() == 5
        && [8, 4, 4, 4, 12].iter().zip(&parts).all(|(len, part)| part.len() == *len && part.chars().all(|ch| matches!(ch, '0'..='9' | 'a'..='f')))
        && parts[2].starts_with('4')
        && parts[3].starts_with(['8', '9', 'a', 'b'])
}

fn phase1_descriptions(app: &App) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let Ok(loaded) = mvc::load(app, SWANCTL) else {
        return out;
    };
    if let Some(ipsec) = loaded.document.root.child("ipsec") {
        for p1 in ipsec.children_named("phase1") {
            let id = p1.child("ikeid").map(|node| node.text()).unwrap_or_default();
            if !id.is_empty() {
                out.push((id, p1.child("descr").map(|node| node.text()).unwrap_or_default()));
            }
        }
    }
    for item in loaded.model.array(&loaded.bound, CONN).cloned().unwrap_or_default() {
        out.push((item.uuid.clone(), leaf_text(&item.children, "description")));
    }
    out
}

fn number(value: Option<&Value>) -> i64 {
    match value {
        Some(Value::Number(number)) => number.as_i64().unwrap_or(0),
        Some(Value::String(text)) => text.trim().parse().unwrap_or(0),
        _ => 0,
    }
}

pub fn phase1_records(data: &Value, descriptions: &[(String, String)]) -> Vec<Map<String, Value>> {
    let mut records = Vec::new();
    let Some(connections) = data.as_object() else {
        return records;
    };
    for (conn, payload) in connections {
        let mut record = payload.as_object().cloned().unwrap_or_default();
        let ikeid = if is_v4_uuid(conn) { conn.clone() } else { conn.split('-').next().unwrap_or("").chars().skip(3).collect() };
        record.insert("ikeid".into(), json!(ikeid));
        record.insert("phase1desc".into(), Value::Null);
        record.insert("name".into(), json!(conn));
        if let Some((_, description)) = descriptions.iter().find(|(id, _)| *id == ikeid).filter(|(_, description)| !description.is_empty()) {
            record.insert("phase1desc".into(), json!(description));
        }
        let sas = record.get("sas").cloned();
        record.insert("connected".into(), json!(!php_empty(sas.as_ref())));
        let mut totals = [("bytes-in", 0i64), ("bytes-out", 0), ("packets-in", 0), ("packets-out", 0)];
        let mut install: Value = Value::Null;
        for sa in records_of(sas.as_ref()) {
            for csa in records_of(sa.get("child-sas")) {
                for (field, total) in totals.iter_mut() {
                    *total += number(csa.get(*field));
                }
                let time = number(csa.get("install-time"));
                if install.is_null() || time > number(Some(&install)) {
                    install = json!(time);
                }
            }
        }
        record.insert("install-time".into(), install);
        for (field, total) in totals {
            record.insert(field.into(), json!(total));
        }
        record.shift_remove("children");
        record.shift_remove("sas");
        records.push(record);
    }
    records
}

async fn phase1(app: &App, body: Option<&Value>) -> Value {
    let data = configd_json(app, "ipsec list status").await.unwrap_or(Value::Null);
    search_recordset(phase1_records(&data, &phase1_descriptions(app)), body, None)
}

async fn phase2(app: &App, body: Option<&Value>) -> Value {
    let selected = text(body.and_then(|body| body.get("id")));
    let data = configd_json(app, "ipsec list status").await.unwrap_or(Value::Null);
    let mut records = Vec::new();
    let Ok(loaded) = mvc::load(app, SWANCTL) else {
        return search_recordset(records, body, None);
    };
    let mut reqids: Vec<(String, Map<String, Value>)> = Vec::new();
    if let Some(ipsec) = loaded.document.root.child("ipsec") {
        for p2 in ipsec.children_named("phase2") {
            let field = |name: &str| p2.child(name).map(|node| node.text()).unwrap_or_default();
            if !field("reqid").is_empty() {
                let mut map = Map::new();
                map.insert("ikeid".into(), json!(field("ikeid")));
                map.insert("phase2desc".into(), json!(field("descr")));
                reqids.push((field("reqid"), map));
            }
        }
    }
    let children = loaded.model.array(&loaded.bound, "children.child").cloned().unwrap_or_default();
    if let Some(sas) = data.get(&selected).and_then(|conn| conn.get("sas")) {
        for sa in records_of(Some(sas)) {
            for csa in records_of(sa.get("child-sas")) {
                let mut record = csa.clone();
                record.insert("remote-host".into(), sa.get("remote-host").cloned().unwrap_or(Value::Null));
                let reqid = text(csa.get("reqid"));
                if let Some((_, link)) = reqids.iter().find(|(id, _)| *id == reqid) {
                    record.extend(link.clone());
                } else if let Some(child) = children.iter().find(|child| child.uuid == text(csa.get("name"))) {
                    record.insert("ikeid".into(), json!(leaf_text(&child.children, "connection")));
                    record.insert("phase2desc".into(), json!(leaf_text(&child.children, "description")));
                }
                for value in record.values_mut() {
                    if let Value::Array(items) = value {
                        *value = json!(items.iter().map(|item| text(Some(item))).collect::<Vec<_>>().join(" , "));
                    }
                }
                records.push(record);
            }
        }
    }
    search_recordset(records, body, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phase1_aggregates_child_sas() {
        let data = json!({
            "con1-000": {"version": 2, "sas": [{"child-sas": {"a": {"bytes-in": "10", "bytes-out": "4", "packets-in": "1", "packets-out": "2", "install-time": "30"}}}], "children": {}},
            "da84a43f-7b94-4ce0-b6e4-6048a5d4dd55": {"version": 2, "sas": []}
        });
        let records = phase1_records(&data, &[("1".into(), "legacy".into()), ("da84a43f-7b94-4ce0-b6e4-6048a5d4dd55".into(), "mvc".into())]);
        assert_eq!(records[0]["ikeid"], "1");
        assert_eq!(records[0]["phase1desc"], "legacy");
        assert_eq!(records[0]["bytes-in"], 10);
        assert_eq!(records[0]["install-time"], 30);
        assert_eq!(records[0]["connected"], true);
        assert!(records[0].get("sas").is_none());
        assert_eq!(records[1]["phase1desc"], "mvc");
        assert_eq!(records[1]["connected"], false);
    }
}
