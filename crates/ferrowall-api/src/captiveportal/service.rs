//! `CaptivePortal/Api/ServiceController.php`: the service base over `captiveportal`
//! (enabled while any zone is, the `OPNsense/Captiveportal` template, the firewall reloaded
//! after), its reconfigure preceded by the IPFW template and `ipfw reload`, which stops it
//! when that doesn't answer OK.

use hyper::{Method, StatusCode};
use serde_json::json;

use crate::base::api_mutable_model_controller_base::with_context;
use crate::base::api_mutable_service_controller_base::{Enabled, MutableServiceController};
use crate::mvc::router::{Call, Endpoints, Reply};
use crate::AppState;

use super::ZONES;

/// `serviceEnabled()`: the model's `isEnabled()`, any zone enabled.
fn enabled(state: &AppState, call: &Call) -> Result<bool, ferrowall_model::Error> {
    let doc = ferrowall_model::Config::open(&state.config_path)?.document;
    with_context(state, &doc, &call.catalog, |ctx| {
        let model = ZONES.load(state, ctx)?;
        Ok(ferrowall_model::captiveportal::is_enabled(&model))
    })
}

const SERVICE: MutableServiceController = MutableServiceController {
    service: "captiveportal",
    model: ZONES,
    enabled: Enabled::Own(enabled),
    template: Some("OPNsense/Captiveportal"),
    force_restart: false,
    interface_registration: false,
    firewall_reload: true,
};

pub(super) fn routes(api: &mut Endpoints) {
    api.route("captiveportal", "service", "start", |call| {
        Box::pin(SERVICE.start(call))
    });
    api.route("captiveportal", "service", "stop", |call| {
        Box::pin(SERVICE.stop(call))
    });
    api.route("captiveportal", "service", "restart", |call| {
        Box::pin(SERVICE.restart(call))
    });
    api.route("captiveportal", "service", "status", |call| {
        Box::pin(SERVICE.status(call))
    });
    api.route("captiveportal", "service", "reconfigure", |call| {
        Box::pin(reconfigure(call))
    });
}

async fn reconfigure(call: Call) -> Reply {
    if call.method != Method::POST {
        return Reply::Json(StatusCode::OK, json!({"status": "failed"}));
    }
    let state = std::sync::Arc::clone(&call.state);
    let ipfw = tokio::task::spawn_blocking(move || {
        state.configd.php_answer("template reload OPNsense/IPFW");
        state.configd.php_answer("ipfw reload")
    })
    .await
    .unwrap_or_default();
    let ipfw = ipfw.trim();
    if ipfw != "OK" {
        return Reply::Json(
            StatusCode::OK,
            json!({"status": format!("error reloading ipfw ({ipfw})")}),
        );
    }
    SERVICE.reconfigure(call).await
}
