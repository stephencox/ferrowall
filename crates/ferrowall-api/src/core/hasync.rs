//! `controllers/OPNsense/Core/Api/HasyncController.php`: the base's `get` and `set` over
//! `OPNsense\Core\Hasync`, and `reconfigure` (`interface pfsync configure`).

use std::future::Future;
use std::pin::Pin;

use hyper::{Method, StatusCode};
use serde_json::json;

use crate::base::api_mutable_model_controller_base::ModelController;
use crate::mvc::router::{Call, Endpoints, Reply};

const HASYNC: ModelController = ModelController {
    class: r"OPNsense\Core\Hasync",
    name: "hasync",
    save_requires_admin: false,
};

pub fn routes(api: &mut Endpoints) {
    api.route("core", "hasync", "get", |call| Box::pin(HASYNC.get(call)));
    api.route("core", "hasync", "set", |call| Box::pin(HASYNC.set(call)));
    api.route("core", "hasync", "reconfigure", reconfigure);
}

/// `reconfigureAction()`: on a POST, configd's answer lowercased as the status.
fn reconfigure(call: Call) -> Pin<Box<dyn Future<Output = Reply> + Send>> {
    Box::pin(async move {
        let mut status = "failed".to_string();
        if call.method == Method::POST {
            status = call
                .state
                .configd
                .run_async("interface pfsync configure")
                .await
                .unwrap_or_default()
                .trim()
                .to_lowercase();
        }
        Reply::Json(StatusCode::OK, json!({ "status": status }))
    })
}
