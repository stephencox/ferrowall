//! `Dnsmasq/Api/ServiceController.php`: the service base over `dnsmasq`, enabled by
//! `enable`, no template, the base's forced restart, and the firewall reloaded after
//! (`invokeFirewallReload()`).

use super::settings::DNSMASQ;
use crate::base::api_mutable_service_controller_base::{Enabled, MutableServiceController};
use crate::mvc::router::Endpoints;

const SERVICE: MutableServiceController = MutableServiceController {
    service: "dnsmasq",
    model: DNSMASQ,
    enabled: Enabled::Field("enable"),
    template: None,
    force_restart: true,
    interface_registration: false,
    firewall_reload: true,
};

pub(super) fn routes(api: &mut Endpoints) {
    api.route("dnsmasq", "service", "start", |call| {
        Box::pin(SERVICE.start(call))
    });
    api.route("dnsmasq", "service", "stop", |call| {
        Box::pin(SERVICE.stop(call))
    });
    api.route("dnsmasq", "service", "restart", |call| {
        Box::pin(SERVICE.restart(call))
    });
    api.route("dnsmasq", "service", "status", |call| {
        Box::pin(SERVICE.status(call))
    });
    api.route("dnsmasq", "service", "reconfigure", |call| {
        Box::pin(SERVICE.reconfigure(call))
    });
}
