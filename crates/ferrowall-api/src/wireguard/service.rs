//! `controllers/OPNsense/Wireguard/Api/ServiceController.php`: the service base over
//! `wireguard`, enabled by General's `enabled`, with its own `reconfigure`: the interface
//! registration, the `OPNsense/Wireguard` template and `wireguard configure`, whether
//! WireGuard is on or off (the script stops what is off).

use hyper::Method;
use serde_json::json;

use super::GENERAL;
use crate::backend::escapeshellarg;
use crate::base::api_mutable_model_controller_base::ModelController;
use crate::base::api_mutable_service_controller_base::MutableServiceController;
use crate::mvc::router::{Call, Endpoints, Reply};
use ferrowall_model::Backend;

const SERVICE: MutableServiceController = MutableServiceController {
    service: "wireguard",
    model: GENERAL,
    enabled: "enabled",
    template: Some("OPNsense/Wireguard"),
    force_restart: false,
    interface_registration: false,
    firewall_reload: false,
};

pub(super) fn routes(api: &mut Endpoints) {
    api.route("wireguard", "service", "start", |call| {
        Box::pin(SERVICE.start(call))
    });
    api.route("wireguard", "service", "stop", |call| {
        Box::pin(SERVICE.stop(call))
    });
    api.route("wireguard", "service", "restart", |call| {
        Box::pin(SERVICE.restart(call))
    });
    api.route("wireguard", "service", "status", |call| {
        Box::pin(SERVICE.status(call))
    });
    api.route("wireguard", "service", "reconfigure", |call| {
        Box::pin(reconfigure(call))
    });
}

/// `reconfigureAction()`: POST only; each configd call's answer is ignored.
async fn reconfigure(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        if call.method != Method::POST {
            return Ok(json!({ "result": "failed" }));
        }
        let configd = &state.configd;
        let _ = configd.configd_run("interface invoke registration");
        let _ = configd.configd_run(&format!(
            "template reload {}",
            escapeshellarg("OPNsense/Wireguard")
        ));
        let _ = configd.configd_run("wireguard configure");
        Ok(json!({ "result": "ok" }))
    })
    .await
}
