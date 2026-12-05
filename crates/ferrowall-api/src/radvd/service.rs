//! `controllers/OPNsense/Radvd/Api/ServiceController.php`: the service base over `radvd`
//! (template `OPNsense/Radvd`), always enabled ("radvd_enabled() code is complicated"), with
//! its own `reconfigure`: `radvd configure` on a POST, whatever it answers.

use hyper::Method;
use serde_json::json;

use super::RADVD;
use crate::base::api_mutable_model_controller_base::ModelController;
use crate::base::api_mutable_service_controller_base::{Enabled, MutableServiceController};
use crate::mvc::router::{Call, Endpoints, Reply};
use ferrowall_model::Backend;

const SERVICE: MutableServiceController = MutableServiceController {
    service: "radvd",
    model: RADVD,
    enabled: Enabled::Always,
    template: Some("OPNsense/Radvd"),
    force_restart: true,
    interface_registration: false,
    firewall_reload: false,
};

pub(super) fn routes(api: &mut Endpoints) {
    api.route("radvd", "service", "start", |call| {
        Box::pin(SERVICE.start(call))
    });
    api.route("radvd", "service", "stop", |call| {
        Box::pin(SERVICE.stop(call))
    });
    api.route("radvd", "service", "restart", |call| {
        Box::pin(SERVICE.restart(call))
    });
    api.route("radvd", "service", "status", |call| {
        Box::pin(SERVICE.status(call))
    });
    api.route("radvd", "service", "reconfigure", |call| {
        Box::pin(reconfigure(call))
    });
}

async fn reconfigure(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        if call.method != Method::POST {
            return Ok(json!({"status": "failed"}));
        }
        let _ = state.configd.configd_run("radvd configure");
        Ok(json!({"status": "ok"}))
    })
    .await
}
