//! Twins of `controllers/OPNsense/Diagnostics/Api/`.

pub mod activity;
pub mod cpu_usage;
pub mod dns;
pub mod dns_diagnostics;
pub mod firewall;
pub mod interface;
pub mod jobs;
pub mod log;
pub mod lvtemplate;
pub mod netflow;
pub mod networkinsight;
pub mod packet_capture;
pub mod ping;
pub mod portprobe;
pub mod system;
pub mod systemhealth;
pub mod traceroute;
pub mod traffic;

use crate::mvc::router::Endpoints;

pub fn routes(api: &mut Endpoints) {
    cpu_usage::routes(api);
    dns::routes(api);
    firewall::routes(api);
    lvtemplate::routes(api);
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
        ("get_interface_names", interface::get_interface_names),
        ("get_arp", interface::get_arp),
        ("search_arp", interface::search_arp),
        ("flush_arp", interface::flush_arp),
        ("get_ndp", interface::get_ndp),
        ("search_ndp", interface::search_ndp),
        (
            "get_protocol_statistics",
            interface::get_protocol_statistics,
        ),
        (
            "get_interface_statistics",
            interface::get_interface_statistics,
        ),
        ("get_interface_config", interface::get_interface_config),
        ("get_socket_statistics", interface::get_socket_statistics),
        ("get_memory_statistics", interface::get_memory_statistics),
        ("get_bpf_statistics", interface::get_bpf_statistics),
        ("get_netisr_statistics", interface::get_netisr_statistics),
    ] {
        api.route("diagnostics", "interface", action, handler);
    }
    api.route_prefix("diagnostics", "log", log::call);
    system::routes(api);
    dns_diagnostics::routes(api);
    portprobe::routes(api);
    traceroute::routes(api);
    ping::routes(api);
    packet_capture::routes(api);
    traffic::routes(api);
    systemhealth::routes(api);
    netflow::routes(api);
    networkinsight::routes(api);
}
