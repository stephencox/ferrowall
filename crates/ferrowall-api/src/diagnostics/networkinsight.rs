//! `controllers/OPNsense/Diagnostics/Api/NetworkinsightController.php`: Reporting › Insight.
//! The aggregated flows (flowd_aggregate.py's SQLite files) as time series by measure
//! (`netflow aggregate fetch`), the top entries of an aggregator with a filter (`netflow
//! aggregate top`, ports labelled from /etc/services and /etc/protocols), the aggregators
//! (`metadata`), an export as CSV (`export`), and the interface, protocol and service names.
//! The path's values are sanitized as PHP's `SanitizeFilter` does, the request's filter not
//! (upstream-php-bugs.md row 125).

use hyper::Method;
use serde_json::{json, Map, Value};

use crate::base::api_mutable_model_controller_base::{ModelController, Outcome};
use crate::diagnostics::firewall::decoded;
use crate::mvc::response::htmlspecialchars_quotes;
use crate::mvc::router::{Call, Endpoints, Reply};
use crate::mvc::stream::Streamed;
use crate::{php, AppState};

pub(super) fn routes(api: &mut Endpoints) {
    api.route("diagnostics", "networkinsight", "timeserie", |call| {
        Box::pin(ModelController::run(call, timeserie))
    });
    api.route("diagnostics", "networkinsight", "top", |call| {
        Box::pin(ModelController::run(call, top))
    });
    api.route("diagnostics", "networkinsight", "get_metadata", |call| {
        Box::pin(ModelController::run(call, get_metadata))
    });
    api.route("diagnostics", "networkinsight", "get_interfaces", |call| {
        Box::pin(ModelController::run(call, |state, _| {
            Ok(php::array(interfaces(state)?))
        }))
    });
    api.route("diagnostics", "networkinsight", "get_protocols", |call| {
        Box::pin(ModelController::run(call, |state, _| {
            Ok(php::array(protocols(state.system.protocols())))
        }))
    });
    api.route("diagnostics", "networkinsight", "get_services", |call| {
        Box::pin(ModelController::run(call, |state, _| {
            Ok(php::array(services(state.system.services())))
        }))
    });
    api.route("diagnostics", "networkinsight", "export", |call| {
        Box::pin(export(call))
    });
}

/// The path's `index`th value, PHP's null when not given.
fn param(call: &Call, index: usize) -> Option<String> {
    call.route.params.get(index).cloned()
}

fn alnum(call: &Call, index: usize) -> String {
    php::sanitize_alnum(&param(call, index).unwrap_or_default())
}

fn int(call: &Call, index: usize) -> i64 {
    php::sanitized_int(&param(call, index).unwrap_or_default())
}

fn string(call: &Call, index: usize) -> String {
    htmlspecialchars_quotes(&param(call, index).unwrap_or_default())
}

/// `getInterfacesAction()`: each configured interface's device, named by its description
/// or, without one, its key.
fn interfaces(
    state: &AppState,
) -> Result<Map<String, Value>, crate::base::api_mutable_model_controller_base::Failure> {
    let doc = ferrowall_model::Config::open(&state.config_path)?.document;
    let mut names = Map::new();
    if let Some(configured) = doc.root.child("interfaces") {
        for node in configured.elements() {
            let text = |name: &str| {
                node.child(name)
                    .map(ferrowall_model::Element::text)
                    .unwrap_or_default()
            };
            let descr = text("descr");
            let name = if descr.is_empty() {
                node.name.clone()
            } else {
                descr
            };
            names.insert(text("if"), json!(name));
        }
    }
    Ok(names)
}

/// A line of /etc/protocols or /etc/services as `preg_split('/\s+/', $line)` splits it,
/// for a line longer than one character that isn't a comment.
fn fields(line: &str) -> Option<Vec<&str>> {
    if line.len() > 1 && !line.starts_with('#') {
        Some(line.split([' ', '\t', '\n', '\r', '\x0b', '\x0c']).fold(
            Vec::new(),
            |mut parts: Vec<&str>, part| {
                // `\s+` splits on runs: an empty part only at the very start.
                if !part.is_empty() || parts.is_empty() {
                    parts.push(part);
                }
                parts
            },
        ))
    } else {
        None
    }
}

/// `getProtocolsAction()`: each protocol's name by its number.
fn protocols(text: &str) -> Map<String, Value> {
    let mut names = Map::new();
    for parts in text.split('\n').filter_map(fields) {
        if parts.len() >= 4 {
            names.insert(parts[1].to_string(), json!(parts[0]));
        }
    }
    names
}

/// `getServicesAction()`: each port's service name, the last line naming the port winning.
fn services(text: &str) -> Map<String, Value> {
    let mut names = Map::new();
    for parts in text.split('\n').filter_map(fields) {
        if parts.len() >= 2 {
            let port = parts[1].trim().split('/').next().unwrap_or_default();
            names.insert(port.to_string(), json!(parts[0]));
        }
    }
    names
}

/// A number as PHP's arithmetic keeps it: an integer until a division doesn't come out
/// even.
#[derive(Clone, Copy)]
enum Number {
    Int(i64),
    Float(f64),
}

impl Number {
    fn of(value: Option<&Value>) -> Number {
        match value {
            Some(Value::Number(number)) => number.as_i64().map_or_else(
                || Number::Float(number.as_f64().unwrap_or(0.0)),
                Number::Int,
            ),
            other => Number::Int(php::number(other) as i64),
        }
    }

    fn float(self) -> f64 {
        match self {
            Number::Int(whole) => whole as f64,
            Number::Float(value) => value,
        }
    }

    /// PHP's `/`: an integer when both are and it divides exactly.
    fn divided(self, by: Number) -> Number {
        match (self, by) {
            (Number::Int(a), Number::Int(b)) if b != 0 && a % b == 0 => Number::Int(a / b),
            _ => Number::Float(self.float() / by.float()),
        }
    }

    fn times(self, by: i64) -> Number {
        match self {
            Number::Int(whole) => Number::Int(whole * by),
            Number::Float(value) => Number::Float(value * by as f64),
        }
    }

    fn json(self) -> Value {
        match self {
            Number::Int(whole) => json!(whole),
            Number::Float(value) => {
                serde_json::Number::from_f64(value).map_or(Value::Null, Value::Number)
            }
        }
    }
}

/// `timeserieAction($provider, $measure, $from_date, $to_date, $resolution, $field)`: for a
/// GET, every key seen in any sample, per sample (in time order) its measure (0 when the
/// sample lacks it), FlowInterfaceTotals' keys with their interface and direction.
fn timeserie(state: &AppState, call: &Call) -> Outcome {
    let provider = alnum(call, 0);
    let measure = string(call, 1);
    let (from, to, resolution) = (int(call, 2), int(call, 3), int(call, 4));
    let field = string(call, 5);
    let interfaces = interfaces(state)?;
    let mut result = Vec::new();
    if call.method != Method::GET {
        return Ok(json!(result));
    }
    let answer = state.configd.php_answer(&format!(
        "netflow aggregate fetch {provider} {from} {to} {resolution} {field}"
    ));
    // `$graph_data != null`: an empty array counts as null.
    let Value::Object(graph) = decoded(&answer) else {
        return Ok(json!(result));
    };
    let mut samples: Vec<(String, Value)> = graph.into_iter().collect();
    samples.sort_by(|a, b| ferrowall_model::compare_keys(&a.0, &b.0));
    let mut keys: Vec<String> = Vec::new();
    for (_, sample) in &samples {
        if let Value::Object(sample) = sample {
            for key in sample.keys() {
                if !keys.contains(key) {
                    keys.push(key.clone());
                }
            }
        }
    }
    let mut series: Vec<(String, Vec<Value>)> =
        keys.iter().map(|key| (key.clone(), Vec::new())).collect();
    for (time, sample) in &samples {
        for (key, values) in &mut series {
            let payload = sample
                .get(key.as_str())
                .filter(|payload| !php::empty(Some(payload)));
            let value = match payload {
                None => Number::Int(0),
                Some(payload) => {
                    let octets = Number::of(payload.get("octets"));
                    let packets = Number::of(payload.get("packets"));
                    let per = Number::of(payload.get("resolution"));
                    match measure.as_str() {
                        "octets" => octets,
                        "packets" => packets,
                        "octets_ps" => octets.divided(per),
                        "bps" => octets.divided(per).times(8),
                        "packets_ps" => packets.divided(per),
                        _ => Number::Int(0),
                    }
                }
            };
            let at = php::sanitized_int(time) * 1000;
            values.push(json!([at, value.json()]));
        }
    }
    for (key, values) in series {
        let mut record = json!({ "key": key, "values": values });
        if provider == "FlowInterfaceTotals" {
            let mut parts = key.split(',');
            let device = parts.next().unwrap_or_default();
            if let Some(name) = interfaces
                .get(device)
                .filter(|name| !php::empty(Some(name)))
            {
                record["interface"] = name.clone();
            }
            record["direction"] = json!(parts.next().unwrap_or_default());
        }
        result.push(record);
    }
    Ok(json!(result))
}

/// The request's `filter_field`/`filter_value` as `topAction()` joins them: `field=value`
/// pairs by position, a comma before each field after the first (with or without its
/// value), quoted as one parameter; `''` without both.
fn data_filter(call: &Call) -> String {
    let requested = |name: &str| {
        crate::mvc::request::parse_str(&call.query)
            .get(name)
            .cloned()
            .or_else(|| call.post.get(name).cloned())
            .map(|value| php::string(&value))
            // `!= null`: an empty value is as good as none.
            .filter(|value| !value.is_empty())
    };
    let (Some(fields), Some(values)) = (requested("filter_field"), requested("filter_value"))
    else {
        return "''".into();
    };
    let values: Vec<&str> = values.split(',').collect();
    let mut filter = String::new();
    for (index, field) in fields.split(',').enumerate() {
        if !filter.is_empty() {
            filter.push(',');
        }
        if let Some(value) = values.get(index) {
            filter.push_str(&format!("{field}={value}"));
        }
    }
    format!("'{filter}'")
}

/// `topAction($provider, $from_date, $to_date, $field, $measure, $max_hits)`: for a GET,
/// configd's top records, a port record labelled by its service (or number) and protocol,
/// with its last-seen time.
fn top(state: &AppState, call: &Call) -> Outcome {
    let provider = alnum(call, 0);
    let (from, to) = (int(call, 1), int(call, 2));
    let field = string(call, 3);
    let measure = string(call, 4);
    let max_hits = int(call, 5);
    if call.method != Method::GET {
        return Ok(json!([]));
    }
    let protocols = protocols(state.system.protocols());
    let services = services(state.system.services());
    let filter = data_filter(call);
    let answer = state.configd.php_answer(&format!(
        "netflow aggregate top {provider} {from} {to} {field} {measure} {filter} {max_hits}"
    ));
    let mut data = decoded(&answer);
    let records: Vec<&mut Value> = match &mut data {
        Value::Array(list) => list.iter_mut().collect(),
        Value::Object(map) => map.values_mut().collect(),
        _ => return Ok(json!([])),
    };
    for record in records {
        let Value::Object(record) = record else {
            continue;
        };
        let set = |name: &str| record.get(name).filter(|value| !value.is_null()).cloned();
        let Some(port) = set("dst_port").or_else(|| set("service_port")) else {
            continue;
        };
        let port = php::string(&port);
        let protocol = set("protocol")
            .and_then(|number| protocols.get(&php::string(&number)).cloned())
            .map_or(String::new(), |name| format!(" ({})", php::string(&name)));
        let label = services.get(&port).map_or(port.clone(), php::string);
        let last_seen = match record.get("last_seen") {
            Some(seen) if !php::empty(Some(seen)) => {
                php::date_format("Y-m-d H:i:s", php::number(Some(seen)) as i64, &state.zone)
            }
            _ => String::new(),
        };
        record.insert("last_seen_str".into(), json!(last_seen));
        record.insert("label".into(), json!(format!("{label}{protocol}")));
    }
    Ok(data)
}

/// `getMetadataAction()`: configd's description of the aggregators, for a GET.
fn get_metadata(state: &AppState, call: &Call) -> Outcome {
    if call.method != Method::GET {
        return Ok(json!([]));
    }
    Ok(
        match decoded(&state.configd.php_answer("netflow aggregate metadata json")) {
            Value::Object(map) if !map.is_empty() => Value::Object(map),
            Value::Array(list) if !list.is_empty() => Value::Array(list),
            _ => json!([]),
        },
    )
}

/// `exportAction($provider, $from_date, $to_date, $resolution)`: the download headers
/// always; for a GET with a provider and resolution, configd's CSV as it is (the path's
/// values unsanitized, as PHP sends them), else nothing.
async fn export(call: Call) -> Reply {
    let provider = param(&call, 0);
    let (from, to, resolution) = (param(&call, 1), param(&call, 2), param(&call, 3));
    let headers = vec![
        ("content-type", "application/octet-stream".into()),
        (
            "content-disposition",
            format!(
                "attachment; filename={}.csv",
                provider.clone().unwrap_or_default()
            ),
        ),
    ];
    let mut text = String::new();
    if call.method == Method::GET {
        if let (Some(provider), Some(resolution)) = (provider, resolution) {
            let event = format!(
                "netflow aggregate export {provider} {} {} {resolution}",
                from.unwrap_or_default(),
                to.unwrap_or_default()
            );
            let state = std::sync::Arc::clone(&call.state);
            text = tokio::task::spawn_blocking(move || state.configd.php_answer(&event))
                .await
                .unwrap_or_default();
        }
    }
    let (sender, chunks) = tokio::sync::mpsc::channel(1);
    let _ = sender.send(bytes::Bytes::from(text)).await;
    Reply::Stream(Streamed { headers, chunks })
}
