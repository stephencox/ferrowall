//! `Kea/Api/DdnsController.php`: the DHCP-DDNS's settings; `get` keeps `general`.

use super::kept;
use crate::base::api_mutable_model_controller_base::ModelController;
use crate::mvc::router::{Call, Endpoints, Reply};

const DDNS: ModelController = ModelController {
    class: r"OPNsense\Kea\KeaDdns",
    name: "ddns",
    save_requires_admin: false,
};

pub(super) fn routes(api: &mut Endpoints) {
    api.route("kea", "ddns", "get", |call| Box::pin(get(call)));
    api.route("kea", "ddns", "set", |call| Box::pin(DDNS.set(call)));
}

async fn get(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        let answer = DDNS.get_action(state, call)?;
        Ok(kept(answer, DDNS.name, &["general"]))
    })
    .await
}
