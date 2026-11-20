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
    for (action, handler) in [
        (
            "get_vip_status",
            interface::get_vip_status as crate::mvc::router::Handler,
        ),
        ("carp_status", interface::carp_status),
        ("get_pfsync_nodes", interface::get_pfsync_nodes),
    ] {
        api.route("diagnostics", "interface", action, handler);
    }
    api.route_prefix("diagnostics", "log", log::call);
    system::routes(api);
}
