//! `OPNsense\DHCRelay\Api`: SettingsController (relays with live status,
//! destinations, safe delete) and ServiceController (`reconfigure` only).

use serde_json::{json, Value};

use super::ctl::{self, GridDef};
use super::configdp;
use super::service::run;
use crate::areas::Request;
use crate::App;

pub const MODEL: &str = "OPNsense/DHCRelay/DHCRelay.xml";

const GRIDS: &[GridDef] = &[
    GridDef { noun: "relay", key: "relay", path: "relays", fields: Some(&["enabled", "interface", "destination", "agent_info"]), sort: Some("interface") },
    GridDef { noun: "dest", key: "destination", path: "destinations", fields: Some(&["name", "server"]), sort: Some("name") },
];

pub async fn answer(app: &App, request: &Request<'_>, action: &str) -> Option<Value> {
    match (request.controller, action) {
        ("settings", "search_relay") => Some(search_relay(app, request).await),
        // SettingsController has no toggleDest action.
        ("settings", "toggle_dest") => None,
        ("settings", _) => ctl::standard_with(app, request, action, MODEL, None, GRIDS, true).await,
        ("service", "reconfigure") => Some(if request.is_get {
            json!({"status": "failed"})
        } else {
            run(app, "dhcrelay configure").await;
            json!({"status": "ok"})
        }),
        _ => None,
    }
}

async fn search_relay(app: &App, request: &Request<'_>) -> Value {
    let mut result = ctl::search_sorted(app, MODEL, "relays", GRIDS[0].fields, Some("interface"), None, request).await;
    let services: Value = serde_json::from_str(run(app, &configdp("service list", &["dhcrelay"])).await.trim()).unwrap_or(json!([]));
    let mut status = std::collections::HashMap::new();
    for service in services.as_array().cloned().unwrap_or_default() {
        let id = service["id"].as_str().unwrap_or("").to_string();
        let text = service["status"].as_str().unwrap_or("");
        let red = text.find("not running").is_some_and(|at| at > 0);
        status.insert(id, if red { "red" } else { "green" });
    }
    if let Some(rows) = result.get_mut("rows").and_then(Value::as_array_mut) {
        for row in rows {
            let uuid = row["uuid"].as_str().unwrap_or("").to_string();
            row["status"] = json!(status.get(&uuid).copied().unwrap_or("grey"));
        }
    }
    result
}
