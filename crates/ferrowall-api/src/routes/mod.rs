//! Twins of `controllers/OPNsense/Routes/Api/`: System: Routes: Configuration.

pub mod gateway;
pub mod routes_controller;

use crate::mvc::router::Endpoints;

pub fn routes(api: &mut Endpoints) {
    routes_controller::routes(api);
    gateway::routes(api);
}
