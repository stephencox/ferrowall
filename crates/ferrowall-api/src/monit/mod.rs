//! `controllers/OPNsense/Monit/Api`: Monit's settings (general, alerts, services, tests;
//! every save needs page-all), the service, and Monit's own status page.

mod service;
mod settings;
mod status;

use crate::base::api_mutable_model_controller_base::ModelController;
use crate::mvc::router::{Call, Endpoints};

/// `$internalModelClass` Monit, `$internalModelName` `monit`, `$internalSaveRequiresAdmin`.
const MONIT: ModelController = ModelController {
    class: ferrowall_model::monit::CLASS,
    name: "monit",
    save_requires_admin: true,
};

pub fn routes(api: &mut Endpoints) {
    settings::routes(api);
    service::routes(api);
    status::routes(api);
}

fn param(call: &Call, at: usize) -> Option<String> {
    call.route.params.get(at).cloned()
}
