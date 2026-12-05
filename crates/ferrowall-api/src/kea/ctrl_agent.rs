//! `Kea/Api/CtrlAgentController.php`: the Control Agent's settings; `get` keeps `general`.

use super::kept;
use crate::base::api_mutable_model_controller_base::ModelController;
use crate::mvc::router::{Call, Endpoints, Reply};

const CTRL_AGENT: ModelController = ModelController {
    class: r"OPNsense\Kea\KeaCtrlAgent",
    name: "ctrlagent",
    save_requires_admin: false,
};

pub(super) fn routes(api: &mut Endpoints) {
    api.route("kea", "ctrl_agent", "get", |call| Box::pin(get(call)));
    api.route("kea", "ctrl_agent", "set", |call| {
        Box::pin(CTRL_AGENT.set(call))
    });
}

async fn get(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        let answer = CTRL_AGENT.get_action(state, call)?;
        Ok(kept(answer, CTRL_AGENT.name, &["general"]))
    })
    .await
}
