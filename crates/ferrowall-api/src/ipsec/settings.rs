//! `controllers/OPNsense/IPsec/Api/SettingsController.php`: `get`, the base's answer cut to
//! `general` and `charon` (no key pairs or pre-shared keys), and the base's `set`.

use serde_json::json;

use super::IPSEC;
use crate::base::api_mutable_model_controller_base::ModelController;
use crate::mvc::router::Endpoints;

pub(super) fn routes(api: &mut Endpoints) {
    api.route("ipsec", "settings", "get", |call| {
        Box::pin(ModelController::run(call, |state, call| {
            let data = IPSEC.get_action(state, call)?;
            Ok(json!({ "ipsec": {
                "general": data["ipsec"]["general"],
                "charon": data["ipsec"]["charon"],
            }}))
        }))
    });
    api.route("ipsec", "settings", "set", |call| Box::pin(IPSEC.set(call)));
}
