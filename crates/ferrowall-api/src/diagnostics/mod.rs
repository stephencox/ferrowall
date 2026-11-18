//! Twins of `controllers/OPNsense/Diagnostics/Api/`.

pub mod log;

use crate::mvc::router::Endpoints;

pub fn routes(api: &mut Endpoints) {
    api.route_prefix("diagnostics", "log", log::call);
}
