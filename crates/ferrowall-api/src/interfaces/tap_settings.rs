//! `controllers/OPNsense/Interfaces/Api/TapSettingsController.php`: TAP devices, the base's
//! actions, and `reconfigure`: `interface tap configure`'s answer in lower case.

use ferrowall_model::Backend;
use hyper::Method;
use serde_json::json;

use super::param;
use crate::base::api_mutable_model_controller_base::ModelController;
use crate::mvc::router::Endpoints;

const MODEL: ModelController = ModelController {
    class: r"OPNsense\Interfaces\Tap",
    name: "tap",
    save_requires_admin: false,
};

pub(super) fn routes(api: &mut Endpoints) {
    // ApiMutableModelControllerBase's getAction() and setAction().
    api.route("interfaces", "tap_settings", "get", |call| {
        Box::pin(MODEL.get(call))
    });
    api.route("interfaces", "tap_settings", "set", |call| {
        Box::pin(MODEL.set(call))
    });
    api.route("interfaces", "tap_settings", "search_item", |call| {
        Box::pin(MODEL.search_base(call, "tap", None, Some("description")))
    });
    api.route("interfaces", "tap_settings", "get_item", |call| {
        let uuid = param(&call, 0);
        Box::pin(MODEL.get_base(call, "tap", "tap", uuid))
    });
    api.route("interfaces", "tap_settings", "add_item", |call| {
        Box::pin(MODEL.add_base(call, "tap", "tap"))
    });
    api.route("interfaces", "tap_settings", "set_item", |call| {
        let uuid = param(&call, 0);
        Box::pin(MODEL.set_base(call, "tap", "tap", uuid))
    });
    api.route("interfaces", "tap_settings", "del_item", |call| {
        let uuid = param(&call, 0).unwrap_or_default();
        Box::pin(MODEL.del_base(call, "tap", uuid))
    });
    api.route("interfaces", "tap_settings", "reconfigure", |call| {
        Box::pin(ModelController::run(call, |state, call| {
            if call.method != Method::POST {
                return Ok(json!({ "status": "failed" }));
            }
            let answer = state
                .configd
                .configd_run("interface tap configure")
                .unwrap_or_default();
            crate::base::api_controller_base::run_interface_registration(state);
            Ok(json!({ "status": answer.trim().to_lowercase() }))
        }))
    });
}
