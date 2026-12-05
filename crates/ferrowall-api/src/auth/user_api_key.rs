//! `controllers/OPNsense/Auth/Api/UserApiKeyController.php`: every user's API keys as a grid
//! over the in-memory `ApiKey` model (`ferrowall_model::api_key`): searched, read, a key's
//! description set, a key deleted. Keys are made by the user controller's `add_api_key`.

use crate::base::api_mutable_model_controller_base::ModelController;
use crate::mvc::router::Endpoints;

const API_KEY: ModelController = ModelController {
    class: ferrowall_model::api_key::CLASS,
    name: "apikey",
    save_requires_admin: false,
};

pub fn routes(api: &mut Endpoints) {
    api.route("auth", "user_api_key", "search", |call| {
        Box::pin(API_KEY.search_base(call, "apikey", None, None))
    });
    api.route("auth", "user_api_key", "get", |call| {
        let uuid = call.route.params.first().cloned();
        Box::pin(API_KEY.get_base(call, "apikey", "apikey", uuid))
    });
    api.route("auth", "user_api_key", "set", |call| {
        let uuid = call.route.params.first().cloned();
        Box::pin(API_KEY.set_base(call, "apikey", "apikey", uuid))
    });
    api.route("auth", "user_api_key", "del", |call| {
        let uuid = call.route.params.first().cloned().unwrap_or_default();
        Box::pin(API_KEY.del_base(call, "apikey", uuid))
    });
}
