//! VPN pages ported from the PHP GUI. See `areas/mod.rs` for the contract:
//! return `Some(response)` for an action this area owns, `None` otherwise.
//!
//! Owned: every action of `/api/openvpn/*`, `/api/ipsec/*` and
//! `/api/wireguard/*` that the 26.7 controllers define (`/api/ipsec/tunnel/*`,
//! the legacy tunnel overview, in `tunnel.rs`), plus the
//! `/api/diagnostics/log/core/{openvpn,ipsec,wireguard}` log pages.

use axum::response::Response;

use super::Request;
use crate::App;

mod checks;
mod export;
mod ipsec;
mod logs;
mod meta;
mod mvc;
mod openvpn;
mod ossl;
mod php;
mod tunnel;
mod wireguard;

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    match request.module {
        "openvpn" => openvpn::answer(app, request).await,
        "ipsec" if request.controller == "tunnel" => tunnel::answer(app, request).await,
        "ipsec" => ipsec::answer(app, request).await,
        "wireguard" => wireguard::answer(app, request).await,
        "diagnostics" if request.controller == "log" => logs::answer(app, request).await,
        _ => None,
    }
}

#[cfg(test)]
mod tests;
