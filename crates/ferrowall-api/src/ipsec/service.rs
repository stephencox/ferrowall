//! `controllers/OPNsense/IPsec/Api/ServiceController.php`: the service base over `ipsec`,
//! enabled by `general.enabled` (IPsec's `<ipsec><enable>`), the `OPNsense/IPsec` template,
//! with interface registration and a firewall reload, no forced restart.

use super::IPSEC;
use crate::base::api_mutable_service_controller_base::{Enabled, MutableServiceController};
use crate::mvc::router::Endpoints;

const SERVICE: MutableServiceController = MutableServiceController {
    service: "ipsec",
    model: IPSEC,
    enabled: Enabled::Field("general.enabled"),
    template: Some("OPNsense/IPsec"),
    force_restart: false,
    interface_registration: true,
    firewall_reload: true,
};

pub(super) fn routes(api: &mut Endpoints) {
    api.route("ipsec", "service", "start", |call| {
        Box::pin(SERVICE.start(call))
    });
    api.route("ipsec", "service", "stop", |call| {
        Box::pin(SERVICE.stop(call))
    });
    api.route("ipsec", "service", "restart", |call| {
        Box::pin(SERVICE.restart(call))
    });
    api.route("ipsec", "service", "reconfigure", |call| {
        Box::pin(SERVICE.reconfigure(call))
    });
    api.route("ipsec", "service", "status", |call| {
        Box::pin(SERVICE.status(call))
    });
}
