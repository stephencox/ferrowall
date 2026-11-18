//! `controllers/OPNsense/Syslog/Api/SettingsController.php`: the base's actions over
//! `OPNsense\Syslog\Syslog` and its remote destinations.

use std::future::Future;
use std::pin::Pin;

use crate::base::api_mutable_model_controller_base::ModelController;
use crate::mvc::router::{Call, Endpoints, Reply};

pub(super) const SYSLOG: ModelController = ModelController {
    class: r"OPNsense\Syslog\Syslog",
    name: "syslog",
};

const PATH: &str = "destinations.destination";

type Action = Pin<Box<dyn Future<Output = Reply> + Send>>;

fn param(call: &Call, at: usize) -> Option<String> {
    call.route.params.get(at).cloned()
}

pub fn routes(api: &mut Endpoints) {
    api.route("syslog", "settings", "get", |call| {
        Box::pin(SYSLOG.get(call))
    });
    api.route("syslog", "settings", "set", |call| {
        Box::pin(SYSLOG.set(call))
    });
    api.route("syslog", "settings", "search_destinations", |call| {
        Box::pin(SYSLOG.search_base(call, PATH, None, Some("description")))
    });
    api.route("syslog", "settings", "get_destination", get_destination);
    api.route("syslog", "settings", "set_destination", set_destination);
    api.route("syslog", "settings", "add_destination", |call| {
        Box::pin(SYSLOG.add_base(call, "destination", PATH))
    });
    api.route("syslog", "settings", "del_destination", del_destination);
    api.route(
        "syslog",
        "settings",
        "toggle_destination",
        toggle_destination,
    );
}

fn get_destination(call: Call) -> Action {
    let uuid = param(&call, 0);
    Box::pin(SYSLOG.get_base(call, "destination", PATH, uuid))
}

fn set_destination(call: Call) -> Action {
    let uuid = param(&call, 0);
    Box::pin(SYSLOG.set_base(call, "destination", PATH, uuid))
}

fn del_destination(call: Call) -> Action {
    let uuid = param(&call, 0).unwrap_or_default();
    Box::pin(SYSLOG.del_base(call, PATH, uuid))
}

fn toggle_destination(call: Call) -> Action {
    let (uuids, enabled) = (param(&call, 0).unwrap_or_default(), param(&call, 1));
    Box::pin(SYSLOG.toggle_base(call, PATH, uuids, enabled))
}
