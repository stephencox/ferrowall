//! `controllers/OPNsense/Hostdiscovery/Api/SettingsController.php`: the base's `get` and
//! `set` over `OPNsense\Hostdiscovery\Hostwatch`.

use crate::base::api_mutable_model_controller_base::ModelController;
use crate::mvc::router::Endpoints;

pub(super) const HOSTWATCH: ModelController = ModelController {
    class: r"OPNsense\Hostdiscovery\Hostwatch",
    name: "hostdiscovery",
    save_requires_admin: false,
};

pub(super) fn routes(api: &mut Endpoints) {
    api.route("hostdiscovery", "settings", "get", |call| {
        Box::pin(HOSTWATCH.get(call))
    });
    api.route("hostdiscovery", "settings", "set", |call| {
        Box::pin(HOSTWATCH.set(call))
    });
}
