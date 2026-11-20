//! Twins of `controllers/OPNsense/Routing/Api/`: System: Gateways.

pub mod group_settings;
pub mod settings;

use ferrowall_model::Backend;
use hyper::Method;
use serde_json::json;

use crate::base::api_mutable_model_controller_base::ModelController;
use crate::mvc::router::{Call, Endpoints, Reply};

pub fn routes(api: &mut Endpoints) {
    settings::routes(api);
    group_settings::routes(api);
}

/// Both controllers' `reconfigureAction()`: the routes configured again, on a POST.
async fn reconfigure(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        if call.method != Method::POST {
            return Ok(json!({ "status": "failed" }));
        }
        // configdRun()'s answer is not looked at.
        let _ = state.configd.configd_run("interface routes configure");
        Ok(json!({ "status": "ok" }))
    })
    .await
}
