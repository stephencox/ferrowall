//! `controllers/OPNsense/Diagnostics/Api/CpuUsageController.php` (26.7.10): the CPU's model
//! and counts (configd's sysctl values) and its usage as server-sent events (`system cpu
//! stream`), for the dashboard's CPU widget.

use std::time::Duration;

use serde_json::{json, Value};

use crate::backend::configdp;
use crate::base::api_mutable_model_controller_base::{ModelController, Outcome};
use crate::mvc::router::{Call, Endpoints, Reply};
use crate::{php, AppState};
use ferrowall_model::Backend;

pub(super) fn routes(api: &mut Endpoints) {
    api.route("diagnostics", "cpu_usage", "get_c_p_u_type", |call| {
        Box::pin(ModelController::run(call, get_cpu_type))
    });
    api.route("diagnostics", "cpu_usage", "stream", |call| {
        Box::pin(async move { stream(call) })
    });
}

/// `getCPUTypeAction()`: `%s (%s cores, %s threads)` of `hw.model`, `kern.smp.cores` and
/// `kern.smp.cpus`; a value configd didn't give is PHP's null (a warning), printed empty.
fn get_cpu_type(state: &AppState, call: &Call) -> Outcome {
    let answer = state
        .configd
        .configd_run("system sysctl values hw.model,kern.smp.cpus,kern.smp.cores")
        .unwrap_or_default();
    let sysctls: Value = serde_json::from_str(&answer).unwrap_or(Value::Null);
    let value = |name: &str| sysctls.get(name).map(php::string).unwrap_or_default();
    let (model, cores, cpus) = (
        value("hw.model"),
        value("kern.smp.cores"),
        value("kern.smp.cpus"),
    );
    Ok(json!([ferrowall_model::sprintf(
        call.catalog.gettext("%s (%s cores, %s threads)"),
        &[&model, &cores, &cpus],
    )]))
}

/// `streamAction()`: `system cpu stream 1` as server-sent events, configd given
/// `configdStream()`'s default two seconds to answer each poll.
fn stream(call: Call) -> Reply {
    let headers = vec![
        // PHP adds its default charset to a text/* type.
        ("content-type", "text/event-stream;charset=UTF-8".into()),
        ("cache-control", "no-cache".into()),
    ];
    let escape = call.api_key.is_none();
    let event = configdp("system cpu stream", &["1"]);
    crate::mvc::stream::configd_stream(&call, &event, Duration::from_secs(2), escape, headers)
}
