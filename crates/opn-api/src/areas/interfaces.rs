//! Interfaces pages ported from the PHP GUI. See `areas/mod.rs` for the contract:
//! return `Some(response)` for an action this area owns, `None` otherwise.
//!
//! Controllers (26.7): `Interfaces\Api\*` (devices, neighbors, VIPs,
//! settings, assignments, overview), `Hostdiscovery\Api\*`, and the
//! Diagnostics controllers behind Interfaces: Diagnostics (`Interface`,
//! `Ping`, `Traceroute`, `DnsDiagnostics`, `Portprobe`, `PacketCapture`),
//! plus the legacy `interfaces_ppps.php` and `interfaces_wireless.php` pages.

use axum::response::Response;

use super::Request;
use crate::App;

mod assign;
mod devices;
mod diag;
mod ifpage;
mod ifwireless;
mod legacy;
mod log;
mod mvc;
mod options;
mod overview;
pub(crate) mod php;
mod phpser;
mod providers;
mod tools;
mod wireless_status;
#[cfg(test)]
mod tests;

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    match (request.module, request.controller) {
        ("interfaces", "assignment") => assign::answer(app, request).await,
        ("interfaces", "ppp_settings" | "wireless_settings") => legacy::answer(app, request).await,
        ("interfaces", "legacy_interface") => ifpage::answer(app, request).await,
        ("interfaces", "overview") => overview::answer(app, request).await,
        ("interfaces", "wireless_status") => wireless_status::answer(app, request).await,
        ("interfaces", _) | ("hostdiscovery", _) => devices::answer(app, request).await,
        ("diagnostics", "interface") => diag::answer(app, request).await,
        ("diagnostics", "log") => log::answer(app, request).await,
        ("diagnostics", "ping" | "traceroute" | "dns_diagnostics" | "portprobe" | "packet_capture") => tools::answer(app, request).await,
        _ => None,
    }
}
