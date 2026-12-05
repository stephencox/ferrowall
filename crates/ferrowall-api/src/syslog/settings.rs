//! `controllers/OPNsense/Syslog/Api/SettingsController.php`: the base's actions over
//! `OPNsense\Syslog\Syslog` and its remote destinations.

use std::future::Future;
use std::pin::Pin;

use crate::base::api_mutable_model_controller_base::ModelController;
use crate::mvc::router::{Call, Endpoints, Reply};

pub(super) const SYSLOG: ModelController = ModelController {
    class: r"OPNsense\Syslog\Syslog",
    name: "syslog",
    save_requires_admin: false,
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

/// `Syslog::performValidation()`'s own checks, for each destination's changed hostname,
/// transport or certificate (every one with `full`): an address in the hostname must be of
/// the transport's family, and a TLS transport needs a certificate. Each message is on the
/// field that was checked, in the model's field order.
pub(crate) fn validation(
    model: &ferrowall_model::Model,
    ctx: &ferrowall_model::fields::Context,
    full: bool,
) -> Vec<ferrowall_model::validation::Message> {
    use crate::www::legacy_util::is_ipaddr;
    let Some(destinations) = model.get_node_by_reference(PATH) else {
        return Vec::new();
    };
    let mut messages = Vec::new();
    for (uuid, destination) in destinations.items() {
        let value = |tag: &str| {
            destination
                .child(tag)
                .map(|field| field.value().to_string())
                .unwrap_or_default()
        };
        let transport = value("transport");
        let hostname = value("hostname");
        for (tag, field) in destination.items() {
            if !(full || field.is_changed()) {
                continue;
            }
            let mut add = |text: &str| {
                messages.push(ferrowall_model::validation::Message {
                    field: format!("{PATH}.{uuid}.{tag}"),
                    message: ctx.catalog.gettext(text).to_string(),
                });
            };
            let families = ["udp4", "udp6", "tcp4", "tcp6", "tls4", "tls6"];
            if (tag == "hostname" || tag == "transport") && families.contains(&transport.as_str()) {
                let wanted = &transport[3..4];
                let given = if hostname.contains(':') { "6" } else { "4" };
                if is_ipaddr(&hostname) && wanted != given {
                    add("Transport protocol does not match address in hostname");
                }
            }
            let tls = transport == "tls4" || transport == "tls6";
            if (tag == "certificate" || tag == "transport")
                && tls
                && value("certificate").is_empty()
            {
                add("A certificate is required for tls types");
            }
        }
    }
    messages
}
