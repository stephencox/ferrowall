//! `controllers/OPNsense/Hostdiscovery/Api`: Neighbors: Automatic Discovery, the hostwatch
//! service's settings, its control, and the hosts it found.

mod service;
mod settings;

use crate::mvc::router::Endpoints;

pub fn routes(api: &mut Endpoints) {
    settings::routes(api);
    service::routes(api);
}
