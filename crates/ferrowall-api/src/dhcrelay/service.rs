//! `controllers/OPNsense/DHCRelay/Api/ServiceController.php`: an `ApiControllerBase` with
//! only `reconfigure` (`dhcrelay configure` on a POST, whatever it answers).

use hyper::Method;
use serde_json::json;

use crate::base::api_mutable_model_controller_base::ModelController;
use crate::mvc::router::{Call, Endpoints, Reply};
use ferrowall_model::Backend;

pub(super) fn routes(api: &mut Endpoints) {
    api.route("dhcrelay", "service", "reconfigure", |call| {
        Box::pin(reconfigure(call))
    });
}

async fn reconfigure(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        if call.method != Method::POST {
            return Ok(json!({"status": "failed"}));
        }
        let _ = state.configd.configd_run("dhcrelay configure");
        Ok(json!({"status": "ok"}))
    })
    .await
}
