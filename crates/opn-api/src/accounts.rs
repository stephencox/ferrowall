//! Users' API keys, authentication servers, configuration history, and firmware
//! settings. Backups stay in a directory next to the config file. Nothing is
//! read from `/conf` or `/var/crash`, and the host is not upgraded.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Map, Value};

use super::{
    configd, container_set, domain_ok, fixture_file, ip_ok, json_text, load_config, store_config,
    write_render, App, ContainerSpec, Json,
};
use opn_model::Document;

const FIRMWARE_SPEC: ContainerSpec = ContainerSpec {
    model: "OPNsense/Core/Firmware.xml",
    name: "firmware",
    sections: None,
};

pub fn add_api_key(app: &App, username: &str) -> Json<Value> {
    let _guard = app.inner.gate.lock().expect("lock");
    let mut document = match load_config(app) {
        Ok(document) => document,
        Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
    };
    if user_named(&document, username).is_none() {
        return Json(json!({"result": "failed", "errorMessage": "not found"}));
    }
    let key = match random_token() {
        Some(token) => token,
        None => return Json(json!({"result": "failed", "errorMessage": "no random source"})),
    };
    let secret = match random_token() {
        Some(token) => token,
        None => return Json(json!({"result": "failed", "errorMessage": "no random source"})),
    };
    let created = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs().to_string())
        .unwrap_or_else(|_| "0".into());
    let stored = format!(
        "{key}|sha256:{}|{created}|",
        super::password::sha256_hex(&secret)
    );
    let existing = user_apikeys(&document, username);
    let next = if existing.is_empty() {
        stored
    } else {
        format!("{existing}\n{stored}")
    };
    if !set_user_apikeys(&mut document, username, &next) {
        return Json(json!({"result": "failed", "errorMessage": "not found"}));
    }
    let hostname = document
        .root
        .child("system")
        .and_then(|system| system.child("hostname"))
        .map(|node| node.text())
        .unwrap_or_default();
    if let Err(message) = store_config(app, &document) {
        return Json(json!({"result": "failed", "errorMessage": message}));
    }
    Json(json!({"result": "ok", "key": key, "secret": secret, "hostname": hostname}))
}

pub fn search_api_keys(app: &App) -> Json<Value> {
    let _guard = app.inner.gate.lock().expect("lock");
    let document = match load_config(app) {
        Ok(document) => document,
        Err(message) => return Json(json!({"errorMessage": message})),
    };
    let mut rows = Vec::new();
    for user in user_elements(&document) {
            let username = user.child("name").map(|node| node.text()).unwrap_or_default();
            let blob = user.child("apikeys").map(|node| node.text()).unwrap_or_default();
            for line in blob.lines().filter(|line| !line.is_empty()) {
                let mut parts = line.splitn(4, '|');
                let key = parts.next().unwrap_or("").to_string();
                let _secret = parts.next();
                let created = parts.next().unwrap_or("").to_string();
                let descr = parts.next().unwrap_or("").to_string();
                if key.is_empty() {
                    continue;
                }
                rows.push(json!({
                    "username": username,
                    "key": key,
                    "id": key,
                    "created": created,
                    "descr": descr,
                }));
            }
    }
    let count = rows.len();
    Json(json!({"rows": rows, "rowCount": count, "total": count, "current": 1}))
}

pub fn del_api_key(app: &App, key: &str) -> Json<Value> {
    let _guard = app.inner.gate.lock().expect("lock");
    let mut document = match load_config(app) {
        Ok(document) => document,
        Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
    };
    let mut owner = None;
    let mut kept = String::new();
    for user in user_elements(&document) {
        let username = user.child("name").map(|node| node.text()).unwrap_or_default();
        let blob = user.child("apikeys").map(|node| node.text()).unwrap_or_default();
        if blob.lines().any(|line| line.split('|').next() == Some(key)) {
            owner = Some(username);
            kept = blob
                .lines()
                .filter(|line| line.split('|').next() != Some(key))
                .collect::<Vec<_>>()
                .join("\n");
            break;
        }
    }
    let Some(username) = owner else {
        return Json(json!({"result": "not found"}));
    };
    if !set_user_apikeys(&mut document, &username, &kept) {
        return Json(json!({"result": "not found"}));
    }
    if let Err(message) = store_config(app, &document) {
        return Json(json!({"result": "failed", "errorMessage": message}));
    }
    Json(json!({"result": "deleted"}))
}

pub fn auth_server_search(app: &App) -> Json<Value> {
    let _guard = app.inner.gate.lock().expect("lock");
    let document = match load_config(app) {
        Ok(document) => document,
        Err(message) => return Json(json!({"errorMessage": message})),
    };
    let mut rows = Vec::new();
    if let Some(system) = document.root.child("system") {
        for server in system.children_named("authserver") {
            rows.push(json!({
                "uuid": text_of(server, "name"),
                "name": text_of(server, "name"),
                "type": text_of(server, "type"),
                "host": text_of(server, "host"),
            }));
        }
    }
    let count = rows.len();
    Json(json!({"rows": rows, "rowCount": count, "total": count, "current": 1}))
}

pub fn auth_server_add(app: &App, body: Option<&Value>) -> Json<Value> {
    let map = body.and_then(|value| value.get("server")).and_then(Value::as_object);
    let name = json_text(map.and_then(|item| item.get("name")));
    let kind = json_text(map.and_then(|item| item.get("type")));
    let host = json_text(map.and_then(|item| item.get("host")));
    let secret = json_text(map.and_then(|item| item.get("secret")));
    let timeout = json_text(map.and_then(|item| item.get("radius_timeout")));
    let mut validations = Map::new();
    if name.is_empty() {
        validations.insert("server.name".into(), json!("A server name must be provided."));
    } else if !server_name_ok(&name) {
        validations.insert("server.name".into(), json!("Invalid server name given."));
    }
    if !matches!(kind.as_str(), "ldap" | "ldap-totp" | "radius" | "local") {
        validations.insert("server.type".into(), json!("Choose an authentication server type."));
    }
    if matches!(kind.as_str(), "ldap" | "ldap-totp" | "radius") && !host_ok(&host) {
        validations.insert("server.host".into(), json!("The host name contains invalid characters."));
    }
    if kind == "radius" && secret.is_empty() {
        validations.insert("server.secret".into(), json!("A shared secret must be provided."));
    }
    if !timeout.is_empty() && !positive_int(&timeout) {
        validations.insert(
            "server.radius_timeout".into(),
            json!("RADIUS Timeout value must be numeric and positive."),
        );
    }
    if !validations.is_empty() {
        return Json(json!({"result": "failed", "validations": validations}));
    }
    let _guard = app.inner.gate.lock().expect("lock");
    let mut document = match load_config(app) {
        Ok(document) => document,
        Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
    };
    if auth_names(&document).iter().any(|existing| existing == &name) {
        return Json(json!({
            "result": "failed",
            "validations": {"server.name": "An authentication server with the same name already exists."}
        }));
    }
    if kind != "local" {
        let server = document.root.child_mut("system").append_element("authserver");
        server.append_element("name").set_text(&name);
        server.append_element("type").set_text(&kind);
        server.append_element("host").set_text(&host);
        if !secret.is_empty() {
            server.append_element("radius_secret").set_text(&secret);
        }
        let refid = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos().to_string())
            .unwrap_or_else(|_| "0".into());
        server.append_element("refid").set_text(&refid);
    }
    super::finish_write(app, &document, json!({"result": "saved"}))
}

pub fn auth_server_del(app: &App, name: &str) -> Json<Value> {
    let _guard = app.inner.gate.lock().expect("lock");
    let mut document = match load_config(app) {
        Ok(document) => document,
        Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
    };
    let before = auth_names(&document).len();
    if document.root.child("system").is_some() {
        document.root.child_mut("system").retain_elements(|element| {
            element.name != "authserver" || text_of(element, "name") != name
        });
    }
    if auth_names(&document).len() == before {
        return Json(json!({"result": "failed", "errorMessage": "not found"}));
    }
    super::finish_write(app, &document, json!({"result": "deleted"}))
}

pub fn auth_server_test(app: &App, body: Option<&Value>) -> Json<Value> {
    let Json(checked) = auth_server_add_probe(body);
    if checked.get("result").and_then(Value::as_str) == Some("failed") {
        return Json(checked);
    }
    let _ = app;
    Json(fixture_file("auth-test").unwrap_or_else(|| json!({"result": "failed"})))
}

pub fn backup_providers() -> Json<Value> {
    Json(json!({
        "items": {
            "this": {"description": "This Firewall"}
        }
    }))
}

pub fn backup_list(app: &App, host: &str) -> Json<Value> {
    if host != "this" {
        return Json(json!({"items": []}));
    }
    let mut items = Vec::new();
    let dir = backup_dir(app);
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !backup_name_ok(&name) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(entry.path()) else {
                continue;
            };
            let Ok(document) = Document::parse(&text) else {
                continue;
            };
            let Some(revision) = document.root.child("revision") else {
                continue;
            };
            let size = entry.metadata().map(|meta| meta.len()).unwrap_or(0);
            items.push(json!({
                "time": text_of(revision, "time"),
                "description": text_of(revision, "description"),
                "username": text_of(revision, "username"),
                "filesize": size,
                "id": name,
            }));
        }
    }
    items.sort_by(|left, right| {
        json_text(right.get("time")).cmp(&json_text(left.get("time")))
    });
    Json(json!({"items": items}))
}

pub fn backup_download(app: &App, host: &str, backup: &str) -> Json<Value> {
    if host != "this" || !backup_name_ok(backup) {
        return Json(json!({"status": "failed"}));
    }
    let path = backup_dir(app).join(backup);
    match std::fs::read_to_string(&path) {
        Ok(content) => Json(json!({"status": "ok", "filename": backup, "content": content})),
        Err(_) => Json(json!({"status": "failed"})),
    }
}

pub fn backup_delete(app: &App, backup: &str) -> Json<Value> {
    let Some(path) = backup_file(app, backup) else {
        return Json(json!({"status": "not_found"}));
    };
    match std::fs::remove_file(&path) {
        Ok(()) => Json(json!({"status": "deleted"})),
        Err(_) => Json(json!({"status": "not_found"})),
    }
}

pub fn backup_revert(app: &App, backup: &str) -> Json<Value> {
    let Some(path) = backup_file(app, backup) else {
        return Json(json!({"status": "not_found"}));
    };
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Json(json!({"status": "not_found"}));
    };
    if Document::parse(&text).is_err() {
        return Json(json!({"status": "failed"}));
    }
    if std::fs::write(&app.inner.config_path, text).is_err() {
        return Json(json!({"status": "failed"}));
    }
    Json(json!({"status": "reverted"}))
}

pub fn firmware_options(app: &App) -> Json<Value> {
    super::container_get(app, &FIRMWARE_SPEC)
}

pub async fn firmware_set(app: &App, body: Option<&Value>) -> Json<Value> {
    let mut owned = body.cloned().unwrap_or_else(|| json!({}));
    if let Some(map) = owned.get_mut("firmware").and_then(Value::as_object_mut) {
        let mirror = json_text(map.get("mirror"));
        if mirror.contains(['|', '"', '\'']) {
            return Json(json!({
                "result": "failed",
                "validations": {"firmware.mirror": "The mirror URL contains invalid or unencoded characters."}
            }));
        }
        map.shift_remove("plugins");
    }
    let Json(saved) = container_set(app, &FIRMWARE_SPEC, Some(&owned)).await;
    if saved.get("result").and_then(Value::as_str) != Some("saved") {
        return Json(saved);
    }
    let rendered = {
        let _guard = app.inner.gate.lock().expect("lock");
        let document = match load_config(app) {
            Ok(document) => document,
            Err(message) => return Json(json!({"result": "saved", "status": "failed", "status_msg": message})),
        };
        let mirror = document
            .root
            .child("system")
            .and_then(|system| system.child("firmware"))
            .and_then(|firmware| firmware.child("mirror"))
            .map(|node| node.text())
            .unwrap_or_default();
        format!("# firmware reload\nmirror {mirror}\n")
    };
    if let Err(message) = write_render(app, "firmware-reload.txt", &rendered) {
        return Json(json!({"result": "saved", "status": "failed", "status_msg": message}));
    }
    let mut replies = Vec::new();
    for event in ["firmware flush", "firmware reload"] {
        match configd::run(&app.inner.configd_socket, event).await {
            Ok(body) => replies.push(json!({"event": event, "reply": body})),
            Err(message) => {
                return Json(json!({"result": "saved", "status": "failed", "status_msg": message, "event": event}))
            }
        }
    }
    Json(json!({"result": "saved", "status": "ok", "event": "firmware reload", "replies": replies}))
}

pub async fn firmware_upgrade(app: &App) -> Json<Value> {
    for event in ["firmware flush", "firmware upgrade"] {
        if let Err(message) = configd::run(&app.inner.configd_socket, event).await {
            return Json(json!({"status": "failure", "status_msg": message, "event": event}));
        }
    }
    Json(json!({"status": "ok", "event": "firmware upgrade"}))
}

fn auth_server_add_probe(body: Option<&Value>) -> Json<Value> {
    let map = body.and_then(|value| value.get("server")).and_then(Value::as_object);
    let name = json_text(map.and_then(|item| item.get("name")));
    let kind = json_text(map.and_then(|item| item.get("type")));
    let host = json_text(map.and_then(|item| item.get("host")));
    if name.is_empty() || !server_name_ok(&name) || !matches!(kind.as_str(), "ldap" | "ldap-totp" | "radius" | "local") {
        return Json(json!({"result": "failed", "validations": {"server.name": "Invalid server name given."}}));
    }
    if matches!(kind.as_str(), "ldap" | "ldap-totp" | "radius") && !host_ok(&host) {
        return Json(json!({"result": "failed", "validations": {"server.host": "The host name contains invalid characters."}}));
    }
    Json(json!({"result": "ok"}))
}

fn user_elements(document: &Document) -> Vec<&opn_model::Element> {
    let Some(system) = document.root.child("system") else {
        return Vec::new();
    };
    let mut users = Vec::new();
    for user in system.children_named("user") {
        if user.child("name").is_some() {
            users.push(user);
        }
        for inner in user.children_named("user") {
            if inner.child("name").is_some() {
                users.push(inner);
            }
        }
    }
    users
}

fn user_named<'a>(document: &'a Document, username: &str) -> Option<&'a opn_model::Element> {
    user_elements(document).into_iter().find(|user| text_of(user, "name") == username)
}

fn user_apikeys(document: &Document, username: &str) -> String {
    user_named(document, username)
        .and_then(|user| user.child("apikeys"))
        .map(|node| node.text())
        .unwrap_or_default()
}

fn set_user_apikeys(document: &mut Document, username: &str, value: &str) -> bool {
    if document
        .root
        .child_mut("system")
        .child_where_mut("user", |user| text_of(user, "name") == username)
        .is_some()
    {
        let user = document
            .root
            .child_mut("system")
            .child_where_mut("user", |user| text_of(user, "name") == username)
            .expect("user");
        write_apikeys(user, value);
        return true;
    }
    let Some(user) = document
        .root
        .child_mut("system")
        .child_mut("user")
        .child_where_mut("user", |user| text_of(user, "name") == username)
    else {
        return false;
    };
    write_apikeys(user, value);
    true
}

fn write_apikeys(user: &mut opn_model::Element, value: &str) {
    if value.is_empty() {
        user.retain_elements(|element| element.name != "apikeys");
    } else {
        user.child_mut("apikeys").set_text(value);
    }
}

fn auth_names(document: &Document) -> Vec<String> {
    document
        .root
        .child("system")
        .map(|system| {
            system
                .children_named("authserver")
                .map(|server| text_of(server, "name"))
                .filter(|name| !name.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

fn text_of(element: &opn_model::Element, name: &str) -> String {
    element.child(name).map(|node| node.text()).unwrap_or_default()
}

fn server_name_ok(value: &str) -> bool {
    !value.is_empty()
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '+' | '-' | '.' | ' '))
}

fn host_ok(value: &str) -> bool {
    domain_ok(value) || ip_ok(value)
}

fn positive_int(value: &str) -> bool {
    !value.is_empty()
        && !(value.len() > 1 && value.starts_with('0'))
        && value.bytes().all(|byte| byte.is_ascii_digit())
        && value.parse::<u64>().ok().is_some_and(|number| number > 0)
}

fn backup_dir(app: &App) -> PathBuf {
    app.inner
        .config_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("backup")
}

fn backup_name_ok(name: &str) -> bool {
    name.starts_with("config-")
        && name.ends_with(".xml")
        && !name.contains('/')
        && !name.contains("..")
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

fn backup_file(app: &App, name: &str) -> Option<PathBuf> {
    if !backup_name_ok(name) {
        return None;
    }
    let path = backup_dir(app).join(name);
    path.is_file().then_some(path)
}

fn random_token() -> Option<String> {
    let mut bytes = [0u8; 60];
    let mut file = std::fs::File::open("/dev/urandom").ok()?;
    use std::io::Read;
    file.read_exact(&mut bytes).ok()?;
    Some(b64_url(&bytes))
}

fn b64_url(bytes: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    let mut index = 0;
    while index + 3 <= bytes.len() {
        let number = ((bytes[index] as u32) << 16) | ((bytes[index + 1] as u32) << 8) | bytes[index + 2] as u32;
        out.push(TABLE[((number >> 18) & 63) as usize] as char);
        out.push(TABLE[((number >> 12) & 63) as usize] as char);
        out.push(TABLE[((number >> 6) & 63) as usize] as char);
        out.push(TABLE[(number & 63) as usize] as char);
        index += 3;
    }
    out
}
