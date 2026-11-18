//! Twins of `controllers/OPNsense/Cron/Api/`.

pub mod service;
pub mod settings;

use crate::mvc::router::Endpoints;

pub fn routes(api: &mut Endpoints) {
    settings::routes(api);
    service::routes(api);
}
