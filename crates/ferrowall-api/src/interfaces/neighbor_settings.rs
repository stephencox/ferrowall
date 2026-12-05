//! `controllers/OPNsense/Interfaces/Api/NeighborSettingsController.php`: Neighbors: Static
//! Assignments, the base's actions (searched by `vxlanid`, which neighbors don't have, as the
//! PHP copied it), and `reconfigure`.

use ferrowall_model::Backend;
use hyper::Method;
use serde_json::json;

use super::param;
use crate::base::api_mutable_model_controller_base::ModelController;
use crate::mvc::router::Endpoints;

const NEIGHBOR: ModelController = ModelController {
    class: r"OPNsense\Interfaces\Neighbor",
    name: "neighbor",
    save_requires_admin: false,
};

pub(super) fn routes(api: &mut Endpoints) {
    // ApiMutableModelControllerBase's getAction() and setAction().
    api.route("interfaces", "neighbor_settings", "get", |call| {
        Box::pin(NEIGHBOR.get(call))
    });
    api.route("interfaces", "neighbor_settings", "set", |call| {
        Box::pin(NEIGHBOR.set(call))
    });
    api.route("interfaces", "neighbor_settings", "search_item", |call| {
        Box::pin(NEIGHBOR.search_base(call, "neighbor", None, Some("vxlanid")))
    });
    api.route("interfaces", "neighbor_settings", "get_item", |call| {
        let uuid = param(&call, 0);
        Box::pin(NEIGHBOR.get_base(call, "neighbor", "neighbor", uuid))
    });
    api.route("interfaces", "neighbor_settings", "add_item", |call| {
        Box::pin(NEIGHBOR.add_base(call, "neighbor", "neighbor"))
    });
    api.route("interfaces", "neighbor_settings", "set_item", |call| {
        let uuid = param(&call, 0);
        Box::pin(NEIGHBOR.set_base(call, "neighbor", "neighbor", uuid))
    });
    api.route("interfaces", "neighbor_settings", "del_item", |call| {
        let uuid = param(&call, 0).unwrap_or_default();
        Box::pin(NEIGHBOR.del_base(call, "neighbor", uuid))
    });
    api.route("interfaces", "neighbor_settings", "reconfigure", |call| {
        Box::pin(ModelController::run(call, |state, call| {
            if call.method != Method::POST {
                return Ok(json!({ "status": "failed" }));
            }
            let answer = state
                .configd
                .configd_run("interface neighbor configure")
                .unwrap_or_default();
            Ok(json!({ "status": answer.trim().to_lowercase() }))
        }))
    });
}
