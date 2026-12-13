//! `controllers/OPNsense/Diagnostics/Api/TrafficController.php`: Reporting › Traffic's
//! interface counters (`interface show traffic`), the same as server-sent events
//! (`interface stream traffic`), and the top hosts per interface (`interface show top`,
//! iftop by device, mapped back to the interfaces' names).

use std::time::Duration;

use ferrowall_model::Backend;
use serde_json::{Map, Value};

use crate::backend::configdp;
use crate::base::api_mutable_model_controller_base::{ModelController, Outcome};
use crate::diagnostics::firewall::{decoded, or_nothing};
use crate::mvc::router::{Call, Endpoints, Reply};
use crate::{php, AppState};

pub(super) fn routes(api: &mut Endpoints) {
    api.route("diagnostics", "traffic", "interface", |call| {
        Box::pin(async move { or_nothing(ModelController::run(call, interface).await) })
    });
    api.route("diagnostics", "traffic", "stream", |call| {
        Box::pin(async move { stream(call) })
    });
    api.route("diagnostics", "traffic", "top", |call| {
        Box::pin(ModelController::run(call, top))
    });
}

/// `InterfaceAction()`: configd's statistics as `json_decode()` leaves them.
fn interface(state: &AppState, _call: &Call) -> Outcome {
    let answer = state
        .configd
        .configd_run("interface show traffic")
        .unwrap_or_default();
    Ok(decoded(&answer))
}

/// `streamAction($poll_interval = 1)`: the statistics every `poll_interval` seconds as
/// server-sent events, configd given one second more than that to answer. PHP adds 1 to the
/// path's value as it is, so one that isn't a number is a TypeError.
fn stream(call: Call) -> Reply {
    let poll = call
        .route
        .params
        .first()
        .cloned()
        .unwrap_or_else(|| "1".into());
    let Some(seconds) = leading_number(&poll) else {
        return Reply::Error(
            hyper::StatusCode::INTERNAL_SERVER_ERROR,
            serde_json::json!({ "errorMessage": "Unexpected error, check log for details" }),
        );
    };
    let headers = vec![
        // PHP adds its default charset to a text/* type.
        ("content-type", "text/event-stream;charset=UTF-8".into()),
        ("cache-control", "no-cache".into()),
    ];
    let timeout = Duration::from_secs_f64((seconds + 1.0).max(0.0));
    let escape = call.api_key.is_none();
    let event = configdp("interface stream traffic", &[&poll]);
    crate::mvc::stream::configd_stream(&call, &event, timeout, escape, headers)
}

/// The number PHP 8's arithmetic reads from `text`: a numeric string, or one that starts
/// numeric (its warning aside); `None` where PHP throws a TypeError.
fn leading_number(text: &str) -> Option<f64> {
    let pattern =
        regex::Regex::new(r"^[ \t\n\r\v\f]*[+-]?([0-9]+(\.[0-9]*)?|\.[0-9]+)([eE][+-]?[0-9]+)?")
            .ok()?;
    pattern
        .find(text)
        .and_then(|found| found.as_str().trim_start().parse().ok())
}

/// `TopAction($interfaces)`: iftop's top hosts on each named interface that is configured
/// with a device and enabled, keyed by the interface's name again.
fn top(state: &AppState, call: &Call) -> Outcome {
    let names = call.route.params.first().cloned().unwrap_or_default();
    let doc = ferrowall_model::Config::open(&state.config_path)?.document;
    let mut devices: Vec<String> = Vec::new();
    let mut names_by_device: Map<String, Value> = Map::new();
    for name in names.split(',') {
        let Some(node) = doc
            .root
            .child("interfaces")
            .and_then(|interfaces| interfaces.child(name))
        else {
            continue;
        };
        let text = |field: &str| {
            node.child(field)
                .map(ferrowall_model::Element::text)
                .unwrap_or_default()
        };
        let device = text("if");
        if php::empty_text(&device) || php::empty_text(&text("enable")) {
            continue;
        }
        devices.push(device.clone());
        names_by_device.insert(device, Value::String(name.to_string()));
    }
    let mut response = Map::new();
    if !devices.is_empty() {
        let answer = call
            .configd()
            .configd_run(&configdp("interface show top", &[&devices.join(",")]))
            .unwrap_or_default();
        if let Value::Object(data) = decoded(&answer) {
            for (device, content) in data {
                if let Some(Value::String(name)) = names_by_device.get(&device) {
                    response.insert(name.clone(), content);
                }
            }
        }
    }
    Ok(php::array(response))
}
