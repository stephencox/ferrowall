//! `controllers/OPNsense/Interfaces/Api/GreSettingsController.php`: GRE tunnels, the GIF
//! controller over GRE's model and names.

use super::gif_settings::Tunnel;
use crate::base::api_mutable_model_controller_base::ModelController;
use crate::mvc::router::Endpoints;

const GRE: Tunnel = Tunnel {
    model: ModelController {
        class: r"OPNsense\Interfaces\Gre",
        name: "gre",
        save_requires_admin: false,
    },
    kind: "gre",
    device: "greif",
    in_use: "Cannot delete GRE. Currently in use by [%s] %s",
    in_use_title: "GRE in use",
    configure: "interface gre configure",
};

pub(super) fn routes(api: &mut Endpoints) {
    // ApiMutableModelControllerBase's getAction() and setAction().
    api.route("interfaces", "gre_settings", "get", |call| {
        Box::pin(GRE.model.get(call))
    });
    api.route("interfaces", "gre_settings", "set", |call| {
        Box::pin(GRE.model.set(call))
    });
    api.route("interfaces", "gre_settings", "search_item", |call| {
        GRE.search(call)
    });
    api.route("interfaces", "gre_settings", "get_item", |call| {
        GRE.get(call)
    });
    api.route("interfaces", "gre_settings", "add_item", |call| {
        GRE.add(call)
    });
    api.route("interfaces", "gre_settings", "set_item", |call| {
        GRE.set(call)
    });
    api.route("interfaces", "gre_settings", "del_item", |call| {
        GRE.del(call)
    });
    api.route("interfaces", "gre_settings", "get_if_options", |call| {
        GRE.if_options(call)
    });
    api.route("interfaces", "gre_settings", "reconfigure", |call| {
        GRE.reconfigure(call)
    });
}
