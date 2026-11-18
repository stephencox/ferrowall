//! Twins of `controllers/OPNsense/Diagnostics/Api/`.

pub mod activity;
pub mod interface;
pub mod log;
pub mod system;

use crate::mvc::router::Endpoints;

pub fn routes(api: &mut Endpoints) {
    api.route(
        "diagnostics",
        "activity",
        "get_activity",
        activity::get_activity,
    );
    api.route(
        "diagnostics",
        "interface",
        "get_routes",
        interface::get_routes,
    );
    api.route(
        "diagnostics",
        "interface",
        "del_route",
        interface::del_route,
    );
    api.route_prefix("diagnostics", "log", log::call);
    system::routes(api);
}
