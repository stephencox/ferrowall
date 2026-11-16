//! Services pages ported from the PHP GUI. See `areas/mod.rs` for the contract:
//! return `Some(response)` for an action this area owns, `None` otherwise.
//!
//! Each module mirrors one PHP controller directory (`OPNsense/<Module>/Api`):
//! `mvc` is the model controller base, `service` the service controller base,
//! and the per-module files hold the overrides.

use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::Value;

use super::Request;
use crate::App;

mod captive;
mod checks;
mod ctl;
mod dhcrelay;
mod dnsmasq;
mod idassoc;
mod ids;
mod kea;
mod legacy;
mod logs;
mod monit;
mod mvc;
mod ntpd;
mod pcre;
mod portal_access;
pub(crate) use portal_access::{answer as portal_access_answer, Access};
mod radvd;
mod service;
mod unbound;

/// `escapeshellarg()` as `Backend::configdpRun` appends parameters.
pub fn configdp(event: &str, params: &[&str]) -> String {
    let mut out = event.to_string();
    for param in params {
        out.push_str(" '");
        out.push_str(&param.replace('\'', "'\\''"));
        out.push('\'');
    }
    out
}

/// `exportCsv()` output.
fn csv_response(body: String) -> Response {
    ([(axum::http::header::CONTENT_TYPE, "text/csv"), (axum::http::header::PRAGMA, "no-cache"), (axum::http::header::EXPIRES, "0")], body).into_response()
}

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    let action = ctl::snake(request.action);
    if request.is_get && request.controller == "settings" && action == "download_hosts" && request.module == "dnsmasq" {
        return Some(csv_response(dnsmasq::download_hosts(app)));
    }
    // PHP's router drops `_` from the module (`captive_portal` is `CaptivePortal`).
    let captive_portal = matches!(request.module, "captiveportal" | "captive_portal");
    if captive_portal && request.controller == "template" && action == "get_template" {
        return Some(captive::template_download(app, request.arg(0)).await);
    }
    // the inherited whole-model setAction of the DHCRelay and Radvd settings controllers
    for (module, rel, name) in [("dhcrelay", dhcrelay::MODEL, "dhcrelay"), ("radvd", radvd::MODEL, "radvd")] {
        if request.module == module && request.controller == "settings" && action == "set" {
            return Some(mvc::whole_set(app, rel, name, request).into_response());
        }
    }
    if request.is_get && request.module == "kea" && action == "download_reservations" {
        match request.controller {
            "dhcpv4" => return Some(csv_response(kea::download_reservations(app, kea::V4))),
            "dhcpv6" => return Some(csv_response(kea::download_reservations(app, kea::V6))),
            _ => {}
        }
    }
    let value: Option<Value> = match request.module {
        "unbound" => unbound::answer(app, request, &action).await,
        "dnsmasq" => dnsmasq::answer(app, request, &action).await,
        "kea" => kea::answer(app, request, &action).await,
        "monit" => monit::answer(app, request, &action).await,
        "ids" => ids::answer(app, request, &action).await,
        "captiveportal" | "captive_portal" => captive::answer(app, request, &action).await,
        "dhcrelay" => dhcrelay::answer(app, request, &action).await,
        "radvd" => radvd::answer(app, request, &action).await,
        "ntpd" if request.controller == "settings" => legacy::answer(app, request, &action).await,
        "opendns" => legacy::opendns(app, request, &action).await,
        "ntpd" => ntpd::answer(app, request, &action).await,
        "diagnostics" if request.controller == "log" => return logs::answer(app, request).await,
        "diagnostics" if request.controller == "interface" && action == "get_interface_names" => Some(interface_names(app)),
        _ => None,
    };
    // json_encode(): empty and 0..n-1 keyed PHP arrays are JSON lists.
    value.map(|value| Json(mvc::phpify(value)).into_response())
}

/// `Diagnostics\Api\InterfaceController::getInterfaceNamesAction` (device -> description), used by the IDS page.
fn interface_names(app: &App) -> Value {
    let mut names: Vec<(String, String)> = Vec::new();
    if let Some(list) = crate::load_config(app).ok().and_then(|doc| doc.root.child("interfaces").cloned()) {
        for node in list.element_children() {
            let device = node.child("if").map(|device| device.text()).unwrap_or_default();
            let descr = node.child("descr").map(|descr| descr.text()).filter(|descr| !descr.is_empty()).unwrap_or_else(|| node.name.to_uppercase());
            names.retain(|(key, _)| *key != device);
            names.push((device, descr));
        }
    }
    mvc::natcasesort(&mut names);
    Value::Object(names.into_iter().map(|(key, value)| (key, Value::String(value))).collect())
}

/// `status|start|stop|restart|reconfigure` of a service controller (the base class).
async fn service_action(app: &App, request: &Request<'_>, action: &str) -> Option<Value> {
    if request.controller != "service" {
        return None;
    }
    let service = service::service(request.module)?;
    Some(match action {
        "status" => service.status(app).await,
        "start" | "stop" | "restart" => service.action(app, request.is_get, action).await,
        "reconfigure" => service.reconfigure(app, request.is_get).await,
        _ => return None,
    })
}

#[cfg(test)]
mod tests;
