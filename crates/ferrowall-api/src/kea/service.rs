//! `Kea/Api/ServiceController.php`: the service base over `kea` (template `OPNsense/Kea`),
//! enabled while DHCPv4 or DHCPv6 is (`general.enabled` `1` in either stored model).

use super::subnets::Family;
use crate::base::api_mutable_model_controller_base::with_context;
use crate::base::api_mutable_service_controller_base::{Enabled, MutableServiceController};
use crate::mvc::router::{Call, Endpoints};
use crate::AppState;
use ferrowall_model::{Config, Error};

const SERVICE: MutableServiceController = MutableServiceController {
    service: "kea",
    model: Family::V4.controller(),
    enabled: Enabled::Own(enabled),
    template: Some("OPNsense/Kea"),
    force_restart: true,
    interface_registration: false,
    firewall_reload: false,
};

/// `serviceEnabled()`.
fn enabled(state: &AppState, call: &Call) -> Result<bool, Error> {
    let doc = Config::open(&state.config_path)?.document;
    with_context(state, &doc, &call.catalog, |ctx| {
        for family in [Family::V4, Family::V6] {
            let model = family.controller().load(state, ctx)?;
            if model
                .get_node_by_reference("general.enabled")
                .is_some_and(|field| field.value() == "1")
            {
                return Ok(true);
            }
        }
        Ok(false)
    })
}

pub(super) fn routes(api: &mut Endpoints) {
    api.route("kea", "service", "start", |call| {
        Box::pin(SERVICE.start(call))
    });
    api.route("kea", "service", "stop", |call| {
        Box::pin(SERVICE.stop(call))
    });
    api.route("kea", "service", "restart", |call| {
        Box::pin(SERVICE.restart(call))
    });
    api.route("kea", "service", "status", |call| {
        Box::pin(SERVICE.status(call))
    });
    api.route("kea", "service", "reconfigure", |call| {
        Box::pin(SERVICE.reconfigure(call))
    });
}
