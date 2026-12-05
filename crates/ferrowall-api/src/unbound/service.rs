//! `controllers/OPNsense/Unbound/Api/ServiceController.php`: the service base over
//! `unbound`, enabled by `general.enabled` (no template of its own), with `dnsbl` (the
//! templates, then the blocklists) and `reconfigure_general` (General's Apply: `dns reload`,
//! the base's reconfigure, `dhcpd restart`).

use hyper::Method;
use serde_json::json;

use super::UNBOUND;
use crate::base::api_mutable_model_controller_base::ModelController;
use crate::base::api_mutable_service_controller_base::{Enabled, MutableServiceController};
use crate::mvc::router::{Call, Endpoints, Reply};
use ferrowall_model::Backend;

const SERVICE: MutableServiceController = MutableServiceController {
    service: "unbound",
    model: UNBOUND,
    enabled: Enabled::Field("general.enabled"),
    template: None,
    force_restart: true,
    interface_registration: false,
    firewall_reload: false,
};

pub(super) fn routes(api: &mut Endpoints) {
    api.route("unbound", "service", "start", |call| {
        Box::pin(SERVICE.start(call))
    });
    api.route("unbound", "service", "stop", |call| {
        Box::pin(SERVICE.stop(call))
    });
    api.route("unbound", "service", "restart", |call| {
        Box::pin(SERVICE.restart(call))
    });
    api.route("unbound", "service", "status", |call| {
        Box::pin(SERVICE.status(call))
    });
    api.route("unbound", "service", "reconfigure", |call| {
        Box::pin(SERVICE.reconfigure(call))
    });
    api.route("unbound", "service", "dnsbl", |call| Box::pin(dnsbl(call)));
    api.route("unbound", "service", "reconfigure_general", |call| {
        Box::pin(reconfigure_general(call))
    });
}

/// `dnsblAction()`: on a POST, Unbound's templates, then `unbound dnsbl`, its answer as it
/// is.
async fn dnsbl(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        if call.method != Method::POST {
            return Ok(json!({"status": "failed"}));
        }
        let configd = &state.configd;
        let _ = configd.configd_run("template reload OPNsense/Unbound/*");
        let response = configd.configd_run("unbound dnsbl").unwrap_or_default();
        Ok(json!({"status": response}))
    })
    .await
}

/// `reconfigureGeneralAction()`: on a POST, `dns reload`, the base's reconfigure, then
/// `dhcpd restart`; the reconfigure's answer.
async fn reconfigure_general(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        if call.method != Method::POST {
            return Ok(json!({"status": "failed"}));
        }
        let _ = state.configd.configd_run("dns reload");
        // A failure the reconfigure throws skips the DHCP restart, as in PHP.
        let result = SERVICE.reconfigure_now(state, call)?;
        let _ = state.configd.configd_run("dhcpd restart");
        Ok(result)
    })
    .await
}
