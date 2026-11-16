//! `Diagnostics\Api\LogController` for the VPN log pages
//! (`/api/diagnostics/log/core/{openvpn,ipsec,wireguard}`).

use axum::http::header::{CONTENT_DISPOSITION, CONTENT_TYPE};
use axum::response::{IntoResponse, Response};
use serde_json::{json, Value};

use super::php::{configdp, param, reply, text};
use crate::areas::Request;
use crate::App;

pub const SCOPES: [&str; 3] = ["openvpn", "ipsec", "wireguard"];

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    let module = request.action;
    let scope = request.arg(0)?;
    if module != "core" || !SCOPES.contains(&scope) {
        return None;
    }
    let action = request.arg(1).unwrap_or("");
    let query = request.uri.query();
    let body = request.body;
    let phrase = text(param(body, query, "searchPhrase").as_ref());
    let severities = match param(body, query, "severity") {
        Some(Value::Array(items)) => items.iter().map(|item| text(Some(item))).collect::<Vec<_>>().join(","),
        other => text(other.as_ref()),
    };
    let valid_from = param(body, query, "validFrom").map(|value| text(Some(&value))).unwrap_or_else(|| "0".into());
    let socket = &app.inner.configd_socket;
    if !request.is_get {
        if action == "clear" {
            let _ = crate::configd::run(socket, &configdp("system clear log", &[module, scope])).await;
            return Some(reply(json!({"status": "ok"})));
        }
        let int = |name: &str, default: i64| -> i64 {
            match body.and_then(|body| body.get(name)) {
                Some(Value::Number(number)) => number.as_i64().unwrap_or(default),
                Some(Value::String(value)) => value.trim().parse().unwrap_or(0),
                _ => default,
            }
        };
        let per_page = int("rowCount", -1);
        let per_page = if per_page == -1 { 5000 } else { per_page }.min(9999);
        let current = int("current", 1);
        let limit = per_page.to_string();
        let offset = ((current - 1) * per_page).to_string();
        let event = configdp("system diag log", &[&limit, &offset, &phrase, module, scope, &severities, &valid_from]);
        let result = crate::configd::run(socket, &event).await.ok().and_then(|body| serde_json::from_str::<Value>(body.trim()).ok());
        return Some(reply(match result {
            Some(Value::Object(mut map)) => {
                let rows = map.get("rows").and_then(Value::as_array).map(Vec::len).unwrap_or(0);
                map.insert("rowCount".into(), json!(rows));
                map.insert("total".into(), map.get("total_rows").cloned().unwrap_or(Value::Null));
                map.insert("current".into(), json!(current));
                Value::Object(map)
            }
            _ => json!([]),
        }));
    }
    if action == "export" {
        let event = configdp("system diag log_stream", &["0", "0", &phrase, module, scope, &severities, &valid_from]);
        let content = crate::configd::run(socket, &event).await.unwrap_or_default();
        return Some(
            (
                [(CONTENT_TYPE, "text/csv".to_string()), (CONTENT_DISPOSITION, format!("attachment; filename={scope}.log"))],
                content,
            )
                .into_response(),
        );
    }
    Some(reply(json!([])))
}
