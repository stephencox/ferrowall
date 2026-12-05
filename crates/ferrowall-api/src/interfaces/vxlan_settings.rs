//! `controllers/OPNsense/Interfaces/Api/VxlanSettingsController.php`: VXLAN devices, the base's
//! actions, and `reconfigure`: `interface vxlan configure`'s answer in lower case.

use ferrowall_model::Backend;
use hyper::Method;
use serde_json::json;

use super::param;
use crate::base::api_mutable_model_controller_base::ModelController;
use crate::mvc::router::Endpoints;

const MODEL: ModelController = ModelController {
    class: r"OPNsense\Interfaces\VxLan",
    name: "vxlan",
    save_requires_admin: false,
};

pub(super) fn routes(api: &mut Endpoints) {
    // ApiMutableModelControllerBase's getAction() and setAction().
    api.route("interfaces", "vxlan_settings", "get", |call| {
        Box::pin(MODEL.get(call))
    });
    api.route("interfaces", "vxlan_settings", "set", |call| {
        Box::pin(MODEL.set(call))
    });
    api.route("interfaces", "vxlan_settings", "search_item", |call| {
        Box::pin(MODEL.search_base(call, "vxlan", None, Some("vxlanid")))
    });
    api.route("interfaces", "vxlan_settings", "get_item", |call| {
        let uuid = param(&call, 0);
        Box::pin(MODEL.get_base(call, "vxlan", "vxlan", uuid))
    });
    api.route("interfaces", "vxlan_settings", "add_item", |call| {
        Box::pin(MODEL.add_base(call, "vxlan", "vxlan"))
    });
    api.route("interfaces", "vxlan_settings", "set_item", |call| {
        let uuid = param(&call, 0);
        Box::pin(MODEL.set_base(call, "vxlan", "vxlan", uuid))
    });
    api.route("interfaces", "vxlan_settings", "del_item", |call| {
        let uuid = param(&call, 0).unwrap_or_default();
        Box::pin(MODEL.del_base(call, "vxlan", uuid))
    });
    api.route("interfaces", "vxlan_settings", "reconfigure", |call| {
        Box::pin(ModelController::run(call, |state, call| {
            if call.method != Method::POST {
                return Ok(json!({ "status": "failed" }));
            }
            let answer = state
                .configd
                .configd_run("interface vxlan configure")
                .unwrap_or_default();
            crate::base::api_controller_base::run_interface_registration(state);
            Ok(json!({ "status": answer.trim().to_lowercase() }))
        }))
    });
}
