//! `controllers/OPNsense/Routes/Api/GatewayController.php`: dpinger's gateway status as a
//! list.

use ferrowall_model::Backend;
use serde_json::{json, Value};

use crate::base::api_mutable_model_controller_base::ModelController;
use crate::mvc::router::{Call, Endpoints, Reply};

pub fn routes(api: &mut Endpoints) {
    api.route("routes", "gateway", "status", |call| Box::pin(status(call)));
}

/// `statusAction()`: `interface gateways status`'s gateways, `failed` when it lists none.
async fn status(call: Call) -> Reply {
    ModelController::run(call, |state, _| {
        let answer: Value = state
            .configd
            .configd_run("interface gateways status")
            .ok()
            .and_then(|answer| serde_json::from_str(&answer).ok())
            .unwrap_or(Value::Null);
        Ok(match answer {
            Value::Object(gateways) if !gateways.is_empty() => {
                json!({ "items": gateways.values().collect::<Vec<_>>(), "status": "ok" })
            }
            Value::Array(gateways) if !gateways.is_empty() => {
                json!({ "items": gateways, "status": "ok" })
            }
            _ => json!({ "items": [], "status": "failed" }),
        })
    })
    .await
}
