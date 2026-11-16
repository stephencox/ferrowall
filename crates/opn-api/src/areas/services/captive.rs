//! `OPNsense\CaptivePortal\Api`: Settings (zones), Template, Session,
//! Voucher, and the service controller.
//!
//! Vouchers live in the SQLite database the `OPNsense\Auth\Voucher`
//! connector keeps; this API has no SQLite driver, so the voucher actions run
//! that same connector class through the guest's `php` CLI (as password
//! hashing does in `password.rs`).

use std::io::Write;

use axum::http::header;
use axum::response::{IntoResponse, Response};
use serde_json::{json, Value};

use super::ctl::{self, sorted, GridDef};
use super::mvc::{item_leaf, set_item_leaf, Session};
use super::service::{self, run};
use super::{configdp, service_action};
use crate::areas::Request;
use crate::App;

pub const MODEL: &str = "OPNsense/CaptivePortal/CaptivePortal.xml";

const ZONES: &[GridDef] = &[sorted("zone", "zone", "zones.zone", "description")];

pub async fn answer(app: &App, request: &Request<'_>, action: &str) -> Option<Value> {
    match request.controller {
        "settings" => match action {
            "search_zones" => Some(ctl::search_sorted(app, MODEL, "zones.zone", None, Some("description"), None, request).await),
            _ => ctl::standard(app, request, action, MODEL, None, ZONES).await,
        },
        "template" => template(app, request, action).await,
        "session" => session(app, request, action).await,
        "voucher" => voucher(app, request, action),
        "service" => match action {
            "reconfigure" => Some(reconfigure(app, request).await),
            _ => service_action(app, request, action).await,
        },
        _ => None,
    }
}

/// `TemplateController::getTemplateAction`: the zip, or "" when configd has none.
pub async fn template_download(app: &App, fileid: Option<&str>) -> Response {
    let id: String = fileid.map(|id| id.chars().filter(char::is_ascii_alphanumeric).collect()).unwrap_or_else(|| "default".into());
    let reply = run(app, &configdp("captiveportal fetch_template", &[&id])).await;
    let payload = serde_json::from_str::<Value>(reply.trim()).ok().and_then(|value| value.get("payload").and_then(Value::as_str).map(String::from));
    match payload.and_then(|text| base64_decode(&text)) {
        Some(bytes) => (
            [(header::CONTENT_TYPE, "application/octet-stream".to_string()), (header::CONTENT_DISPOSITION, format!("attachment; filename=template_{id}.zip"))],
            bytes,
        )
            .into_response(),
        None => axum::Json(json!("")).into_response(),
    }
}

fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut buffer = 0u32;
    let mut bits = 0;
    for byte in text.bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' | b'\n' | b'\r' => continue,
            _ => return None,
        };
        buffer = (buffer << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    Some(out)
}

async fn template(app: &App, request: &Request<'_>, action: &str) -> Option<Value> {
    Some(match action {
        "search_templates" => ctl::search_sorted(app, MODEL, "templates.template", Some(&["name", "fileid"]), Some("name"), None, request).await,
        "del_template" => ctl::del(app, MODEL, "templates.template", request),
        "save_template" => save_template(app, request).await,
        _ => return None,
    })
}

async fn save_template(app: &App, request: &Request<'_>) -> Value {
    let Some(body) = request.body.and_then(Value::as_object).filter(|body| !request.is_get && body.contains_key("name")) else {
        return Value::Null;
    };
    let strip = |text: String| -> String {
        let mut out = String::new();
        let mut inside = false;
        for ch in text.chars() {
            match ch {
                '<' => inside = true,
                '>' if inside => inside = false,
                ch if !inside => out.push(ch),
                _ => {}
            }
        }
        out
    };
    let content = strip(ctl::text(body, "content"));
    let name = strip(ctl::text(body, "name"));
    let uuid = body.get("uuid").map(|_| strip(ctl::text(body, "uuid")));
    let Ok(mut session) = Session::open(app, MODEL) else { return json!({"name": name, "error": "config"}) };
    let mut items = session.items("templates.template");
    let index = match &uuid {
        Some(uuid) => match items.iter().position(|item| &item.uuid == uuid) {
            Some(index) => index,
            None => return json!({"error": "node not found"}),
        },
        None => match items.iter().position(|item| item_leaf(item, "name") == name) {
            Some(index) => index,
            None => {
                let Some(mut item) = session.new_item("templates.template") else { return json!({"name": name, "error": "model"}) };
                set_item_leaf(&mut item, "name", &name);
                let unique = format!("{:x}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|time| time.as_micros()).unwrap_or(0));
                set_item_leaf(&mut item, "fileid", &unique);
                items.push(item);
                items.len() - 1
            }
        },
    };
    if content.len() > 20 || item_leaf(&items[index], "content").is_empty() {
        let temp = std::env::temp_dir().join(format!("cp_{}.tmp", items[index].uuid));
        if std::fs::write(&temp, &content).is_err() {
            return json!({"name": name, "error": "unable to write template"});
        }
        let reply = run(app, &configdp("captiveportal strip_template", &[&temp.to_string_lossy()])).await;
        let _ = std::fs::remove_file(&temp);
        let result: Value = serde_json::from_str(reply.trim()).unwrap_or(Value::Null);
        match result.get("payload").and_then(Value::as_str) {
            Some(payload) if result.get("error").is_none() => set_item_leaf(&mut items[index], "content", payload),
            _ => return json!({"name": name, "error": result.get("error").cloned().unwrap_or(Value::Null)}),
        }
    }
    set_item_leaf(&mut items[index], "name", &name);
    let _guard = app.inner.gate.lock().expect("lock");
    if session.replace("templates.template", items).is_err() {
        return json!({"name": name, "error": "model"});
    }
    let errors: Vec<String> = session.all_validations().values().map(|value| value.as_str().map(String::from).unwrap_or_else(|| value.to_string())).collect();
    if !errors.is_empty() {
        return json!({"name": name, "error": errors.join("\n")});
    }
    match session.save(app) {
        Ok(()) => json!({"name": name}),
        Err(message) => json!({"name": name, "error": message}),
    }
}

fn zone_exists(app: &App, zoneid: &str) -> bool {
    Session::open(app, MODEL).is_ok_and(|session| session.items("zones.zone").iter().any(|zone| item_leaf(zone, "zoneid") == zoneid))
}

async fn session(app: &App, request: &Request<'_>, action: &str) -> Option<Value> {
    Some(match action {
        "list" => {
            let zoneid = request.arg(0).unwrap_or("0");
            if zone_exists(app, zoneid) {
                serde_json::from_str(run(app, &configdp("captiveportal list_clients", &[zoneid])).await.trim()).unwrap_or(Value::Null)
            } else {
                json!([])
            }
        }
        "search" => {
            let params = ctl::params(request);
            let zones: Vec<String> = match params.get("selected_zones") {
                Some(Value::Array(list)) => list.iter().map(|item| item.as_str().map(String::from).unwrap_or_else(|| item.to_string())).collect(),
                Some(Value::String(text)) if !text.is_empty() => vec![text.clone()],
                _ => Vec::new(),
            };
            let records: Value = serde_json::from_str(run(app, "captiveportal list_clients").await.trim()).unwrap_or(Value::Null);
            let records: Vec<Value> = records
                .as_array()
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .filter(|record| {
                    let zone = match &record["zoneid"] {
                        Value::String(text) => text.clone(),
                        other => other.to_string(),
                    };
                    zones.is_empty() || zones.contains(&zone)
                })
                .collect();
            super::mvc::search_recordset(records, &params, Some("userName"))
        }
        "zones" => {
            let mut zones: Vec<(String, String)> = Session::open(app, MODEL)
                .map(|session| session.items("zones.zone").iter().map(|zone| (item_leaf(zone, "zoneid"), item_leaf(zone, "description"))).collect())
                .unwrap_or_default();
            zones.sort_by(|left, right| left.1.cmp(&right.1));
            Value::Object(zones.into_iter().map(|(key, value)| (key, json!(value))).collect())
        }
        "disconnect" => {
            let Some(id) = request.body.and_then(|body| body.get("sessionId")).filter(|_| !request.is_get) else { return Some(json!([])) };
            let id = match id {
                Value::String(text) => text.clone(),
                other => other.to_string(),
            };
            let reply = run(app, &configdp("captiveportal disconnect", &[&id, "Admin-Reset"])).await;
            serde_json::from_str::<Value>(reply.trim()).ok().filter(|value| !value.is_null()).unwrap_or(json!({"status": "Illegal response"}))
        }
        "connect" => {
            if request.is_get {
                return Some(json!([]));
            }
            let zoneid = request.arg(0).unwrap_or("0");
            let body = request.body.and_then(Value::as_object).cloned().unwrap_or_default();
            let (user, ip) = (ctl::text(&body, "user"), ctl::text(&body, "ip"));
            if !zone_exists(app, zoneid) {
                return Some(json!([]));
            }
            let clients: Value = serde_json::from_str(run(app, &configdp("captiveportal list_clients", &[zoneid])).await.trim()).unwrap_or(Value::Null);
            if let Some(found) = clients.as_array().and_then(|list| list.iter().find(|client| client["ipAddress"] == ip.as_str())) {
                return Some(found.clone());
            }
            let reply = run(app, &configdp("captiveportal allow", &[zoneid, &user, &ip, "API"])).await;
            serde_json::from_str::<Value>(reply.trim()).unwrap_or(json!(reply))
        }
        _ => return None,
    })
}

const VOUCHER_PHP: &str = r#"<?php
set_include_path('/usr/local/opnsense/mvc' . PATH_SEPARATOR . get_include_path());
require_once('script/load_phalcon.php');
$in = json_decode(stream_get_contents(STDIN), true);
$factory = new OPNsense\Auth\AuthenticationFactory();
if ($in['op'] === 'providers') {
    $result = [];
    foreach ($factory->listServers() as $name => $props) {
        if ($props['type'] == 'voucher') {
            $result[] = $name;
        }
    }
    echo json_encode($result);
    exit;
}
$auth = $factory->get($in['provider']);
$op = $in['op'];
$methods = ['groups' => 'listVoucherGroups', 'list' => 'listVouchers', 'drop' => 'dropVoucherGroup',
    'expired' => 'dropExpired', 'generate' => 'generateVouchers', 'expire' => 'expireVoucher'];
if ($auth == null || !method_exists($auth, $methods[$op] ?? '')) {
    echo json_encode(null);
    exit;
}
switch ($op) {
    case 'groups': $result = $auth->listVoucherGroups(); break;
    case 'list': $result = $auth->listVouchers($in['group']); break;
    case 'drop': $auth->dropVoucherGroup($in['group']); $result = ['status' => 'drop']; break;
    case 'expired': $result = ['status' => 'drop', 'count' => $auth->dropExpired($in['group'])]; break;
    case 'generate': $result = $auth->generateVouchers($in['group'], $in['count'], $in['validity'], $in['expirytime']); break;
    case 'expire': $auth->expireVoucher($in['username']); $result = ['status' => 'ok']; break;
}
echo json_encode($result);
"#;

fn voucher_php(input: Value) -> Value {
    let run = || -> Option<Value> {
        let mut child = std::process::Command::new("php")
            .arg("--")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .ok()?;
        let mut stdin = child.stdin.take()?;
        let script = VOUCHER_PHP.replace("stream_get_contents(STDIN)", &format!("base64_decode('{}')", encode(&input.to_string())));
        stdin.write_all(script.as_bytes()).ok()?;
        drop(stdin);
        let output = child.wait_with_output().ok()?;
        serde_json::from_slice(&output.stdout).ok()
    };
    run().unwrap_or(Value::Null)
}

fn encode(text: &str) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in text.as_bytes().chunks(3) {
        let n = (u32::from(chunk[0]) << 16) | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8) | u32::from(*chunk.get(2).unwrap_or(&0));
        for index in 0..4 {
            out.push(if index <= chunk.len() { TABLE[((n >> (18 - 6 * index)) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

fn int(body: &serde_json::Map<String, Value>, key: &str) -> i64 {
    match body.get(key) {
        Some(Value::Number(number)) => number.as_i64().unwrap_or(0),
        Some(Value::String(text)) => text.trim().parse().unwrap_or(0),
        _ => 0,
    }
}

fn voucher(_app: &App, request: &Request<'_>, action: &str) -> Option<Value> {
    let provider = ctl::decode(request.arg(0).unwrap_or(""));
    let group = ctl::decode(request.arg(1).unwrap_or(""));
    let error = json!({"status": "error"});
    Some(match action {
        "list_providers" => {
            let value = voucher_php(json!({"op": "providers"}));
            if value.is_array() { value } else { json!([]) }
        }
        "list_voucher_groups" => {
            let value = voucher_php(json!({"op": "groups", "provider": provider}));
            if value.is_array() { value } else { json!([]) }
        }
        "list_vouchers" => {
            let value = voucher_php(json!({"op": "list", "provider": provider, "group": group}));
            if value.is_array() { value } else { json!([]) }
        }
        "drop_voucher_group" | "drop_expired_vouchers" => {
            if request.is_get {
                return Some(error);
            }
            let op = if action == "drop_voucher_group" { "drop" } else { "expired" };
            let value = voucher_php(json!({"op": op, "provider": provider, "group": group}));
            if value.is_object() { value } else { error }
        }
        "generate_vouchers" => {
            let Some(body) = request.body.and_then(Value::as_object).filter(|_| !request.is_get) else { return Some(error) };
            let (count, validity, expiry) = (int(body, "count"), int(body, "validity"), int(body, "expirytime"));
            let group: String = body.get("vouchergroup").map(|_| ctl::text(body, "vouchergroup")).unwrap_or_else(|| "---".into()).replace(['&', '#'], "");
            if !(count > 0 && count <= 10000 && validity > 0) {
                return Some(error);
            }
            let value = voucher_php(json!({"op": "generate", "provider": provider, "group": group, "count": count, "validity": validity, "expirytime": expiry}));
            if value.is_array() { value } else { error }
        }
        "expire_voucher" => {
            let username = request.body.and_then(|body| body.get("username")).and_then(Value::as_str).map(String::from);
            let Some(username) = username.filter(|_| !request.is_get) else { return Some(error) };
            let value = voucher_php(json!({"op": "expire", "provider": provider, "username": username}));
            if value.is_object() { value } else { error }
        }
        _ => return None,
    })
}

async fn reconfigure(app: &App, request: &Request<'_>) -> Value {
    if request.is_get {
        return json!({"status": "failed"});
    }
    run(app, "template reload OPNsense/IPFW").await;
    let result = run(app, "ipfw reload").await.trim().to_string();
    if result != "OK" {
        return json!({"status": format!("error reloading ipfw ({result})")});
    }
    match service::service("captiveportal") {
        Some(portal) => portal.reconfigure(app, false).await,
        None => json!({"status": "failed"}),
    }
}
