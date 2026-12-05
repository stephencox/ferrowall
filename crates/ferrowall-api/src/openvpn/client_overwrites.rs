//! `controllers/OPNsense/OpenVPN/Api/ClientOverwritesController.php`: the client specific
//! overrides, as the base controller keeps them.

use super::param;
use crate::base::api_mutable_model_controller_base::ModelController;
use crate::mvc::router::Endpoints;

const OPENVPN: ModelController = ModelController {
    class: ferrowall_model::openvpn::CLASS,
    name: "cso",
    save_requires_admin: false,
};

const OVERWRITES: &str = "Overwrites.Overwrite";

pub(super) fn routes(api: &mut Endpoints) {
    api.route("openvpn", "client_overwrites", "search", |call| {
        Box::pin(OPENVPN.search_base(call, OVERWRITES, None, None))
    });
    api.route("openvpn", "client_overwrites", "get", |call| {
        let uuid = param(&call, 0);
        Box::pin(OPENVPN.get_base(call, "cso", OVERWRITES, uuid))
    });
    api.route("openvpn", "client_overwrites", "add", |call| {
        Box::pin(OPENVPN.add_base(call, "cso", OVERWRITES))
    });
    api.route("openvpn", "client_overwrites", "set", |call| {
        let uuid = param(&call, 0);
        Box::pin(OPENVPN.set_base(call, "cso", OVERWRITES, uuid))
    });
    api.route("openvpn", "client_overwrites", "del", |call| {
        let uuid = param(&call, 0).unwrap_or_default();
        Box::pin(OPENVPN.del_base(call, OVERWRITES, uuid))
    });
    api.route("openvpn", "client_overwrites", "toggle", |call| {
        let (uuid, enabled) = (param(&call, 0).unwrap_or_default(), param(&call, 1));
        Box::pin(OPENVPN.toggle_base(call, OVERWRITES, uuid, enabled))
    });
}
