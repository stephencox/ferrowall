//! `controllers/OPNsense/OpenVPN/Api/InstancesController.php`: the instances and the static
//! keys, as the base controller keeps them, and `genKey`. A key configd generates goes back
//! in the answer only: the action is `openvpn genkey '<type>'`, the type one of five.

use hyper::StatusCode;
use serde_json::{json, Value};

use super::param;
use crate::backend::configdp;
use crate::base::api_mutable_model_controller_base::{parameter, ModelController};
use crate::mvc::router::{Call, Endpoints, Reply};

const OPENVPN: ModelController = ModelController {
    class: ferrowall_model::openvpn::CLASS,
    name: "instance",
    save_requires_admin: false,
};

const INSTANCES: &str = "Instances.Instance";
const STATIC_KEYS: &str = "StaticKeys.StaticKey";

/// The key types generated verbatim for a server: a client's tls-crypt-v2 key is made from
/// the server's, which stays with the server.
const KEY_TYPES: [&str; 5] = [
    "secret",
    "auth-token",
    "tls-auth",
    "tls-crypt",
    "tls-crypt-v2-server",
];

pub(super) fn routes(api: &mut Endpoints) {
    api.route("openvpn", "instances", "search", |call| {
        Box::pin(OPENVPN.search_base(call, INSTANCES, None, None))
    });
    api.route("openvpn", "instances", "get", |call| Box::pin(get(call)));
    api.route("openvpn", "instances", "add", |call| {
        Box::pin(OPENVPN.add_base(call, "instance", INSTANCES))
    });
    api.route("openvpn", "instances", "set", |call| {
        let uuid = param(&call, 0);
        Box::pin(OPENVPN.set_base(call, "instance", INSTANCES, uuid))
    });
    api.route("openvpn", "instances", "del", |call| {
        let uuid = param(&call, 0).unwrap_or_default();
        Box::pin(OPENVPN.del_base(call, INSTANCES, uuid))
    });
    api.route("openvpn", "instances", "toggle", |call| {
        let (uuid, enabled) = (param(&call, 0).unwrap_or_default(), param(&call, 1));
        Box::pin(OPENVPN.toggle_base(call, INSTANCES, uuid, enabled))
    });
    api.route("openvpn", "instances", "search_static_key", |call| {
        Box::pin(OPENVPN.search_base(call, STATIC_KEYS, Some(&["description"]), None))
    });
    api.route("openvpn", "instances", "get_static_key", |call| {
        let uuid = param(&call, 0);
        Box::pin(OPENVPN.get_base(call, "statickey", STATIC_KEYS, uuid))
    });
    api.route("openvpn", "instances", "add_static_key", |call| {
        Box::pin(OPENVPN.add_base(call, "statickey", STATIC_KEYS))
    });
    api.route("openvpn", "instances", "set_static_key", |call| {
        let uuid = param(&call, 0);
        Box::pin(OPENVPN.set_base(call, "statickey", STATIC_KEYS, uuid))
    });
    api.route("openvpn", "instances", "del_static_key", |call| {
        let uuid = param(&call, 0).unwrap_or_default();
        Box::pin(OPENVPN.del_base(call, STATIC_KEYS, uuid))
    });
    api.route("openvpn", "instances", "gen_key", |call| {
        Box::pin(gen_key(call))
    });
}

/// `getAction($uuid)`: with `fetchmode=copy`, the copy's vpnid is null, so saving it takes
/// a new one.
async fn get(call: Call) -> Reply {
    let uuid = param(&call, 0);
    ModelController::run(call, move |state, call| {
        let mut result = OPENVPN.get_value(state, call, "instance", INSTANCES, uuid.as_deref())?;
        let copy = parameter(call, "fetchmode").map(|mode| crate::php::string(&mode));
        if copy.as_deref() == Some("copy") && !crate::php::empty(result.get("instance")) {
            result["instance"]["vpnid"] = Value::Null;
        }
        Ok(result)
    })
    .await
}

/// `genKeyAction($type = 'secret')`.
async fn gen_key(call: Call) -> Reply {
    let kind = param(&call, 0).unwrap_or_else(|| "secret".into());
    if !KEY_TYPES.contains(&kind.as_str()) {
        let message = call.catalog.gettext("unknown key type").to_string();
        return Reply::Json(
            StatusCode::OK,
            json!({"result": "failed", "message": message}),
        );
    }
    let answer = call
        .state
        .configd
        .run_async(&configdp("openvpn genkey", &[&kind]))
        .await;
    Reply::Json(
        StatusCode::OK,
        match answer {
            Ok(key) => json!({"result": "ok", "key": crate::php::trim(&key)}),
            Err(_) => json!({"result": "failed"}),
        },
    )
}
