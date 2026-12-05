//! `controllers/OPNsense/Dnsmasq/Api`: Dnsmasq DNS & DHCP's settings (hosts, domain
//! overrides, tags, DHCP ranges, options and boot entries), the service, and the leases.

mod leases;
mod service;
mod settings;

use crate::mvc::router::Endpoints;

pub fn routes(api: &mut Endpoints) {
    settings::routes(api);
    service::routes(api);
    leases::routes(api);
}
