//! `controllers/OPNsense/Interfaces/Api/LoopbackSettingsController.php`: Loopback devices, the base's
//! actions, and `reconfigure`: `interface loopback configure`'s answer in lower case.

use ferrowall_model::Backend;
use hyper::Method;
use serde_json::json;

use super::param;
use crate::base::api_mutable_model_controller_base::ModelController;
use crate::mvc::router::Endpoints;

const MODEL: ModelController = ModelController {
    class: r"OPNsense\Interfaces\Loopback",
    name: "loopback",
    save_requires_admin: false,
};

pub(super) fn routes(api: &mut Endpoints) {
    // ApiMutableModelControllerBase's getAction() and setAction().
    api.route("interfaces", "loopback_settings", "get", |call| {
        Box::pin(MODEL.get(call))
    });
    api.route("interfaces", "loopback_settings", "set", |call| {
        Box::pin(MODEL.set(call))
    });
    api.route("interfaces", "loopback_settings", "search_item", |call| {
        Box::pin(MODEL.search_base(call, "loopback", None, Some("description")))
    });
    api.route("interfaces", "loopback_settings", "get_item", |call| {
        let uuid = param(&call, 0);
        Box::pin(MODEL.get_base(call, "loopback", "loopback", uuid))
    });
    api.route("interfaces", "loopback_settings", "add_item", |call| {
        Box::pin(MODEL.add_base(call, "loopback", "loopback"))
    });
    api.route("interfaces", "loopback_settings", "set_item", |call| {
        let uuid = param(&call, 0);
        Box::pin(MODEL.set_base(call, "loopback", "loopback", uuid))
    });
    api.route("interfaces", "loopback_settings", "del_item", |call| {
        let uuid = param(&call, 0).unwrap_or_default();
        Box::pin(MODEL.del_base(call, "loopback", uuid))
    });
    api.route("interfaces", "loopback_settings", "reconfigure", |call| {
        Box::pin(ModelController::run(call, |state, call| {
            if call.method != Method::POST {
                return Ok(json!({ "status": "failed" }));
            }
            let answer = state
                .configd
                .configd_run("interface loopback configure")
                .unwrap_or_default();
            crate::base::api_controller_base::run_interface_registration(state);
            Ok(json!({ "status": answer.trim().to_lowercase() }))
        }))
    });
}
