//! `Monit/Api/ServiceController.php`: the service base over `monit`, enabled by
//! `general.enabled`, the `OPNsense/Monit` template, and no forced restart (a running Monit
//! is reloaded).

use super::MONIT;
use crate::base::api_mutable_service_controller_base::{Enabled, MutableServiceController};
use crate::mvc::router::Endpoints;

const SERVICE: MutableServiceController = MutableServiceController {
    service: "monit",
    model: MONIT,
    enabled: Enabled::Field("general.enabled"),
    template: Some("OPNsense/Monit"),
    force_restart: false,
    interface_registration: false,
    firewall_reload: false,
};

pub(super) fn routes(api: &mut Endpoints) {
    api.route("monit", "service", "start", |call| {
        Box::pin(SERVICE.start(call))
    });
    api.route("monit", "service", "stop", |call| {
        Box::pin(SERVICE.stop(call))
    });
    api.route("monit", "service", "restart", |call| {
        Box::pin(SERVICE.restart(call))
    });
    api.route("monit", "service", "status", |call| {
        Box::pin(SERVICE.status(call))
    });
    api.route("monit", "service", "reconfigure", |call| {
        Box::pin(SERVICE.reconfigure(call))
    });
}
