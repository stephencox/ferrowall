//! Firewall log pages (26.7): `Diagnostics\Api\LogController` for the
//! `core/firewall` and `core/filter` scopes (other scopes belong to other
//! areas), `LvtemplateController` (live view filter templates) and
//! `InterfaceController::getInterfaceNamesAction` (the live view's names).

use axum::http::header;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

use super::mvc::{self, ok, reply, Ctl, ONode};
use crate::areas::Request;
use crate::App;

const TEMPLATE: Ctl = Ctl { model: "OPNsense/Diagnostics/Lvtemplate.xml", path: "templates.template", key: "template" };

/// Log scopes this area owns.
const SCOPES: [&str; 2] = ["firewall", "filter"];

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    match (request.module, request.controller) {
        ("diagnostics", "log") if request.action == "core" && request.arg(0).is_some_and(|scope| SCOPES.contains(&scope)) => {
            Some(log(app, request).await)
        }
        ("diagnostics", "lvtemplate") => lvtemplate(app, request).await,
        ("diagnostics", "interface") if request.action == "get_interface_names" => Some(reply(interface_names(app))),
        _ => None,
    }
}

/// `LogController::__call`: POST lists (or clears), GET exports.
async fn log(app: &App, request: &Request<'_>) -> Response {
    let module = request.action;
    let scope = request.arg(0).unwrap_or("");
    let sub = request.arg(1).unwrap_or("");
    let params = mvc::query_and_body(request.uri, request.body);
    let phrase = mvc::request_str(&params, "searchPhrase");
    let severity = mvc::request_str(&params, "severity");
    let valid_from = match params.get("validFrom") {
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::String(s)) => s.clone(),
        _ => "0".to_string(),
    };
    if !request.is_get {
        if sub == "clear" {
            mvc::configdp(app, "system clear log", &[module, scope]).await;
            return Json(json!({"status": "ok"})).into_response();
        }
        let rows = params.get("rowCount").map(|v| match v {
            Value::Number(n) => n.as_i64().unwrap_or(-1),
            Value::String(s) => s.trim().parse().unwrap_or(0),
            _ => -1,
        });
        let per_page = rows.unwrap_or(-1);
        let per_page = (if per_page == -1 { 5000 } else { per_page }).min(9999);
        let current = match params.get("current") {
            Some(Value::Number(n)) => n.as_i64().unwrap_or(1),
            Some(Value::String(s)) => s.trim().parse().unwrap_or(0),
            _ => 1,
        };
        let out = mvc::configdp(
            app,
            "system diag log",
            &[&per_page.to_string(), &((current - 1) * per_page).to_string(), &phrase, module, scope, &severity, &valid_from],
        )
        .await;
        return Json(log_page(&out, current)).into_response();
    }
    if sub == "export" {
        let out = mvc::configdp(app, "system diag log_stream", &["0", "0", &phrase, module, scope, &severity, &valid_from]).await;
        return (
            [
                (header::CONTENT_TYPE, "text/csv".to_string()),
                (header::CONTENT_DISPOSITION, format!("attachment; filename={scope}.log")),
                (header::PRAGMA, "no-cache".to_string()),
                (header::EXPIRES, "0".to_string()),
            ],
            out,
        )
            .into_response();
    }
    Json(json!([])).into_response()
}

/// `system diag log` output plus the bootgrid counters PHP adds.
pub fn log_page(out: &str, current: i64) -> Value {
    match serde_json::from_str::<Value>(out.trim()) {
        Ok(Value::Object(mut map)) => {
            let count = map.get("rows").and_then(Value::as_array).map(Vec::len).unwrap_or(0);
            map.insert("rowCount".into(), json!(count));
            let total = map.get("total_rows").cloned().unwrap_or(Value::Null);
            map.insert("total".into(), total);
            map.insert("current".into(), json!(current));
            Value::Object(map)
        }
        _ => json!([]),
    }
}

async fn lvtemplate(app: &App, request: &Request<'_>) -> Option<Response> {
    let params = mvc::query_and_body(request.uri, request.body);
    match request.action {
        "search_item" => {
            ok(TEMPLATE.search(app, &params, &["name"], &|_| true).await)
        }
        "get_item" => Some(reply(TEMPLATE.get(app, request.arg(0)).await)),
        "add_item" if !request.is_get => ok(TEMPLATE.add(app, request.body)),
        "set_item" if !request.is_get => ok(TEMPLATE.set(app, request.arg(0).unwrap_or(""), request.body)),
        "del_item" if !request.is_get => ok(TEMPLATE.del(app, request.arg(0).unwrap_or(""))),
        "add_item" | "set_item" | "del_item" => ok(json!({"result": "failed"})),
        _ => None,
    }
}

/// `InterfaceController::getInterfaceNames`: device -> description (else the
/// upper-cased key), natural-sorted by description.
fn interface_names(app: &App) -> ONode {
    let Ok(doc) = mvc::load_doc(app) else {
        return ONode::V(json!([]));
    };
    let mut pairs: Vec<(String, String)> = Vec::new();
    for (key, node) in mvc::interfaces(&doc) {
        let device = node.child("if").map(|d| d.text()).unwrap_or_default();
        let label = mvc::if_descr(&key, &node);
        match pairs.iter_mut().find(|(dev, _)| *dev == device) {
            Some(slot) => slot.1 = label,
            None => pairs.push((device, label)),
        }
    }
    pairs.sort_by(|a, b| mvc::natcmp(&a.1, &b.1));
    if pairs.is_empty() {
        return ONode::V(json!([]));
    }
    ONode::M(pairs.into_iter().map(|(k, v)| (k, ONode::s(v))).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::areas::firewall::mvc::tests::test_app;
    use crate::tests::{fake_configd, send};

    const LOG: &str = include_str!("../../../testdata/firewall/logs/diag_log.json");

    #[test]
    fn log_page_adds_bootgrid_counters() {
        let page = log_page(LOG, 1);
        assert_eq!(page["rowCount"], page["rows"].as_array().unwrap().len());
        assert_eq!(page["total"], page["total_rows"]);
        assert_eq!(page["current"], 1);
        assert_eq!(log_page("", 1), json!([]));
    }

    #[tokio::test]
    async fn firewall_and_filter_scopes_query_and_clear_through_configd() {
        fn reply(event: &str) -> &'static str {
            if event.starts_with("system diag log ") {
                include_str!("../../../testdata/firewall/logs/diag_log.json")
            } else {
                "OK"
            }
        }
        let (socket, seen, thread) = fake_configd(reply, 2);
        let (app, dir) = test_app();
        let app = crate::App::with_socket(app.inner.config_path.clone(), app.inner.model.clone(), socket);
        let page = send(&app, "POST", "/api/diagnostics/log/core/filter", r#"{"current":2,"rowCount":50,"searchPhrase":"","severity":["Emergency","Alert"],"validFrom":1700000000.5}"#).await;
        assert_eq!(page["current"], 2, "{page}");
        let cleared = send(&app, "POST", "/api/diagnostics/log/core/firewall/clear", "{}").await;
        assert_eq!(cleared, json!({"status": "ok"}));
        thread.join().unwrap();
        let events = seen.lock().unwrap().clone();
        assert_eq!(events[0], "system diag log '50' '50' '' 'core' 'filter' 'Emergency,Alert' '1700000000.5'");
        assert_eq!(events[1], "system clear log 'core' 'firewall'");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn interface_names_map_devices_and_templates_round_trip() {
        let (app, dir) = test_app();
        let names = send(&app, "GET", "/api/diagnostics/interface/get_interface_names", "").await;
        assert_eq!(names, json!({"vtnet0": "LAN", "lo0": "Loopback"}));
        let added = send(&app, "POST", "/api/diagnostics/lvtemplate/add_item", r#"{"template":{"name":"agent-firewall-test","filters":"action~block,dir=in","or":"0"}}"#).await;
        assert_eq!(added["result"], "saved", "{added}");
        let uuid = added["uuid"].as_str().unwrap().to_string();
        let listed = send(&app, "GET", "/api/diagnostics/lvtemplate/search_item", "").await;
        assert_eq!(listed["rows"][0]["filters"], "action~block,dir=in", "{listed}");
        let gone = send(&app, "POST", &format!("/api/diagnostics/lvtemplate/del_item/{uuid}"), "{}").await;
        assert_eq!(gone["result"], "deleted");
        let _ = std::fs::remove_dir_all(dir);
    }
}
