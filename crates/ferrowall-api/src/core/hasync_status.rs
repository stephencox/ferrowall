//! `controllers/OPNsense/Core/Api/HasyncStatusController.php`: the peer as configd's
//! `system ha exec` reaches it over XMLRPC. Its answers are passed through as PHP decodes
//! them; a service action first syncs the configuration and has the peer reload its
//! templates.

use std::future::Future;
use std::pin::Pin;

use hyper::{Method, StatusCode};
use serde_json::{json, Map, Value};

use crate::backend::configdp;
use crate::base::search_recordset_base::search_recordset_base;
use crate::mvc::router::{Call, Endpoints, Reply};
use crate::AppState;

type Action = Pin<Box<dyn Future<Output = Reply> + Send>>;

pub fn routes(api: &mut Endpoints) {
    api.route("core", "hasync_status", "version", version);
    api.route("core", "hasync_status", "services", services);
    api.route("core", "hasync_status", "stop", |call| {
        service(call, "stop")
    });
    api.route("core", "hasync_status", "start", |call| {
        service(call, "start")
    });
    api.route("core", "hasync_status", "restart", |call| {
        service(call, "restart")
    });
    api.route("core", "hasync_status", "restart_all", restart_all);
}

async fn configd(state: &AppState, action: &str) -> String {
    state.configd.run_async(action).await.unwrap_or_default()
}

/// `json_decode($answer, true)`: `None` for what isn't JSON.
fn decode(answer: &str) -> Option<Value> {
    serde_json::from_str(answer).ok()
}

/// What `afterExecuteRoute()` sends for an action's result: an array as JSON, anything else
/// (null, a number, `true`) as an empty body.
fn answer(value: Option<Value>) -> Reply {
    match value {
        Some(value @ (Value::Object(_) | Value::Array(_))) => Reply::Json(StatusCode::OK, value),
        Some(Value::String(text)) => Reply::Text(StatusCode::OK, text),
        _ => Reply::Text(StatusCode::OK, String::new()),
    }
}

fn failed() -> Reply {
    Reply::Json(StatusCode::OK, json!({"status": "failed"}))
}

/// PHP's `empty()` of a decoded value.
fn empty(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null | Value::Bool(false)) => true,
        Some(Value::Bool(true)) => false,
        Some(Value::Number(number)) => number.as_f64() == Some(0.0),
        Some(Value::String(text)) => text.is_empty() || text == "0",
        Some(Value::Array(list)) => list.is_empty(),
        Some(Value::Object(map)) => map.is_empty(),
    }
}

/// `(string)` of a decoded value, as PHP concatenates it.
fn text(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::Bool(true)) => "1".into(),
        Some(Value::Array(_) | Value::Object(_)) => "Array".into(),
        _ => String::new(),
    }
}

/// `versionAction()`.
fn version(call: Call) -> Action {
    Box::pin(async move {
        answer(decode(
            &configd(&call.state, "system ha exec version").await,
        ))
    })
}

/// `servicesAction()`: the cached service list, each with a `uid` of its name and id.
fn services(call: Call) -> Action {
    Box::pin(async move {
        let data = decode(&configd(&call.state, "system ha services_cached").await);
        let records = data
            .as_ref()
            .and_then(|data| data.get("response"))
            .filter(|response| !empty(Some(response)))
            .cloned()
            .unwrap_or_else(|| json!([]));
        let mut uid = |record: &mut Map<String, Value>| {
            let mut uid = text(record.get("name"));
            if !empty(record.get("id")) {
                uid.push('_');
                uid.push_str(&text(record.get("id")));
            }
            record.insert("uid".into(), Value::String(uid));
            true
        };
        Reply::Json(
            StatusCode::OK,
            search_recordset_base(&call.post, &records, None, None, Some(&mut uid)),
        )
    })
}

/// `remoteServiceAction()`: sync, reload the peer's templates, then the action.
async fn remote_service(state: &AppState, action: &str, service: &str, id: &str) -> Reply {
    configd(state, "system ha exec exec_sync").await;
    configd(state, "system ha exec reload_templates").await;
    answer(decode(
        &configd(state, &configdp("system ha exec", &[action, service, id])).await,
    ))
}

/// `stopAction()`, `startAction()`, `restartAction()`, for a POST.
fn service(call: Call, action: &'static str) -> Action {
    Box::pin(async move {
        if call.method != Method::POST {
            return failed();
        }
        let service = call.route.params.first().cloned().unwrap_or_default();
        let id = call.route.params.get(1).cloned().unwrap_or_default();
        remote_service(&call.state, action, &service, &id).await
    })
}

/// `restartAllAction()`: every service the peer lists restarted in its order, or, when it
/// lists none, the one named in the path.
fn restart_all(call: Call) -> Action {
    Box::pin(async move {
        if call.method != Method::POST {
            return failed();
        }
        let services = decode(&configd(&call.state, "system ha exec services").await);
        let response = services.as_ref().and_then(|data| data.get("response"));
        if !empty(response) {
            let list: Vec<Value> = match response {
                Some(Value::Array(list)) => list.clone(),
                Some(Value::Object(map)) => map.values().cloned().collect(),
                // count() of a string or number: a TypeError in PHP 8.
                _ => {
                    return Reply::Error(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        json!({ "errorMessage": "Unexpected error, check log for details" }),
                    )
                }
            };
            configd(&call.state, "system ha exec exec_sync").await;
            configd(&call.state, "system ha exec reload_templates").await;
            for service in &list {
                let name = text(service.get("name"));
                let id = text(service.get("id"));
                configd(
                    &call.state,
                    &configdp("system ha exec", &["restart", &name, &id]),
                )
                .await;
            }
            return Reply::Json(StatusCode::OK, json!({"status": "ok", "count": list.len()}));
        }
        let service = call.route.params.first().cloned().unwrap_or_default();
        let id = call.route.params.get(1).cloned().unwrap_or_default();
        remote_service(&call.state, "restart", &service, &id).await
    })
}
