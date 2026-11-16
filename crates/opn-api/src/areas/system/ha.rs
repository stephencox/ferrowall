//! System: High Availability. `Core\Api\HasyncController` (Settings) and
//! `Core\Api\HasyncStatusController` (Status: the backup firewall over XMLRPC).

use axum::response::Response;
use serde_json::{json, Value};

use super::{configd_json, configd_text, configdp, reply, search_recordset};
use crate::areas::Request;
use crate::App;

const MODEL: &str = "OPNsense/Core/Hasync.xml";

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    if request.module != "core" {
        return None;
    }
    let value = match (request.controller, request.action) {
        ("hasync", "get") => {
            let mut value = super::container_get(app, MODEL, "hasync").await;
            if let Some(hasync) = value.get_mut("hasync").and_then(Value::as_object_mut) {
                let stored = crate::load_config(app).ok().and_then(|document| document.root.child("hasync").and_then(|node| node.child("pfsyncinterface")).map(|node| node.text())).unwrap_or_default();
                hasync.insert("pfsyncinterface".into(), pfsync_interfaces(app, &stored));
            }
            value
        }
        ("hasync", "set") => super::container_set(app, request, MODEL, "hasync").await,
        ("hasync", "reconfigure") => {
            let mut result = json!({"status": "failed"});
            if !request.is_get {
                result["status"] = json!(configd_text(app, "interface pfsync configure").await.trim().to_lowercase());
            }
            result
        }
        ("hasync_status", "version") => configd_json(app, "system ha exec version").await.unwrap_or(Value::Null),
        ("hasync_status", "services") => {
            let data = configd_json(app, "system ha services_cached").await;
            search_recordset(request, service_rows(data.as_ref()), None, None)
        }
        ("hasync_status", action @ ("stop" | "start" | "restart")) => {
            if request.is_get {
                return Some(reply(json!({"status": "failed"})));
            }
            remote_service(app, action, request.arg(0).unwrap_or(""), request.arg(1).unwrap_or("")).await
        }
        ("hasync_status", "remote_service" | "remoteService") => return Some(private_action(request.args.len(), 3)),
        ("hasync_status", "restart_all" | "restartAll") => {
            if request.is_get {
                return Some(reply(json!({"status": "failed"})));
            }
            let services = configd_json(app, "system ha exec services").await;
            let list = services.as_ref().and_then(|value| value.get("response")).and_then(Value::as_array).filter(|list| !list.is_empty()).cloned();
            match list {
                Some(list) => {
                    configd_text(app, "system ha exec exec_sync").await;
                    configd_text(app, "system ha exec reload_templates").await;
                    for service in &list {
                        let name = service.get("name").map(super::value_text).unwrap_or_default();
                        let id = service.get("id").map(super::value_text).unwrap_or_default();
                        configd_text(app, &configdp("system ha exec", &["restart", &name, &id])).await;
                    }
                    json!({"status": "ok", "count": list.len()})
                }
                None => remote_service(app, "restart", request.arg(0).unwrap_or(""), request.arg(1).unwrap_or("")).await,
            }
        }
        _ => return None,
    };
    Some(reply(value))
}

/// A private controller method reached by URL (`remoteServiceAction($action,
/// $service, $service_id)`): `Dispatcher::resolve()` counts its required
/// parameters first (fewer arguments: `ParameterMismatchException`, the
/// router's 404), then invoking it from outside the class is an `Error`
/// (500). Nothing reaches configd either way.
fn private_action(offered: usize, required: usize) -> Response {
    use axum::http::StatusCode;
    use axum::response::IntoResponse;
    if offered < required {
        (StatusCode::NOT_FOUND, axum::Json(json!({"errorMessage": "Endpoint not found"}))).into_response()
    } else {
        (StatusCode::INTERNAL_SERVER_ERROR, axum::Json(json!({"errorMessage": "Unexpected error, check log for details"}))).into_response()
    }
}

/// `pfsyncinterface` (InterfaceField, `BlankDesc` "Disabled", filter
/// `virtual` /^(?!1).*$/): configured interfaces that are not virtual.
fn pfsync_interfaces(app: &App, stored: &str) -> Value {
    let mut map = serde_json::Map::new();
    map.insert(String::new(), json!({"value": "Disabled", "selected": u8::from(stored.is_empty())}));
    if let Ok(document) = crate::load_config(app) {
        if let Some(interfaces) = document.root.child("interfaces") {
            for interface in interfaces.element_children() {
                if interface.child("virtual").is_some_and(|node| node.text().starts_with('1')) {
                    continue;
                }
                let descr = interface.child("descr").map(|node| node.text()).filter(|text| !text.is_empty()).unwrap_or_else(|| interface.name.to_uppercase());
                map.insert(interface.name.clone(), json!({"value": descr, "selected": u8::from(interface.name == stored)}));
            }
        }
    }
    Value::Object(map)
}

/// `remoteServiceAction`: sync, reload templates, then the action on the peer.
async fn remote_service(app: &App, action: &str, service: &str, id: &str) -> Value {
    configd_text(app, "system ha exec exec_sync").await;
    configd_text(app, "system ha exec reload_templates").await;
    configd_json(app, &configdp("system ha exec", &[action, service, id])).await.unwrap_or(Value::Null)
}

/// `servicesAction` rows: `response` of the cached peer list with a `uid`.
fn service_rows(data: Option<&Value>) -> Vec<Value> {
    let Some(list) = data.and_then(|value| value.get("response")).and_then(Value::as_array) else {
        return Vec::new();
    };
    list.iter()
        .map(|record| {
            let mut record = record.clone();
            let mut uid = record.get("name").map(super::value_text).unwrap_or_default();
            let id = record.get("id").map(super::value_text).unwrap_or_default();
            if !id.is_empty() && id != "0" {
                uid = format!("{uid}_{id}");
            }
            if let Some(map) = record.as_object_mut() {
                map.insert("uid".into(), json!(uid));
            }
            record
        })
        .collect()
}


#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::areas::system::testing::app_with;
    use crate::tests::{fake_configd, send};

    fn reply(event: &str) -> &'static str {
        match event {
            "system ha exec version" => r#"{"status":"error","message":"No backup host configured"}"#,
            "system ha services_cached" => r#"{"response":[{"name":"unbound","description":"Unbound DNS","status":true,"nocheck":false},{"name":"openvpn","id":"1","description":"OpenVPN server","status":false}]}"#,
            "system ha exec services" => r#"{"response":[{"name":"unbound"},{"name":"openvpn","id":"1"}]}"#,
            "interface pfsync configure" => "OK\n",
            _ => r#"{"status":"ok"}"#,
        }
    }

    fn options(event: &str) -> &'static str {
        match event {
            "system ha options" => r#"{"aliases": "Aliases", "users": "Users and Groups", "categories": "Firewall Categories", "certs": "Certificates and Authorities"}"#,
            _ => "",
        }
    }

    /// pfsyncinterface keeps BlankDesc "Disabled" and drops virtual interfaces
    /// (lo0); syncitems is filled from `system ha options` and validated.
    #[tokio::test]
    async fn settings_list_php_options_and_validate_sync_items() {
        let (socket, seen, thread) = fake_configd(options, 3);
        let (app, dir) = app_with("<opnsense><interfaces><lan><if>vtnet0</if><descr>LAN</descr></lan><lo0><if>lo0</if><descr>Loopback</descr><virtual>1</virtual></lo0></interfaces><hasync><syncitems>users,aliases</syncitems></hasync></opnsense>", socket);
        let got = send(&app, "GET", "/api/core/hasync/get", "").await;
        assert_eq!(got["hasync"]["pfsyncinterface"], json!({"": {"value": "Disabled", "selected": 1}, "lan": {"value": "LAN", "selected": 0}}));
        assert_eq!(got["hasync"]["syncitems"]["users"], json!({"value": "Users and Groups", "selected": 1}));
        assert_eq!(got["hasync"]["syncitems"]["certs"], json!({"value": "Certificates and Authorities", "selected": 0}));
        let bad = send(&app, "POST", "/api/core/hasync/set", r#"{"hasync":{"syncitems":"users,nope"}}"#).await;
        assert_eq!(bad, json!({"result": "failed", "validations": {"hasync.syncitems": "Specify valid list of applications to sync."}}));
        let good = send(&app, "POST", "/api/core/hasync/set", r#"{"hasync":{"syncitems":"certs"}}"#).await;
        assert_eq!(good["result"], "saved", "{good}");
        thread.join().unwrap();
        assert_eq!(seen.lock().unwrap().len(), 3);
        let stored = std::fs::read_to_string(dir.join("config.xml")).unwrap();
        assert!(stored.contains("<syncitems>certs</syncitems>"), "{stored}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn remote_service_is_private_and_never_reaches_configd() {
        use tower::ServiceExt;
        let (socket, seen, thread) = fake_configd(reply, 1);
        let (app, dir) = app_with("<opnsense><hasync/></opnsense>", socket);
        for (method, uri, status, message) in [
            ("POST", "/api/core/hasync_status/remote_service/restart/dhcpd", 404, "Endpoint not found"),
            ("GET", "/api/core/hasync_status/remote_service/restart/dhcpd", 404, "Endpoint not found"),
            ("POST", "/api/core/hasync_status/remote_service", 404, "Endpoint not found"),
            ("POST", "/api/core/hasync_status/remoteService/restart/x", 404, "Endpoint not found"),
            ("POST", "/api/core/hasync_status/remote_service/restart/dhcpd/1", 500, "Unexpected error, check log for details"),
            ("GET", "/api/core/hasync_status/remote_service/start/openvpn/1", 500, "Unexpected error, check log for details"),
        ] {
            let request = axum::http::Request::builder().method(method).uri(uri).header("content-type", "application/json").body(axum::body::Body::from("{}")).unwrap();
            let response = app.clone().router().oneshot(request).await.unwrap();
            assert_eq!(response.status(), status, "{uri}");
            assert_eq!(crate::tests::body_json(response).await, json!({"errorMessage": message}), "{uri}");
        }
        thread.join().unwrap();
        assert!(seen.lock().unwrap().is_empty(), "the private action sends nothing: {:?}", seen.lock().unwrap());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn status_lists_peer_services_and_actions_sync_first() {
        let (socket, seen, thread) = fake_configd(reply, 13);
        let (app, dir) = app_with("<opnsense><hasync/></opnsense>", socket);
        assert_eq!(send(&app, "GET", "/api/core/hasync_status/version", "").await["status"], "error");
        let services = send(&app, "POST", "/api/core/hasync_status/services", r#"{"current":1,"rowCount":10}"#).await;
        assert_eq!(services["total"], 2);
        assert_eq!(services["rows"][1]["uid"], "openvpn_1");
        assert_eq!(send(&app, "GET", "/api/core/hasync_status/stop/unbound", "").await, json!({"status": "failed"}));
        assert_eq!(send(&app, "POST", "/api/core/hasync_status/restart/openvpn/1", "{}").await, json!({"status": "ok"}));
        assert_eq!(send(&app, "POST", "/api/core/hasync_status/restart_all", "{}").await, json!({"status": "ok", "count": 2}));
        assert_eq!(send(&app, "POST", "/api/core/hasync/reconfigure", "{}").await, json!({"status": "ok"}));
        thread.join().unwrap();
        let events = seen.lock().unwrap().clone();
        assert_eq!(&events[2..5], ["system ha exec exec_sync", "system ha exec reload_templates", "system ha exec 'restart' 'openvpn' '1'"]);
        assert!(events.contains(&"system ha exec 'restart' 'unbound' ''".to_string()), "{events:?}");
        assert_eq!(events.last().unwrap(), "interface pfsync configure");
        let _ = std::fs::remove_dir_all(dir);
    }
}
