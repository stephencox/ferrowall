//! `controllers/OPNsense/IPsec/Api/SadController.php`: the kernel's security associations
//! (`ipsec list sad`), each linked to its tunnel by reqid, and a delete
//! (`ipsec saddelete '<id>'`).

use ferrowall_model::Backend;
use serde_json::{json, Value};

use super::param;
use super::status::linked_records;
use crate::backend::configdp;
use crate::base::api_mutable_model_controller_base::ModelController;
use crate::mvc::router::Endpoints;

pub(super) fn routes(api: &mut Endpoints) {
    api.route("ipsec", "sad", "search", |call| {
        Box::pin(ModelController::run(call, |state, call| {
            linked_records(state, call, "ipsec list sad")
        }))
    });
    api.route("ipsec", "sad", "delete", |call| {
        Box::pin(ModelController::run(call, |state, call| {
            Ok(delete(state, call, "ipsec saddelete"))
        }))
    });
}

/// `deleteAction($id)`: on a POST, the script's JSON answer with `result` ok, else failed.
pub(super) fn delete(
    state: &crate::AppState,
    call: &crate::mvc::router::Call,
    action: &str,
) -> Value {
    if call.method == hyper::Method::POST {
        let id = param(call, 0).unwrap_or_default();
        let answer = state
            .configd
            .configd_run(&configdp(action, &[&id]))
            .unwrap_or_default();
        if let Ok(Value::Object(mut data)) = serde_json::from_str::<Value>(&answer) {
            if !data.is_empty() {
                data.insert("result".into(), json!("ok"));
                return Value::Object(data);
            }
        }
    }
    json!({ "result": "failed" })
}
