//! `Kea/Api/Dhcpv4Controller.php`: the shared subnet actions over KeaDhcpv4, and `set`,
//! whose model-wide `setNodes()` first autocollects the subnets' options from configd's
//! `interface list ifconfig`.

use hyper::Method;
use serde_json::Value;

use super::subnets::{dispatch, not_found, Family};
use crate::mvc::router::{Call, Endpoints, Reply};

pub(super) fn routes(api: &mut Endpoints) {
    api.route_prefix("kea", "dhcpv4", |call| Box::pin(call_action(call)));
}

async fn call_action(call: Call) -> Reply {
    if call.route.action.eq_ignore_ascii_case("setAction") {
        return set(call).await;
    }
    dispatch(call, Family::V4).await.unwrap_or_else(not_found)
}

/// `setAction()`: KeaDhcpv4's `setNodes()` asks configd for the interfaces (decoded, else
/// none) and fills each autocollecting subnet's options before the posted values.
async fn set(call: Call) -> Reply {
    Family::V4
        .controller()
        .edit(call, |edit| {
            if edit.call.method == Method::POST && edit.call.post.get("dhcpv4").is_some() {
                let answer = edit
                    .ctx
                    .backend
                    .configd_run("interface list ifconfig")
                    .unwrap_or_default();
                let ifconfig: Value = serde_json::from_str(&answer).unwrap_or(Value::Null);
                ferrowall_model::kea::autocollect(&mut edit.model, &ifconfig, edit.ctx.document);
            }
            edit.set_action()
        })
        .await
}
