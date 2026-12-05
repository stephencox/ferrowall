//! `controllers/OPNsense/Diagnostics/Api/LvtemplateController.php`: the Live View's filter
//! templates (`Diagnostics\Lvtemplate`), the base's item actions.

use crate::base::api_mutable_model_controller_base::ModelController;
use crate::mvc::router::{Call, Endpoints};

const TEMPLATE: ModelController = ModelController {
    class: r"OPNsense\Diagnostics\Lvtemplate",
    name: "lvtemplate",
    save_requires_admin: false,
};

const ITEMS: &str = "templates.template";

fn uuid(call: &Call) -> Option<String> {
    call.route.params.first().cloned()
}

pub(super) fn routes(api: &mut Endpoints) {
    // ApiMutableModelControllerBase's getAction() and setAction().
    api.route("diagnostics", "lvtemplate", "get", |call| {
        Box::pin(TEMPLATE.get(call))
    });
    api.route("diagnostics", "lvtemplate", "set", |call| {
        Box::pin(TEMPLATE.set(call))
    });
    api.route("diagnostics", "lvtemplate", "search_item", |call| {
        Box::pin(TEMPLATE.search_base(call, ITEMS, Some(&["name", "filters", "or"]), Some("name")))
    });
    api.route("diagnostics", "lvtemplate", "get_item", |call| {
        let uuid = uuid(&call);
        Box::pin(TEMPLATE.get_base(call, "template", ITEMS, uuid))
    });
    api.route("diagnostics", "lvtemplate", "add_item", |call| {
        Box::pin(TEMPLATE.add_base(call, "template", ITEMS))
    });
    api.route("diagnostics", "lvtemplate", "set_item", |call| {
        let uuid = uuid(&call);
        Box::pin(TEMPLATE.set_base(call, "template", ITEMS, uuid))
    });
    api.route("diagnostics", "lvtemplate", "del_item", |call| {
        let uuid = uuid(&call).unwrap_or_default();
        Box::pin(TEMPLATE.del_base(call, ITEMS, uuid))
    });
}
