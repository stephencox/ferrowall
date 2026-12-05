//! `controllers/OPNsense/Trust/Api/SettingsController.php`: the `Trust\General` model (the
//! trust store's and OpenSSL's settings), and `reconfigure`: the store configured and cron
//! restarted for the scheduled CRL fetches, neither waited for.

use std::sync::Arc;

use hyper::{Method, StatusCode};
use serde_json::json;

use crate::base::api_mutable_model_controller_base::ModelController;
use crate::mvc::router::{Call, Endpoints, Reply};

const SETTINGS: ModelController = ModelController {
    class: r"OPNsense\Trust\General",
    name: "trust",
    save_requires_admin: false,
};

pub fn routes(api: &mut Endpoints) {
    api.route("trust", "settings", "get", |call| {
        Box::pin(SETTINGS.get(call))
    });
    api.route("trust", "settings", "set", |call| {
        Box::pin(SETTINGS.set(call))
    });
    api.route("trust", "settings", "reconfigure", |call| {
        Box::pin(reconfigure(call))
    });
}

async fn reconfigure(call: Call) -> Reply {
    if call.method != Method::POST {
        return Reply::Json(StatusCode::OK, json!({"status": "failed"}));
    }
    let state = Arc::clone(&call.state);
    let _ = tokio::task::spawn_blocking(move || {
        let _ = state.configd.run_detached("system trust configure");
        // CRL fetches are scheduled.
        let _ = state.configd.run_detached("cron restart");
    })
    .await;
    Reply::Json(StatusCode::OK, json!({"status": "ok"}))
}
