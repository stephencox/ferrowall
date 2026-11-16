//! System: Diagnostics. `Core\Api\ServiceController` (Services) and
//! `Diagnostics\Api\ActivityController` (Activity). Statistics (memory) is
//! answered by `diag_live` already.

use axum::response::Response;
use serde_json::{json, Value};

use super::{configd_json, configd_text, configdp, php_empty, reply, search_recordset};
use crate::areas::Request;
use crate::App;

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    match (request.module, request.controller, request.action) {
        ("core", "service", "search") => Some(reply(service_search(app, request).await)),
        ("core", "service", action @ ("start" | "stop" | "restart")) => {
            if request.is_get {
                return Some(reply(json!({"result": "failed"})));
            }
            let name = request.arg(0).unwrap_or("");
            let id = request.arg(1).unwrap_or("");
            configd_text(app, &configdp(&format!("service {action}"), &[name, id])).await;
            Some(reply(json!({"result": "ok"})))
        }
        ("diagnostics", "activity", "get_activity") => {
            Some(reply(configd_json(app, "system diag activity json").await.unwrap_or_else(php_empty)))
        }
        _ => None,
    }
}

/// `ServiceController::searchAction`: `service list` rows reduced to
/// id/locked/running/description/name, then `searchRecordsetBase`.
async fn service_search(app: &App, request: &Request<'_>) -> Value {
    let data = configd_json(app, "service list").await;
    let records = service_records(data.as_ref());
    search_recordset(request, records, None, None)
}

pub(super) fn service_records(data: Option<&Value>) -> Vec<Value> {
    let Some(list) = data.and_then(Value::as_array) else {
        return Vec::new();
    };
    list.iter()
        .map(|service| {
            let text = |key: &str| service.get(key).map(super::value_text).unwrap_or_default();
            let truthy = |key: &str| service.get(key).is_some_and(|value| !matches!(value, Value::Null | Value::Bool(false)) && !super::value_text(value).is_empty() && super::value_text(value) != "0");
            let id = match service.get("id") {
                Some(id) => format!("{}/{}", text("name"), super::value_text(id)),
                None => text("name"),
            };
            json!({
                "id": id,
                "locked": if truthy("locked") || truthy("nocheck") { 1 } else { 0 },
                "running": if text("status").contains("is running") { 1 } else { 0 },
                "description": text("description"),
                "name": text("name"),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use crate::areas::system::testing::app_with;
    use crate::tests::{fake_configd, send};

    fn reply(event: &str) -> &'static str {
        if event == "service list" {
            include_str!("../../../testdata/system/service_list.txt")
        } else if event == "system diag activity json" {
            include_str!("../../../testdata/system/system_diag_activity_json.txt")
        } else {
            "OK"
        }
    }

    #[tokio::test]
    async fn services_are_listed_searched_and_controlled() {
        let (socket, seen, thread) = fake_configd(reply, 4);
        let (app, dir) = app_with("<opnsense/>", socket);
        let all = send(&app, "POST", "/api/core/service/search", r#"{"current":1,"rowCount":-1,"sort":{"name":"asc"},"searchPhrase":""}"#).await;
        let rows = all["rows"].as_array().unwrap();
        assert!(rows.len() > 3, "{all}");
        assert_eq!(all["total"], rows.len());
        let names: Vec<&str> = rows.iter().map(|row| row["name"].as_str().unwrap()).collect();
        let mut sorted = names.clone();
        sorted.sort_by_key(|name| name.to_lowercase());
        assert_eq!(names, sorted);
        let configd = rows.iter().find(|row| row["name"] == "configd").unwrap();
        assert_eq!(configd["running"], 1);
        assert_eq!(configd["locked"], 1);
        let found = send(&app, "POST", "/api/core/service/search", r#"{"searchPhrase":"unbound"}"#).await;
        assert!(found["rows"].as_array().unwrap().iter().all(|row| row.to_string().to_lowercase().contains("unbound")));
        let restarted = send(&app, "POST", "/api/core/service/restart/openvpn/server1", "{}").await;
        assert_eq!(restarted, serde_json::json!({"result": "ok"}));
        let refused = send(&app, "GET", "/api/core/service/stop/cron", "").await;
        assert_eq!(refused, serde_json::json!({"result": "failed"}));
        let activity = send(&app, "GET", "/api/diagnostics/activity/get_activity", "").await;
        assert!(activity["headers"].is_array() && activity["details"].is_array(), "{activity}");
        thread.join().unwrap();
        let events = seen.lock().unwrap().clone();
        assert!(events.contains(&"service restart 'openvpn' 'server1'".to_string()), "{events:?}");
        assert!(!events.iter().any(|event| event.starts_with("service stop")));
        let _ = std::fs::remove_dir_all(dir);
    }
}
