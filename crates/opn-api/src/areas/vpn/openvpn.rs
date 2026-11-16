//! `OPNsense\OpenVPN\Api\{Instances,ClientOverwrites,Service,Export}Controller`.

use axum::response::{IntoResponse, Response};
use opn_model::{ArrayItem, Document};
use serde_json::{json, Map, Value};

use super::export;
use super::meta::leaf_text;
use super::mvc::{self, Search, EXPORT, OPENVPN};
use super::php::{configdp, param, reply, respond, search_recordset, text, J};
use crate::areas::Request;
use crate::App;

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    let body = request.body;
    let arg = request.arg(0);
    let uuid = arg.unwrap_or("");
    let post = !request.is_get;
    Some(match (request.controller, request.action) {
        ("instances", "search") => reply(mvc::search(app, OPENVPN, Search::new("Instances.Instance"), body)),
        ("instances", "get") => {
            let copy = param(body, request.uri.query(), "fetchmode").map(|value| text(Some(&value))) == Some("copy".into());
            let mut result = mvc::get(app, OPENVPN, "instance", "Instances.Instance", arg);
            if copy {
                if let J::Obj(pairs) = &mut result {
                    if let Some((_, J::Obj(fields))) = pairs.first_mut() {
                        if let Some(slot) = fields.iter_mut().find(|(key, _)| key == "vpnid") {
                            slot.1 = J::Null;
                        }
                    }
                }
            }
            respond(&result)
        }
        ("instances", "add") if post => reply(add_instance(app, body)),
        ("instances", "set") if post => reply(set_instance(app, uuid, body)),
        ("instances", "del") if post => reply(mvc::del(app, OPENVPN, "Instances.Instance", uuid)),
        ("instances", "toggle") if post => reply(mvc::toggle(app, OPENVPN, "Instances.Instance", uuid, request.arg(1))),
        ("instances", "search_static_key") => {
            reply(mvc::search(app, OPENVPN, Search { fields: Some(&["description"]), ..Search::new("StaticKeys.StaticKey") }, body))
        }
        ("instances", "get_static_key") => respond(&mvc::get(app, OPENVPN, "statickey", "StaticKeys.StaticKey", arg)),
        ("instances", "add_static_key") if post => reply(mvc::add(app, OPENVPN, "statickey", "StaticKeys.StaticKey", body)),
        ("instances", "set_static_key") if post => reply(mvc::set(app, OPENVPN, "statickey", "StaticKeys.StaticKey", uuid, body)),
        ("instances", "del_static_key") if post => reply(mvc::del(app, OPENVPN, "StaticKeys.StaticKey", uuid)),
        ("instances", "gen_key") => reply(gen_key(app, arg.unwrap_or("secret")).await),
        ("client_overwrites", "search") => reply(mvc::search(app, OPENVPN, Search::new("Overwrites.Overwrite"), body)),
        ("client_overwrites", "get") => respond(&mvc::get(app, OPENVPN, "cso", "Overwrites.Overwrite", arg)),
        ("client_overwrites", "add") if post => reply(mvc::add(app, OPENVPN, "cso", "Overwrites.Overwrite", body)),
        ("client_overwrites", "set") if post => reply(mvc::set(app, OPENVPN, "cso", "Overwrites.Overwrite", uuid, body)),
        ("client_overwrites", "del") if post => reply(mvc::del(app, OPENVPN, "Overwrites.Overwrite", uuid)),
        ("client_overwrites", "toggle") if post => reply(mvc::toggle(app, OPENVPN, "Overwrites.Overwrite", uuid, request.arg(1))),
        ("service", "search_sessions") => reply(search_sessions(app, body, request.uri.query()).await),
        ("service", "search_routes") => reply(search_routes(app, body, request.uri.query()).await),
        ("service", "kill_session") => reply(kill_session(app, post, body).await),
        ("service", action @ ("start_service" | "stop_service" | "restart_service")) => {
            if !post || arg.is_none() {
                reply(json!({"result": "failed"}))
            } else {
                let verb = action.trim_end_matches("_service");
                let _ = crate::configd::run(&app.inner.configd_socket, &configdp(&format!("service {verb}"), &["openvpn", uuid])).await;
                reply(json!({"result": "ok"}))
            }
        }
        ("service", "reconfigure") => {
            if !post {
                reply(json!({"result": "failed"}))
            } else {
                let _ = crate::configd::run(&app.inner.configd_socket, "openvpn configure").await;
                let _ = crate::configd::run(&app.inner.configd_socket, "interface invoke registration").await;
                reply(json!({"result": "ok"}))
            }
        }
        ("export", "providers") => reply(providers(app).await),
        ("export", "templates") => reply(templates()),
        ("export", "accounts") => respond(&accounts(app, uuid)),
        ("export", "validate_presets") => reply(presets(app, uuid, post, body, false)),
        ("export", "store_presets") => reply(presets(app, uuid, post, body, true)),
        ("export", "download") => match download(app, post, uuid, request.arg(1), body).await {
            Ok(value) => reply(value),
            Err(value) => (axum::http::StatusCode::INTERNAL_SERVER_ERROR, axum::Json(value)).into_response(),
        },
        _ => return None,
    })
}

/// Legacy `openvpn-server`/`openvpn-client` vpnids plus the instances' own.
fn used_vpnids(document: &Document, items: &[ArrayItem]) -> Vec<(String, String)> {
    let mut used = Vec::new();
    if let Some(openvpn) = document.root.child("openvpn") {
        for kind in ["openvpn-server", "openvpn-client"] {
            for item in openvpn.children_named(kind) {
                if let Some(vpnid) = item.child("vpnid") {
                    used.push((String::new(), vpnid.text()));
                }
            }
        }
    }
    for item in items {
        let vpnid = leaf_text(&item.children, "vpnid");
        if !vpnid.is_empty() {
            used.push((item.uuid.clone(), vpnid));
        }
    }
    used
}

/// `VPNIdField::setValue('')` picks the first free id; the posted value otherwise.
fn with_vpnid(document: &Document, model: &opn_model::Model, body: Option<&Value>, own: &str) -> Value {
    let mut body = body.cloned().unwrap_or(Value::Null);
    let Some(instance) = body.get_mut("instance").and_then(Value::as_object_mut) else {
        return body;
    };
    if instance.get("vpnid").map(|value| text(Some(value)).is_empty()) == Some(true) {
        let bound = model.bind(document);
        let items = model.array(&bound, "Instances.Instance").cloned().unwrap_or_default();
        let used = used_vpnids(document, &items);
        let free = (1..).find(|id: &u32| !used.iter().any(|(uuid, vpnid)| vpnid == &id.to_string() && uuid != own)).unwrap_or(1);
        instance.insert("vpnid".into(), Value::String(free.to_string()));
    }
    body
}

fn unique_vpnid(document: &Document, model: &opn_model::Model, body: &Value, own: &str) -> Option<Value> {
    let vpnid = text(body.get("instance").and_then(|instance| instance.get("vpnid")));
    if vpnid.is_empty() {
        return None;
    }
    let bound = model.bind(document);
    let items = model.array(&bound, "Instances.Instance").cloned().unwrap_or_default();
    let clash = used_vpnids(document, &items).iter().any(|(uuid, used)| used == &vpnid && uuid != own);
    clash.then(|| json!({"result": "failed", "validations": {"instance.vpnid": "Value should be unique"}}))
}

fn add_instance(app: &App, body: Option<&Value>) -> Value {
    if mvc::posted(body, "instance").is_none() {
        return json!({"result": "failed"});
    }
    mvc::write(app, OPENVPN, |model, document| {
        let body = with_vpnid(document, model, body, "");
        if let Some(failed) = unique_vpnid(document, model, &body, "") {
            return failed;
        }
        mvc::add_in(model, document, "instance", "Instances.Instance", &body)
    })
}

fn set_instance(app: &App, uuid: &str, body: Option<&Value>) -> Value {
    if mvc::posted(body, "instance").is_none() || uuid.is_empty() {
        return json!({"result": "failed"});
    }
    mvc::write(app, OPENVPN, |model, document| {
        let body = with_vpnid(document, model, body, uuid);
        if let Some(failed) = unique_vpnid(document, model, &body, uuid) {
            return failed;
        }
        mvc::set_in(model, document, "instance", "Instances.Instance", uuid, &body)
    })
}

async fn gen_key(app: &App, kind: &str) -> Value {
    if !["secret", "auth-token", "tls-auth", "tls-crypt", "tls-crypt-v2-server"].contains(&kind) {
        return json!({"result": "failed", "message": "unknown key type"});
    }
    match crate::configd::run(&app.inner.configd_socket, &configdp("openvpn genkey", &[kind])).await {
        Ok(key) => json!({"result": "ok", "key": key.trim()}),
        Err(_) => json!({"result": "failed"}),
    }
}

/// `ServiceController::getConfigs($role)`: vpnid/uuid → description + enabled.
fn configs(app: &App, role: &str) -> Vec<(String, String, String)> {
    let Ok(loaded) = mvc::load(app, OPENVPN) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(openvpn) = loaded.document.root.child("openvpn") {
        for item in openvpn.children_named(&format!("openvpn-{role}")) {
            let vpnid = item.child("vpnid").map(|node| node.text()).unwrap_or_default();
            if !vpnid.is_empty() {
                let enabled = if item.child("disable").map(|node| node.text()).unwrap_or_default().is_empty() { "1" } else { "0" };
                out.push((vpnid, item.child("description").map(|node| node.text()).unwrap_or_default(), enabled.to_string()));
            }
        }
    }
    for item in loaded.model.array(&loaded.bound, "Instances.Instance").cloned().unwrap_or_default() {
        if leaf_text(&item.children, "role") == role {
            out.push((item.uuid.clone(), leaf_text(&item.children, "description"), leaf_text(&item.children, "enabled")));
        }
    }
    out
}

fn roles(body: Option<&Value>, query: Option<&str>) -> Vec<&'static str> {
    let wanted = param(body, query, "type");
    match wanted {
        Some(Value::Array(items)) => ["client", "server"].into_iter().filter(|role| items.iter().any(|item| item.as_str() == Some(role))).collect(),
        _ => vec!["client", "server"],
    }
}

async fn connections(app: &App) -> Value {
    crate::configd::run(&app.inner.configd_socket, "openvpn connections client,server")
        .await
        .ok()
        .and_then(|body| serde_json::from_str::<Value>(body.trim()).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}))
}

fn php_date(timestamp: i64) -> String {
    // date('Y-m-d H:i:s') in the guest's zone; the guest runs UTC unless configured otherwise.
    let days = timestamp.div_euclid(86_400);
    let secs = timestamp.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}", secs / 3600, (secs % 3600) / 60, secs % 60)
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// `(id, description, enabled)` of the configured servers or clients.
pub type Configs<'a> = &'a dyn Fn(&str) -> Vec<(String, String, String)>;

pub fn sessions_from(data: &Value, configs: Configs, roles: &[&str]) -> Vec<Map<String, Value>> {
    let mut records: Vec<Map<String, Value>> = Vec::new();
    for role in roles {
        let config = configs(role);
        let mut vpnids = Vec::new();
        if let Some(entries) = data.get(*role).and_then(Value::as_object) {
            for (idx, stats) in entries {
                vpnids.push(idx.clone());
                let mut stats = stats.as_object().cloned().unwrap_or_default();
                stats.insert("type".into(), json!(role));
                stats.insert("id".into(), json!(idx));
                stats.insert("description".into(), json!(""));
                if let Some(timestamp) = stats.get("timestamp").and_then(Value::as_i64).filter(|ts| *ts != 0) {
                    stats.insert("connected_since".into(), json!(php_date(timestamp)));
                }
                if let Some((_, description, _)) = config.iter().find(|(id, _, _)| id == idx) {
                    stats.insert("description".into(), json!(description));
                }
                match stats.get("client_list").and_then(Value::as_array).filter(|list| !list.is_empty()).cloned() {
                    Some(clients) => {
                        for client in clients {
                            let mut record = stats.clone();
                            if let Some(client) = client.as_object() {
                                for (key, value) in client {
                                    record.insert(key.clone(), value.clone());
                                }
                            }
                            let real = text(client.get("real_address"));
                            record.insert("id".into(), json!(format!("{idx}_{real}")));
                            record.insert("is_client".into(), json!(true));
                            record.shift_remove("client_list");
                            record.shift_remove("routing_table");
                            records.push(record);
                        }
                    }
                    None => records.push(stats),
                }
            }
        }
        for (idx, description, enabled) in config {
            if !vpnids.contains(&idx) && !enabled.is_empty() && enabled != "0" {
                let mut record = Map::new();
                record.insert("id".into(), json!(idx));
                record.insert("service_id".into(), json!(format!("openvpn/{idx}")));
                record.insert("type".into(), json!(role));
                record.insert("description".into(), json!(description));
                records.push(record);
            }
        }
    }
    let mut keys: Vec<String> = Vec::new();
    for record in &records {
        for key in record.keys() {
            if !keys.contains(key) {
                keys.push(key.clone());
            }
        }
    }
    for record in records.iter_mut() {
        for key in &keys {
            record.entry(key.clone()).or_insert(Value::Null);
        }
    }
    records
}

async fn search_sessions(app: &App, body: Option<&Value>, query: Option<&str>) -> Value {
    let data = connections(app).await;
    let roles = roles(body, query);
    let records = sessions_from(&data, &|role| configs(app, role), &roles);
    search_recordset(records, body, None)
}

async fn search_routes(app: &App, body: Option<&Value>, query: Option<&str>) -> Value {
    let data = connections(app).await;
    let mut records = Vec::new();
    for role in roles(body, query) {
        let Some(entries) = data.get(role).and_then(Value::as_object) else {
            continue;
        };
        let config = configs(app, role);
        for (idx, payload) in entries {
            for route in payload.get("routing_table").and_then(Value::as_array).cloned().unwrap_or_default() {
                let mut route = route.as_object().cloned().unwrap_or_default();
                route.insert("type".into(), json!(role));
                route.insert("id".into(), json!(idx));
                let description = config.iter().find(|(id, _, _)| id == idx).map(|(_, description, _)| description.clone()).unwrap_or_default();
                route.insert("description".into(), json!(description));
                records.push(route);
            }
        }
    }
    search_recordset(records, body, None)
}

async fn kill_session(app: &App, post: bool, body: Option<&Value>) -> Value {
    if !post {
        return json!({"result": "failed"});
    }
    let server = body.and_then(|body| body.get("server_id")).map(|value| text(Some(value)));
    let session = body.and_then(|body| body.get("session_id")).map(|value| text(Some(value)));
    let (Some(server), Some(session)) = (server, session) else {
        return json!({"status": "invalid"});
    };
    let reply = crate::configd::run(&app.inner.configd_socket, &configdp("openvpn kill", &[&server, &session])).await;
    reply
        .ok()
        .and_then(|body| serde_json::from_str::<Value>(body.trim()).ok())
        .filter(|value| value.as_object().is_some_and(|map| !map.is_empty()) || value.as_array().is_some_and(|list| !list.is_empty()))
        .unwrap_or_else(|| json!({"result": "failed"}))
}

/// Export providers: the export templates PHP ships (`ExportFactory::listProviders`).
fn templates() -> Value {
    json!({
        "ArchiveOpenVPN": {"name": "Archive", "supportedOptions": ["plain_config", "p12_password", "random_local_port", "auth_nocache", "cryptoapi", "static_challenge"]},
        "PlainOpenVPN": {"name": "File Only", "supportedOptions": ["plain_config", "random_local_port", "auth_nocache", "cryptoapi", "static_challenge"]},
        "ViscosityVisz": {"name": "Viscosity (visz)", "supportedOptions": ["plain_config", "p12_password", "random_local_port", "auth_nocache", "cryptoapi", "static_challenge"]},
    })
}

/// `OpenVPN::getInstanceById` for enabled instances (`enabled` "0" is PHP-empty).
pub fn instance_by_id(document: &Document, items: &[ArrayItem], id: &str) -> Option<Map<String, Value>> {
    let item = items.iter().find(|item| {
        let enabled = leaf_text(&item.children, "enabled");
        !enabled.is_empty() && enabled != "0" && (leaf_text(&item.children, "vpnid") == id || item.uuid == id)
    })?;
    let field = |name: &str| leaf_text(&item.children, name);
    let caref = if !field("ca").is_empty() {
        Value::String(field("ca"))
    } else {
        document
            .root
            .children_named("cert")
            .find(|cert| cert.child("refid").map(|node| node.text()) == Some(field("cert")))
            .map(|cert| Value::String(cert.child("caref").map(|node| node.text()).unwrap_or_default()))
            .unwrap_or(Value::Null)
    };
    let local_group = if field("local_group").is_empty() {
        Value::Null
    } else {
        document
            .root
            .child("system")
            .and_then(|system| system.children_named("group").find(|group| group.child("gid").map(|node| node.text()) == Some(field("local_group"))))
            .map(|group| Value::String(group.child("name").map(|node| node.text()).unwrap_or_default()))
            .unwrap_or(Value::Null)
    };
    let mut out = Map::new();
    for (key, value) in [
        ("role", json!(field("role"))),
        ("vpnid", json!(field("vpnid"))),
        ("authmode", json!(field("authmode"))),
        ("local_group", local_group),
        ("cso_login_matching", json!(field("username_as_common_name"))),
        ("strictusercn", json!(field("strictusercn"))),
        ("dev_mode", json!(field("dev_type"))),
        ("topology_subnet", json!(if field("topology") == "subnet" { "1" } else { "0" })),
        ("local_port", json!(field("port"))),
        ("protocol", json!(field("proto"))),
        ("mode", json!(if field("authmode").is_empty() { "" } else { "server_tls_user" })),
        ("reneg-sec", json!(field("reneg-sec"))),
        ("certref", json!(field("cert"))),
        ("caref", caref),
        ("cert_depth", json!(field("cert_depth"))),
        ("digest", json!(field("auth"))),
        ("description", json!(field("description"))),
        ("use_ocsp", json!(!field("use_ocsp").is_empty() && field("use_ocsp") != "0")),
        ("crypto", json!(field("data-ciphers-fallback"))),
    ] {
        out.insert(key.to_string(), value);
    }
    // Filled from the static key by `instance_full`.
    out.insert("tls".into(), Value::Null);
    out.insert("tlsmode".into(), Value::Null);
    Some(out)
}

fn static_key(loaded: &mvc::Loaded, uuid: &str) -> Option<(String, String)> {
    let keys = loaded.model.array(&loaded.bound, "StaticKeys.StaticKey").ok()?;
    let item = keys.iter().find(|item| item.uuid == uuid)?;
    Some((leaf_text(&item.children, "mode"), base64(&leaf_text(&item.children, "key"))))
}

fn base64(text: &str) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes = text.as_bytes();
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        out.push(TABLE[(n >> 18) as usize & 63] as char);
        out.push(TABLE[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { TABLE[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[n as usize & 63] as char } else { '=' });
    }
    out
}

fn instance_full(loaded: &mvc::Loaded, id: &str) -> Option<Map<String, Value>> {
    let items = loaded.model.array(&loaded.bound, "Instances.Instance").ok()?;
    let Some(mut out) = instance_by_id(&loaded.document, items, id) else {
        return legacy_instance(&loaded.document, id);
    };
    let item = items.iter().find(|item| leaf_text(&item.children, "vpnid") == id || item.uuid == id)?;
    let tls = leaf_text(&item.children, "tls_key");
    if !tls.is_empty() {
        if let Some((mode, key)) = static_key(loaded, &tls) {
            out.insert("tls".into(), json!(key));
            out.insert("tlsmode".into(), json!(mode));
        }
    }
    Some(out)
}

/// `getInstanceById()` fallback: the legacy `openvpn-server` / `openvpn-client` pool.
fn legacy_instance(document: &Document, id: &str) -> Option<Map<String, Value>> {
    let openvpn = document.root.child("openvpn")?;
    for section in ["openvpn-server", "openvpn-client"] {
        for item in openvpn.children_named(section) {
            if item.child("vpnid").is_none() || item.child("vpnid").map(|node| node.text()).as_deref() != Some(id) {
                continue;
            }
            let field = |name: &str| json!(item.child(name).map(|node| node.text()).unwrap_or_default());
            let mut out = Map::new();
            out.insert("role".into(), json!(section.trim_start_matches("openvpn-")));
            for (key, source) in [
                ("vpnid", "vpnid"), ("authmode", "authmode"), ("local_group", "local_group"), ("cso_login_matching", "cso_login_matching"),
                ("strictusercn", "strictusercn"), ("dev_mode", "dev_mode"), ("topology_subnet", "topology_subnet"), ("local_port", "local_port"),
                ("protocol", "protocol"), ("mode", "mode"), ("reneg-sec", "reneg-sec"), ("tls", "tls"), ("tlsmode", "tlsmode"), ("certref", "certref"),
                ("caref", "caref"), ("cert_depth", "cert_depth"), ("description", "description"), ("compression", "compression"), ("crypto", "crypto"),
                ("digest", "digest"), ("interface", "interface"),
            ] {
                out.insert(key.into(), field(source));
            }
            out.insert("use_ocsp".into(), json!(false));
            return Some(out);
        }
    }
    None
}

/// `openvpnServers()`: legacy servers then enabled server instances.
fn servers(loaded: &mvc::Loaded) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    if let Some(openvpn) = loaded.document.root.child("openvpn") {
        for server in openvpn.children_named("openvpn-server") {
            if server.child("disable").map(|node| node.text()).unwrap_or_default().is_empty() {
                let text = |name: &str| server.child(name).map(|node| node.text()).unwrap_or_default();
                let mut name = if text("description").is_empty() { "server".to_string() } else { text("description") };
                name.push_str(&format!(" {}:{}", text("protocol"), text("local_port")));
                out.push((text("vpnid"), name, text("mode")));
            }
        }
    }
    for item in loaded.model.array(&loaded.bound, "Instances.Instance").cloned().unwrap_or_default() {
        let field = |name: &str| leaf_text(&item.children, name);
        if !field("enabled").is_empty() && field("enabled") != "0" && field("role") == "server" {
            let mut name = if field("description").is_empty() { "server".to_string() } else { field("description") };
            name.push_str(&format!(" {}:{}", field("proto"), field("port")));
            out.push((item.uuid.clone(), name, if field("authmode").is_empty() { String::new() } else { "server_tls_user".into() }));
        }
    }
    out
}

fn export_server(document: &Document, vpnid: &str) -> Map<String, Value> {
    let Ok(model) = super::meta::load_model(EXPORT.file) else {
        return Map::new();
    };
    let bound = model.bind(document);
    let items = model.array(&bound, "servers.server").cloned().unwrap_or_default();
    let children = match items.iter().find(|item| leaf_text(&item.children, "vpnid") == vpnid) {
        Some(item) => item.children.clone(),
        None => {
            let mut children = model.new_item("servers.server").map(|(_, children)| children).unwrap_or_default();
            super::meta::set_leaf(&mut children, "vpnid", vpnid);
            children
        }
    };
    children
        .iter()
        .filter_map(|(name, value)| match value {
            opn_model::NodeValue::Leaf(text) => Some((name.clone(), Value::String(text.clone()))),
            _ => None,
        })
        .collect()
}

async fn configured(app: &App, loaded: &mvc::Loaded, vpnid: &str, ifconfig: &mut Option<Value>) -> Map<String, Value> {
    let preset = export_server(&loaded.document, vpnid);
    let server = instance_full(loaded, vpnid).unwrap_or_default();
    let mut result = Map::new();
    let hostname = text(preset.get("hostname"));
    if !hostname.is_empty() {
        result.insert("hostname".into(), json!(hostname));
    } else if let Some(interface) = server.get("interface").map(|value| text(Some(value))).filter(|value| !value.is_empty()) {
        if ifconfig.is_none() {
            *ifconfig = crate::configd::run(&app.inner.configd_socket, "interface list ifconfig").await.ok().and_then(|body| serde_json::from_str(body.trim()).ok());
        }
        let device = loaded.document.root.child("interfaces").and_then(|interfaces| interfaces.child(&interface)).and_then(|node| node.child("if")).map(|node| node.text()).unwrap_or_default();
        if let Some(info) = ifconfig.as_ref().and_then(|ifconfig| ifconfig.get(&device)) {
            let family = if text(server.get("protocol")).contains('6') { "ipv6" } else { "ipv4" };
            if let Some(address) = info.get(family).and_then(|list| list.get(0)).and_then(|entry| entry.get("ipaddr")) {
                result.insert("hostname".into(), address.clone());
            }
        }
    }
    for (field, value) in &preset {
        let value_text = text(Some(value));
        if !value_text.is_empty() && value_text != "0" {
            result.insert(field.clone(), value.clone());
        } else if server.get(field).is_some_and(|value| !text(Some(value)).is_empty()) || !result.contains_key(field) {
            result.insert(field.clone(), server.get(field).cloned().unwrap_or(Value::Null));
        }
    }
    result
}

async fn providers(app: &App) -> Value {
    let Ok(loaded) = mvc::load(app, OPENVPN) else {
        return json!([]);
    };
    let mut ifconfig = None;
    let mut out = Map::new();
    for (vpnid, name, mode) in servers(&loaded) {
        let mut entry = Map::new();
        entry.insert("name".into(), json!(name));
        entry.insert("mode".into(), json!(mode));
        entry.insert("vpnid".into(), json!(vpnid));
        for (key, value) in configured(app, &loaded, &vpnid, &mut ifconfig).await {
            entry.insert(key, value);
        }
        out.insert(vpnid, Value::Object(entry));
    }
    if out.is_empty() {
        json!([])
    } else {
        Value::Object(out)
    }
}

fn accounts(app: &App, vpnid: &str) -> J {
    let mut pairs = vec![(
        String::new(),
        J::Obj(vec![("description".into(), J::str("(none) Exclude certificate from export")), ("users".into(), J::Arr(Vec::new()))]),
    )];
    if let Ok(loaded) = mvc::load(app, OPENVPN) {
        if let Some(server) = instance_full(&loaded, vpnid) {
            let caref = text(server.get("caref"));
            let users: Vec<String> = loaded
                .document
                .root
                .child("system")
                .map(|system| system.children_named("user").map(|user| user.child("name").map(|node| node.text()).unwrap_or_default()).collect())
                .unwrap_or_default();
            for cert in loaded.document.root.children_named("cert") {
                let field = |name: &str| cert.child(name).map(|node| node.text()).unwrap_or_default();
                if field("caref") != caref {
                    continue;
                }
                let mut list = Vec::new();
                if users.contains(&field("commonname")) && ["usr_cert", "combined_server_client"].contains(&field("cert_type").as_str()) {
                    list.push(J::str(field("commonname")));
                }
                pairs.push((field("refid"), J::Obj(vec![("description".into(), J::str(field("descr"))), ("users".into(), J::Arr(list))])));
            }
        }
    }
    J::Obj(pairs)
}

/// `validatePresetsAction` / `storePresetsAction`.
fn presets(app: &App, vpnid: &str, post: bool, body: Option<&Value>, store: bool) -> Value {
    if !post {
        return json!({"result": if store { "failed" } else { "" }});
    }
    let posted = body.and_then(|body| body.get("openvpn_export")).and_then(Value::as_object).cloned().unwrap_or_default();
    let run = |model: &opn_model::Model, document: &mut Document| -> Value {
        let mut bound = model.bind(document);
        let mut items = model.array(&bound, "servers.server").cloned().unwrap_or_default();
        let index = match items.iter().position(|item| leaf_text(&item.children, "vpnid") == vpnid) {
            Some(index) => index,
            None => {
                let Ok((uuid, mut children)) = model.new_item("servers.server") else {
                    return json!({"result": "failed"});
                };
                super::meta::set_leaf(&mut children, "vpnid", vpnid);
                items.push(ArrayItem { uuid, children });
                items.len() - 1
            }
        };
        let mut changed = false;
        let schema = model.item_schema("servers.server").map(|schema| schema.to_vec()).unwrap_or_default();
        let mut values = Map::new();
        for (key, value) in &posted {
            if items[index].children.iter().any(|(name, _)| name == key) {
                let new = match value {
                    Value::Array(list) => list.iter().map(|item| text(Some(item))).collect::<Vec<_>>().join(","),
                    other => text(Some(other)),
                };
                if leaf_text(&items[index].children, key) != new {
                    changed = true;
                }
                values.insert(key.clone(), Value::String(new));
            }
        }
        let _ = opn_model::Model::apply_map(&schema, &mut items[index].children, &values);
        let uuid = items[index].uuid.clone();
        if model.replace_items(&mut bound, "servers.server", items).is_err() {
            return json!({"result": "failed"});
        }
        let mut result = json!({"result": "ok", "changed": changed});
        let prefix = format!("servers.server.{uuid}.");
        let mut validations = Map::new();
        for issue in model.validate(&bound) {
            if let Some(field) = issue.reference.strip_prefix(&prefix) {
                validations.insert(format!("openvpn_export.{field}"), json!(issue.message));
            }
        }
        if !validations.is_empty() {
            result["result"] = json!("failed");
            result["validations"] = Value::Object(validations);
        } else if store && changed {
            model.write(document, &bound);
            result["result"] = json!("saved");
        }
        result
    };
    let result = mvc::write(app, EXPORT, run);
    if result["result"] == "saved" {
        let mut result = result;
        result["result"] = json!("ok");
        return result;
    }
    result
}

/// `downloadAction($vpnid, $certref)`: server + certificate data, the
/// stored (and posted) presets, then the selected provider's file.
/// `Err` carries the body PHP sends with HTTP 500 for a `UserException`.
async fn download(app: &App, post: bool, vpnid: &str, certref: Option<&str>, body: Option<&Value>) -> Result<Value, Value> {
    let failed = json!({"result": "failed"});
    if !post {
        return Ok(failed);
    }
    let Ok(loaded) = mvc::load(app, OPENVPN) else {
        return Ok(failed);
    };
    let Some(server) = instance_full(&loaded, vpnid) else {
        return Ok(failed);
    };
    let document = loaded.document.clone();
    let server_certref = text(server.get("certref"));
    let client_ref = certref.filter(|certref| !certref.is_empty()).map(str::to_string);
    let certs = tokio::task::spawn_blocking(move || {
        let server_cert = (!server_certref.is_empty()).then(|| export::certificate(&document, &server_certref)).flatten();
        let client_cert = client_ref.as_deref().map(|certref| export::certificate(&document, certref));
        (server_cert, client_cert)
    })
    .await
    .unwrap_or((None, None));
    let mut config = server;
    config.insert("server_ca_chain".into(), json!(""));
    config.insert("server_subject_name".into(), Value::Null);
    config.insert("server_cert_is_srv".into(), Value::Null);
    if let Some(cert) = certs.0 {
        config.insert("server_cert_is_srv".into(), json!(cert.info.is_server()));
        if cert.parsed {
            let name: String = cert.info.subject.iter().flat_map(|(key, values)| values.iter().map(move |value| format!("/{key}={value}"))).collect();
            config.insert("server_subject_name".into(), json!(name));
            config.insert("server_subject".into(), export::subject_value(&cert.info));
            config.insert(export::SUBJECT_ORDER.into(), json!(cert.info.subject.iter().map(|(key, _)| key.clone()).collect::<Vec<_>>()));
        } else {
            config.insert("server_subject_name".into(), json!(""));
            config.insert("server_subject".into(), json!(""));
        }
        if let Some(ca) = cert.ca {
            config.insert("server_ca_chain".into(), json!(ca));
        }
    }
    if let Some(client) = certs.1 {
        if let Some(cert) = client.filter(|cert| cert.info.common_name().is_some_and(|cn| !cn.is_empty())) {
            config.insert("client_cn".into(), json!(cert.info.common_name().unwrap_or_default()));
            config.insert("client_crt".into(), json!(cert.crt));
            config.insert("client_prv".into(), cert.prv.map(Value::String).unwrap_or(Value::Null));
        }
        if text(config.get("client_cn")).is_empty() {
            return Err(json!({"errorMessage": "Client certificate not found", "errorTitle": "OpenVPN export"}));
        }
    }
    let mut response = failed;
    if let Some(posted) = body.and_then(|body| body.get("openvpn_export")) {
        response = presets(app, vpnid, true, body, true);
        let password = text(posted.get("p12_password"));
        if !password.is_empty() && password != "0" {
            config.insert("p12_password".into(), json!(password));
        }
    }
    // Every preset field overwrites (`$value !== ""` is always true for a field object).
    if let Ok(document) = crate::load_config(app) {
        for (key, value) in export_server(&document, vpnid) {
            config.insert(key, value);
        }
    }
    if response["result"] != "ok" {
        return Ok(response);
    }
    let Some(template) = export::Template::from_name(&text(config.get("template"))) else {
        return Ok(response);
    };
    let mut crypt_v2_client_key = None;
    let tls = text(config.get("tls"));
    if !tls.is_empty() && text(config.get("tlsmode")) == "crypt-v2" {
        let event = configdp("openvpn genkey", &["tls-crypt-v2-client", &tls]);
        crypt_v2_client_key = crate::configd::run(&app.inner.configd_socket, &event).await.ok().map(|key| key.trim().to_string());
    }
    let job = export::Export { template, config, crypt_v2_client_key };
    let built = tokio::task::spawn_blocking(move || job.content().map(|content| (job.filename(), content))).await;
    match built {
        Ok(Ok((filename, content))) => {
            response["filename"] = json!(filename);
            response["filetype"] = json!(template.file_type());
            response["content"] = json!(super::ossl::base64_encode(&content));
            Ok(response)
        }
        Ok(Err(message)) => Err(json!({"errorMessage": message, "errorTitle": ""})),
        Err(_) => Err(json!({"errorMessage": "Unexpected error, check log for details"})),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sessions_merge_clients_and_idle_servers() {
        let data = json!({"server": {"abc": {"status": "ok", "timestamp": 0, "client_list": [{"common_name": "ada", "real_address": "192.0.2.1:1"}], "routing_table": []}}});
        let configs = |role: &str| -> Vec<(String, String, String)> {
            if role == "server" {
                vec![("abc".into(), "office".into(), "1".into()), ("def".into(), "spare".into(), "1".into()), ("off".into(), "off".into(), "0".into())]
            } else {
                Vec::new()
            }
        };
        let records = sessions_from(&data, &configs, &["client", "server"]);
        assert_eq!(records.len(), 2);
        assert_eq!(records[0]["id"], "abc_192.0.2.1:1");
        assert_eq!(records[0]["is_client"], true);
        assert_eq!(records[0]["description"], "office");
        assert!(records[0].get("client_list").is_none());
        assert_eq!(records[1]["service_id"], "openvpn/def");
        assert_eq!(records[1]["common_name"], Value::Null);
    }

    #[test]
    fn php_date_formats_utc() {
        assert_eq!(php_date(1_700_000_000), "2023-11-14 22:13:20");
        assert_eq!(base64("ab"), "YWI=");
    }
}
