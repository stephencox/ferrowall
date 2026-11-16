//! `Diagnostics\Api\LogController`: `/api/diagnostics/log/<module>/<scope>[/<action>]`.
//!
//! POST searches through `system diag log`, POST `.../clear` sends
//! `system clear log`, GET `.../export` returns `system diag log_stream` as
//! text. Only the System area's log files are answered here.

use axum::response::Response;
use serde_json::{json, Value};

use super::{attachment, configd_json, configd_text, configdp, param_int, param_text, php_empty, reply};
use crate::areas::Request;
use crate::App;

/// The core log files under System (Log Files, Firmware, Gateways, Routes).
const SCOPES: &[&str] = &["audit", "configd", "boot", "system", "lighttpd", "pkg", "gateways", "routing"];

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    if request.module != "diagnostics" || request.controller != "log" {
        return None;
    }
    let module = request.action;
    let scope = request.arg(0).unwrap_or("");
    if module != "core" || !SCOPES.contains(&scope) {
        return None;
    }
    let action = request.arg(1).unwrap_or("");
    let search = param_text(request, "searchPhrase").unwrap_or_default();
    let severity = param_text(request, "severity").unwrap_or_default();
    let valid_from = param_text(request, "validFrom").unwrap_or_else(|| "0".into());
    if !request.is_get {
        if action == "clear" {
            configd_text(app, &configdp("system clear log", &[module, scope])).await;
            return Some(reply(json!({"status": "ok"})));
        }
        let per_page = param_int(request, "rowCount", -1);
        let per_page = if per_page == -1 { 5000 } else { per_page }.min(9999);
        let current = param_int(request, "current", 1);
        let offset = (current - 1) * per_page;
        let event = configdp(
            "system diag log",
            &[&per_page.to_string(), &offset.to_string(), &search, module, scope, &severity, &valid_from],
        );
        return Some(reply(match configd_json(app, &event).await {
            Some(Value::Object(mut result)) => {
                let count = result.get("rows").and_then(Value::as_array).map_or(0, Vec::len);
                let total = result.get("total_rows").cloned().unwrap_or(Value::Null);
                result.insert("rowCount".into(), json!(count));
                result.insert("total".into(), total);
                result.insert("current".into(), json!(current));
                Value::Object(result)
            }
            _ => php_empty(),
        }));
    }
    if action == "export" {
        let event = configdp("system diag log_stream", &["0", "0", &search, module, scope, &severity, &valid_from]);
        let body = configd_text(app, &event).await;
        return Some(attachment("text/csv", Some(&format!("{scope}.log")), body));
    }
    Some(reply(php_empty()))
}

#[cfg(test)]
mod tests {
    use crate::areas::system::testing::app_with;
    use crate::tests::{fake_configd, send};

    fn audit_reply(event: &str) -> &'static str {
        if event.starts_with("system diag log ") {
            include_str!("../../../testdata/system/system_diag_log_audit.txt")
        } else {
            "OK"
        }
    }

    #[tokio::test]
    async fn search_passes_paging_and_filters_like_php() {
        let (socket, seen, thread) = fake_configd(audit_reply, 2);
        let (app, dir) = app_with("<opnsense><system><hostname>fw</hostname></system></opnsense>", socket);
        let body = r#"{"current":2,"rowCount":50,"searchPhrase":"user","severity":["Emergency","Alert","Critical","Error","Warning"],"validFrom":1794700000.5}"#;
        let found = send(&app, "POST", "/api/diagnostics/log/core/audit", body).await;
        assert_eq!(found["origin"], "audit");
        assert_eq!(found["current"], 2);
        assert_eq!(found["rowCount"], found["rows"].as_array().unwrap().len());
        assert_eq!(found["total"], found["total_rows"]);
        assert_eq!(found["rows"][0]["process_name"], "audit");
        let cleared = send(&app, "POST", "/api/diagnostics/log/core/audit/clear", "{}").await;
        assert_eq!(cleared, serde_json::json!({"status": "ok"}));
        thread.join().unwrap();
        let events = seen.lock().unwrap().clone();
        assert_eq!(events[0], "system diag log '50' '50' 'user' 'core' 'audit' 'Emergency,Alert,Critical,Error,Warning' '1794700000.5'");
        assert_eq!(events[1], "system clear log 'core' 'audit'");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn other_areas_logs_are_not_answered_and_get_is_empty() {
        let (socket, _seen, thread) = fake_configd(audit_reply, 0);
        let (app, dir) = app_with("<opnsense><system><hostname>fw</hostname></system></opnsense>", socket);
        let empty = send(&app, "GET", "/api/diagnostics/log/core/system", "").await;
        assert_eq!(empty, serde_json::json!([]));
        let request = crate::areas::Request {
            is_get: false,
            module: "diagnostics",
            controller: "log",
            action: "core",
            args: &["firewall"],
            uri: &"/api/diagnostics/log/core/firewall".parse().unwrap(),
            body: None,
        };
        assert!(super::answer(&app, &request).await.is_none());
        thread.join().unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }
}
