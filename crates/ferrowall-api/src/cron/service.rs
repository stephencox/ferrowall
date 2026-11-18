//! `controllers/OPNsense/Cron/Api/ServiceController.php`.

use std::future::Future;
use std::pin::Pin;

use hyper::{Method, StatusCode};
use serde_json::json;

use crate::mvc::router::{Call, Endpoints, Reply};

pub fn routes(api: &mut Endpoints) {
    api.route("cron", "service", "reconfigure", reconfigure);
}

/// `reconfigureAction()`: on a POST, `cron restart`, whose answer PHP doesn't read.
fn reconfigure(call: Call) -> Pin<Box<dyn Future<Output = Reply> + Send>> {
    Box::pin(async move {
        if call.method != Method::POST {
            return Reply::Json(StatusCode::OK, json!({"status": "failed"}));
        }
        let _ = call.state.configd.run_async("cron restart").await;
        Reply::Json(StatusCode::OK, json!({"status": "ok"}))
    })
}
