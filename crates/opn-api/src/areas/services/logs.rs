//! `OPNsense\Diagnostics\Api\LogController` for the Services log pages:
//! `POST /api/diagnostics/log/core/<scope>` (search), `.../<scope>/clear`, and
//! `GET .../<scope>/export`. Only the scopes of this menu section are answered.

use axum::http::header;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

use super::configdp;
use super::service::run;
use crate::areas::Request;
use crate::App;

/// Log scopes on the Services menu.
pub const SCOPES: &[&str] = &["portalauth", "dhcrelay", "dnsmasq", "suricata", "kea", "monit", "ntpd", "resolver"];

fn text(params: &Value, key: &str) -> String {
    match params.get(key) {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(list)) => list.iter().map(|item| item.as_str().map(String::from).unwrap_or_else(|| item.to_string())).collect::<Vec<_>>().join(","),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

fn int(params: &Value, key: &str, default: i64) -> i64 {
    match params.get(key) {
        Some(Value::Number(number)) => number.as_i64().unwrap_or(default),
        Some(Value::String(text)) => text.trim().parse().unwrap_or(default),
        _ => default,
    }
}

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    let module = request.action;
    let scope = request.arg(0)?;
    if module != "core" || !SCOPES.contains(&scope) {
        return None;
    }
    let action = request.arg(1).unwrap_or("");
    let params = super::ctl::params(request);
    let search = text(&params, "searchPhrase");
    let severities = text(&params, "severity");
    let valid_from = match params.get("validFrom") {
        None | Some(Value::Null) => "0".to_string(),
        Some(_) => text(&params, "validFrom"),
    };
    if !request.is_get {
        if action == "clear" {
            run(app, &configdp("system clear log", &[module, scope])).await;
            return Some(Json(json!({"status": "ok"})).into_response());
        }
        let per_page = int(&params, "rowCount", -1);
        let per_page = (if per_page == -1 { 5000 } else { per_page }).min(9999);
        let current = int(&params, "current", 1);
        let limit = per_page.to_string();
        let offset = ((current - 1) * per_page).to_string();
        let event = configdp("system diag log", &[&limit, &offset, &search, module, scope, &severities, &valid_from]);
        let reply = run(app, &event).await;
        let value = match serde_json::from_str::<Value>(reply.trim()) {
            Ok(Value::Object(mut map)) => {
                let count = map.get("rows").and_then(Value::as_array).map(Vec::len).unwrap_or(0);
                let total = map.get("total_rows").cloned().unwrap_or(Value::Null);
                map.insert("rowCount".into(), json!(count));
                map.insert("total".into(), total);
                map.insert("current".into(), json!(current));
                Value::Object(map)
            }
            _ => json!([]),
        };
        return Some(Json(value).into_response());
    }
    if action == "export" {
        let event = configdp("system diag log_stream", &["0", "0", &search, module, scope, &severities, &valid_from]);
        let body = run(app, &event).await;
        return Some(
            (
                [
                    (header::CONTENT_TYPE, "text/csv".to_string()),
                    (header::CONTENT_DISPOSITION, format!("attachment; filename={scope}.log")),
                    (header::PRAGMA, "no-cache".to_string()),
                    (header::EXPIRES, "0".to_string()),
                ],
                body,
            )
                .into_response(),
        );
    }
    Some(Json(json!([])).into_response())
}
