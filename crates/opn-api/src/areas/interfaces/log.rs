//! `OPNsense\Diagnostics\Api\LogController::__call` for the one log page in
//! this area, Interfaces: Neighbors: Discovery log
//! (`/api/diagnostics/log/core/hostwatch[/clear|/export]`). `live` (an SSE
//! stream) is not ported.

use axum::http::header;
use axum::response::{IntoResponse, Response};
use serde_json::{json, Value};

use super::super::Request;
use super::php;
use crate::App;

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    if request.module != "diagnostics" || request.controller != "log" || request.arg(0) != Some("hostwatch") {
        return None;
    }
    let module = request.action;
    let scope = request.arg(0).unwrap_or("");
    let action = request.arg(1).unwrap_or("");
    let search = php::param_str(request, "searchPhrase").unwrap_or_default();
    let severities = match php::param(request, "severity") {
        Some(Value::Array(items)) => items.iter().map(php::scalar).collect::<Vec<_>>().join(","),
        Some(other) => php::scalar(&other),
        None => String::new(),
    };
    let valid_from = php::param(request, "validFrom").map(|value| php::scalar(&value)).unwrap_or_else(|| "0".into());
    if !request.is_get {
        if action == "clear" {
            let _ = php::configd_run(app, &php::configdp("system clear log", &[module, scope])).await;
            return Some(php::ok(json!({"status": "ok"})));
        }
        let int = |name: &str, default: i64| php::param(request, name).and_then(|value| php::scalar(&value).parse::<i64>().ok()).unwrap_or(default);
        let per_page = int("rowCount", -1);
        let per_page = (if per_page == -1 { 5000 } else { per_page }).min(9999);
        let current = int("current", 1);
        let event = php::configdp(
            "system diag log",
            &[&per_page.to_string(), &((current - 1) * per_page).to_string(), &search, module, scope, &severities, &valid_from],
        );
        let reply = php::configd_run(app, &event).await;
        if let Some(Value::Object(mut result)) = php::decode(&reply) {
            let rows = result.get("rows").and_then(Value::as_array).map(Vec::len).unwrap_or(0);
            result.insert("rowCount".into(), json!(rows));
            result.insert("total".into(), result.get("total_rows").cloned().unwrap_or(Value::Null));
            result.insert("current".into(), json!(current));
            return Some(php::ok(Value::Object(result)));
        }
        return Some(php::ok(json!([])));
    }
    if action == "export" {
        let event = php::configdp("system diag log_stream", &["0", "0", &search, module, scope, &severities, &valid_from]);
        let body = php::configd_run(app, &event).await;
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
    Some(php::ok(json!([])))
}
