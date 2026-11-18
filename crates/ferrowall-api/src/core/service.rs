//! `controllers/OPNsense/Core/Api/ServiceController.php`: the services `service list` names,
//! searched as a recordset, and each started, stopped or restarted by name and instance id.

use std::future::Future;
use std::pin::Pin;

use hyper::{Method, StatusCode};
use serde_json::{json, Value};

use crate::backend::configdp;
use crate::base::search_recordset_base::search_recordset_base;
use crate::mvc::router::{Call, Endpoints, Reply};
use crate::php;

type Action = Pin<Box<dyn Future<Output = Reply> + Send>>;

pub fn routes(api: &mut Endpoints) {
    api.route("core", "service", "search", search);
    api.route("core", "service", "start", |call| {
        act(call, "service start")
    });
    api.route("core", "service", "stop", |call| act(call, "service stop"));
    api.route("core", "service", "restart", |call| {
        act(call, "service restart")
    });
}

/// `searchAction()`: each service as `id` (its name, and `/<id>` for an instance), whether
/// it is `locked`, whether it is `running`, and its description in the caller's language.
fn search(call: Call) -> Action {
    Box::pin(async move {
        let answer = call
            .state
            .configd
            .run_async("service list")
            .await
            .unwrap_or_default();
        let data: Value = serde_json::from_str(&answer).unwrap_or(Value::Null);
        let services: Vec<&Value> = match &data {
            Value::Array(list) => list.iter().collect(),
            Value::Object(map) => map.values().collect(),
            _ => Vec::new(),
        };
        let records: Vec<Value> = services
            .into_iter()
            .map(|service| {
                let name = php::string(service.get("name").unwrap_or(&Value::Null));
                let id = match service.get("id") {
                    Some(id) => format!("{name}/{}", php::string(id)),
                    None => name.clone(),
                };
                let locked =
                    !php::empty(service.get("locked")) || !php::empty(service.get("nocheck"));
                let running = service
                    .get("status")
                    .map(php::string)
                    .is_some_and(|status| status.contains("is running"));
                let description = php::string(service.get("description").unwrap_or(&Value::Null));
                json!({
                    "id": id,
                    "locked": u8::from(locked),
                    "running": u8::from(running),
                    "description": call.catalog.gettext(&description),
                    "name": name,
                })
            })
            .collect();
        Reply::Json(
            StatusCode::OK,
            search_recordset_base(&call.post, &Value::Array(records), None, None, None),
        )
    })
}

/// `startAction($name, $id = '')` and the others: on a POST, `<action> <name> <id>`.
fn act(call: Call, action: &'static str) -> Action {
    Box::pin(async move {
        if call.method != Method::POST {
            return Reply::Json(StatusCode::OK, json!({"result": "failed"}));
        }
        // Without a name PHP's action is called with too few arguments.
        let Some(name) = call.route.params.first().cloned() else {
            return Reply::Error(
                StatusCode::INTERNAL_SERVER_ERROR,
                json!({ "errorMessage": "Unexpected error, check log for details" }),
            );
        };
        let id = call.route.params.get(1).cloned().unwrap_or_default();
        let _ = call
            .state
            .configd
            .run_async(&configdp(action, &[&name, &id]))
            .await;
        Reply::Json(StatusCode::OK, json!({"result": "ok"}))
    })
}
