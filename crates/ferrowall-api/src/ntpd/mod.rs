//! `controllers/OPNsense/Ntpd/Api`: Network Time's status, from configd's `ntpd status`.

mod service;

use crate::mvc::router::Endpoints;

pub fn routes(api: &mut Endpoints) {
    service::routes(api);
}
