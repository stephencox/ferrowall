//! `controllers/OPNsense/Wireguard/Api/ServerController.php`: the instances, as the base
//! controller keeps them, and a key pair from `wireguard gen_keypair`.

use serde_json::Value;

use super::{param, SERVER};
use crate::base::api_mutable_model_controller_base::ModelController;
use crate::mvc::router::{Call, Endpoints, Reply};
use ferrowall_model::Backend;

const SERVERS: &str = "servers.server";

pub(super) fn routes(api: &mut Endpoints) {
    // ApiMutableModelControllerBase's getAction() and setAction().
    api.route("wireguard", "server", "get", |call| {
        Box::pin(super::SERVER.get(call))
    });
    api.route("wireguard", "server", "set", |call| {
        Box::pin(super::SERVER.set(call))
    });
    api.route("wireguard", "server", "key_pair", |call| {
        Box::pin(key_pair(call))
    });
    api.route("wireguard", "server", "search_server", |call| {
        Box::pin(SERVER.search_base(call, SERVERS, None, None))
    });
    api.route("wireguard", "server", "get_server", |call| {
        let uuid = param(&call, 0);
        Box::pin(SERVER.get_base(call, "server", SERVERS, uuid))
    });
    api.route("wireguard", "server", "add_server", |call| {
        Box::pin(SERVER.add_base(call, "server", SERVERS))
    });
    api.route("wireguard", "server", "del_server", |call| {
        let uuid = param(&call, 0).unwrap_or_default();
        Box::pin(SERVER.del_base(call, SERVERS, uuid))
    });
    api.route("wireguard", "server", "set_server", |call| {
        let uuid = param(&call, 0);
        Box::pin(SERVER.set_base(call, "server", SERVERS, uuid))
    });
    api.route("wireguard", "server", "toggle_server", |call| {
        let uuid = param(&call, 0).unwrap_or_default();
        let enabled = param(&call, 1);
        Box::pin(SERVER.toggle_base(call, SERVERS, uuid, enabled))
    });
}

/// `keyPairAction()`: `json_decode()` of configd's answer, whatever the method; null when
/// it isn't JSON.
async fn key_pair(call: Call) -> Reply {
    ModelController::run(call, |state, _| {
        Ok(state
            .configd
            .configd_run("wireguard gen_keypair")
            .ok()
            .and_then(|answer| serde_json::from_str(&answer).ok())
            .unwrap_or(Value::Null))
    })
    .await
}
