//! `controllers/OPNsense/Diagnostics/Api/SystemhealthController.php`: Reporting › Health.
//! The base's `get` and `set` over `OPNsense\Diagnostics\SystemHealth` (collecting on or
//! off), `reconfigure` (the monitor and cron), and the RRD reports: listed (`health list`,
//! listReports.py), one report's archive (`health fetch`, fetchData.py) with its titles and
//! axes, exported as CSV, and flushed (`health flush`).

use hyper::Method;
use serde_json::{json, Map, Value};

use crate::backend::{configdp, RequestConfigd};
use crate::base::api_mutable_model_controller_base::{Failure, ModelController, Outcome};
use crate::diagnostics::firewall::{decoded, or_nothing};
use crate::mvc::router::{Call, Endpoints, Reply};
use crate::{php, AppState};
use ferrowall_model::{compare_keys, strnatcasecmp};

const SYSTEM_HEALTH: ModelController = ModelController {
    class: r"OPNsense\Diagnostics\SystemHealth",
    name: "systemhealth",
    save_requires_admin: false,
};

/// The metadata `getSystemHealthAction()` copies from the report's listing.
const METADATA: [&str; 7] = [
    "axis_formats",
    "axis_labels",
    "field_axes",
    "field_scales",
    "field_units",
    "tooltip_formats",
    "y-axis_label",
];

pub(super) fn routes(api: &mut Endpoints) {
    api.route("diagnostics", "systemhealth", "get", |call| {
        Box::pin(SYSTEM_HEALTH.get(call))
    });
    api.route("diagnostics", "systemhealth", "set", |call| {
        Box::pin(SYSTEM_HEALTH.set(call))
    });
    api.route("diagnostics", "systemhealth", "reconfigure", |call| {
        Box::pin(ModelController::run(call, reconfigure))
    });
    api.route("diagnostics", "systemhealth", "del_rrd", |call| {
        Box::pin(ModelController::run(call, del_rrd))
    });
    api.route("diagnostics", "systemhealth", "get_rrd_list", |call| {
        Box::pin(ModelController::run(call, get_rrd_list))
    });
    api.route("diagnostics", "systemhealth", "get_system_health", |call| {
        Box::pin(ModelController::run(call, |_, call| {
            let (rrd, detail) = rrd_and_detail(call);
            Ok(system_health(&call.configd(), &rrd, &detail))
        }))
    });
    api.route("diagnostics", "systemhealth", "get_interfaces", |call| {
        Box::pin(ModelController::run(call, |state, _| {
            Ok(php::array(interfaces(state)?))
        }))
    });
    api.route("diagnostics", "systemhealth", "export_as_csv", |call| {
        Box::pin(export_as_csv(call))
    });
}

/// The action's `$rrd` and `$detail` from the path, `''` and `-1` when not given.
fn rrd_and_detail(call: &Call) -> (String, String) {
    let params = &call.route.params;
    (
        params.first().cloned().unwrap_or_default(),
        params.get(1).cloned().unwrap_or_else(|| "-1".into()),
    )
}

/// configd's answer trimmed, as the actions compare it with `OK`.
fn trimmed(state: &AppState, event: &str) -> String {
    php::trim(&state.configd.php_answer(event)).to_string()
}

/// `reconfigureAction()`: on a POST, the monitor reconfigured and cron restarted (the
/// graphs are collected by a cron job), each answering `OK` or the action stops there.
fn reconfigure(state: &AppState, call: &Call) -> Outcome {
    if call.method != Method::POST {
        return Ok(json!({"status": "failed"}));
    }
    if trimmed(state, "interface monitor configure") != "OK" {
        return Ok(json!({"status": "error reconfiguring monitor"}));
    }
    let response = trimmed(state, "service restart cron");
    if response != "OK" {
        return Ok(json!({"status": "error restarting cron"}));
    }
    Ok(json!({ "status": response }))
}

/// `delRRDAction($report = null)`: on a POST, the named report flushed, or every report
/// when none (or an `empty()` one) is named; anything but `OK` is a UserException.
fn del_rrd(state: &AppState, call: &Call) -> Outcome {
    if call.method != Method::POST {
        return Ok(json!({"status": "failed"}));
    }
    let report = call.route.params.first().cloned().unwrap_or_default();
    let status = if php::empty_text(&report) {
        trimmed(state, "health flush *")
    } else {
        trimmed(state, &configdp("health flush", &[&report]))
    };
    if status != "OK" {
        return Err(Failure::user(
            call.catalog.gettext("failed to flush RRD data"),
        ));
    }
    Ok(json!({ "status": status }))
}

/// `getInterfacesAction()`: each configured interface by its key, with its description (the
/// key when it has none).
fn interfaces(state: &AppState) -> Result<Map<String, Value>, Failure> {
    let doc = ferrowall_model::Config::open(&state.config_path)?.document;
    let mut map = Map::new();
    if let Some(configured) = doc.root.child("interfaces") {
        for node in configured.elements() {
            let descr = node
                .child("descr")
                .map(ferrowall_model::Element::text)
                .filter(|descr| !php::empty_text(descr))
                .unwrap_or_else(|| node.name.clone());
            map.insert(node.name.clone(), json!({ "descr": descr }));
        }
    }
    Ok(map)
}

/// `health list` as `ksort()` leaves it: listReports.py's reports by file name.
fn health_list(configd: &RequestConfigd) -> Result<Vec<(String, Value)>, Failure> {
    let mut list: Vec<(String, Value)> = match decoded(&configd.php_answer("health list")) {
        Value::Object(map) => map.into_iter().collect(),
        Value::Array(items) => items
            .into_iter()
            .enumerate()
            .map(|(index, item)| (index.to_string(), item))
            .collect(),
        // ksort() before the is_array() check: PHP 8's TypeError (upstream-php-bugs.md
        // row 120).
        _ => {
            return Err(Failure::Other(ferrowall_model::Error::Model(
                "ksort(): Argument #1 ($array) must be of type array".into(),
            )))
        }
    };
    list.sort_by(|a, b| compare_keys(&a.0, &b.0));
    Ok(list)
}

/// A listing's text field, `(string)` of what it holds.
fn text(entry: &Value, field: &str) -> String {
    php::string(entry.get(field).unwrap_or(&Value::Null))
}

/// `getRrdListAction()`: the reports' items by topic (packets and traffic by their
/// interfaces' descriptions, in natural order), the files, and the interfaces.
fn get_rrd_list(state: &AppState, call: &Call) -> Outcome {
    let list = health_list(&call.configd())?;
    let interfaces = interfaces(state)?;
    let mut files = Vec::new();
    // Each topic's items, as (item, description) pairs.
    let mut topics: Vec<(String, Vec<(String, String)>)> = Vec::new();
    for (key, details) in &list {
        files.push(json!({ "key": key, "filename": details.get("filename").cloned().unwrap_or(Value::Null) }));
        let topic = text(details, "topic");
        let item = text(details, "itemName");
        let index = match topics.iter().position(|(name, _)| *name == topic) {
            Some(index) => index,
            None => {
                topics.push((topic.clone(), Vec::new()));
                topics.len() - 1
            }
        };
        let items = &mut topics[index].1;
        if topic == "packets" || topic == "traffic" {
            let descr = interfaces
                .get(&item)
                .and_then(|interface| interface.get("descr"))
                .map_or_else(|| item.clone(), php::string);
            // `$data[$topic][$item] = $desc`: a key already there keeps its place.
            match items.iter_mut().find(|(name, _)| *name == item) {
                Some(existing) => existing.1 = descr,
                None => items.push((item, descr)),
            }
        } else {
            items.push((item, String::new()));
        }
    }
    for (topic, items) in &mut topics {
        if topic == "packets" || topic == "traffic" {
            // natcasesort(): by description, stable for equal ones.
            items.sort_by(|a, b| strnatcasecmp(&a.1, &b.1));
        }
    }
    topics.sort_by(|a, b| compare_keys(&a.0, &b.0));
    let data: Map<String, Value> = topics
        .into_iter()
        .map(|(topic, items)| {
            let names: Vec<Value> = items.into_iter().map(|(name, _)| json!(name)).collect();
            (topic, Value::Array(names))
        })
        .collect();
    Ok(json!({
        "data": php::array(data),
        "files": files,
        "interfaces": php::array(interfaces),
        "result": "ok",
    }))
}

/// `getRRDdetails($rrd)`'s data: the listing whose `itemName-topic` is `rrd`, with its file
/// name (the listing's key), or the empty details.
fn rrd_details(list: &[(String, Value)], rrd: &str) -> Value {
    for (filename, item) in list {
        if format!("{}-{}", text(item, "itemName"), text(item, "topic")) == rrd {
            let mut item = match item {
                Value::Object(map) => map.clone(),
                _ => Map::new(),
            };
            item.insert("filename".into(), json!(filename));
            return Value::Object(item);
        }
    }
    json!({
        "title": "", "y-axis_label": "", "axis_formats": [], "axis_labels": [],
        "field_axes": [], "field_scales": [], "field_units": [], "tooltip_formats": [],
        "itemName": "", "filename": "",
    })
}

/// `$response['sets'][$detail]`'s index: PHP casts a canonical integer string to an integer
/// key; any other text is a string key a list doesn't have.
fn set_index(detail: &str) -> Option<usize> {
    let canonical = detail == "0" || (!detail.starts_with('0') && !detail.is_empty());
    if canonical && detail.bytes().all(|byte| byte.is_ascii_digit()) {
        detail.parse().ok()
    } else {
        None
    }
}

/// `ucfirst()`: the first byte upper-cased when it is an ASCII letter.
fn ucfirst(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
        None => String::new(),
    }
}

/// `getSystemHealthAction($rrd, $detail)`: the report's archive `detail` as `set`, its
/// title and axes from the listing; the error set when configd has nothing.
fn system_health(configd: &RequestConfigd, rrd: &str, detail: &str) -> Value {
    // An unreadable list leaves getRRDdetails() with the empty details.
    let list = health_list(configd).unwrap_or_default();
    let details = rrd_details(&list, rrd);
    let filename = text(&details, "filename");
    let answer = decoded(&configd.php_answer(&configdp("health fetch", &[&filename])));
    let Value::Object(mut response) = answer.clone() else {
        return error_set();
    };
    if response.is_empty() {
        return error_set();
    }
    let chosen = set_index(detail).and_then(|index| {
        response
            .get("sets")
            .and_then(|sets| sets.get(index))
            .cloned()
    });
    let set = match chosen {
        Some(chosen) => {
            let records: Vec<Value> = match chosen.get("ds") {
                Some(Value::Array(records)) => records.clone(),
                Some(Value::Object(records)) => records.values().cloned().collect(),
                _ => Vec::new(),
            };
            json!({
                "count": records.len(),
                "data": records,
                "step_size": chosen.get("step_size").cloned().unwrap_or(Value::Null),
            })
        }
        None => json!({"count": 0, "data": [], "step_size": 0}),
    };
    response.insert("set".into(), set);
    response.shift_remove("sets");
    let item = ucfirst(&text(&details, "itemName"));
    let title = text(&details, "title");
    let title = if php::empty_text(&title) {
        item
    } else {
        format!("{title} | {item}")
    };
    response.insert("title".into(), json!(title));
    for field in METADATA {
        let value = details.get(field).cloned().filter(|value| !value.is_null());
        response.insert(field.into(), value.unwrap_or_else(|| json!([])));
    }
    Value::Object(response)
}

fn error_set() -> Value {
    json!({
        "set": [], "title": "error", "y-axis_label": "", "axis_formats": [],
        "axis_labels": [], "field_axes": [], "field_scales": [], "field_units": [],
        "tooltip_formats": [],
    })
}

/// `exportAsCSVAction($rrd, $detail)`'s rows: one per value of the first dataset, its time
/// (`date('c')`) and each dataset's value at the same index (empty where one is shorter,
/// as PHP reads an undefined key as null: upstream-php-bugs.md row 121).
fn csv_records(data: &[Value], zone: &jiff::tz::TimeZone) -> Vec<Vec<(String, String)>> {
    fn values(dataset: &Value) -> &[Value] {
        match dataset.get("values") {
            Some(Value::Array(values)) => values,
            _ => &[],
        }
    }
    let Some(first) = data.first() else {
        return Vec::new();
    };
    let length = values(first).len();
    (0..length)
        .map(|index| {
            let time = values(first)[index]
                .get(0)
                .map_or(0.0, |ms| php::number(Some(ms)));
            let mut row = vec![(
                "iso_time".to_string(),
                php::date_format("c", (time / 1000.0) as i64, zone),
            )];
            for dataset in data {
                let key = text(dataset, "key");
                let cell = values(dataset)
                    .get(index)
                    .and_then(|pair| pair.get(1))
                    .map_or(String::new(), cell);
                match row.iter_mut().find(|(name, _)| *name == key) {
                    Some(existing) => existing.1 = cell,
                    None => row.push((key, cell)),
                }
            }
            row
        })
        .collect()
}

/// A value as `fputcsv()` writes it: PHP's `(string)` of the number.
fn cell(value: &Value) -> String {
    match value {
        Value::Number(number) => php::string(&php::float(number.as_f64().unwrap_or(0.0))),
        other => php::string(other),
    }
}

/// `exportAsCSVAction()`: the chosen archive as CSV, nothing when it has no data.
async fn export_as_csv(call: Call) -> Reply {
    let state = std::sync::Arc::clone(&call.state);
    let configd = call.configd();
    let (rrd, detail) = rrd_and_detail(&call);
    let records = tokio::task::spawn_blocking(move || {
        let health = system_health(&configd, &rrd, &detail);
        match health.get("set").and_then(|set| set.get("data")) {
            Some(Value::Array(data)) if !data.is_empty() => csv_records(data, &state.zone),
            _ => Vec::new(),
        }
    })
    .await
    .unwrap_or_default();
    if records.is_empty() {
        return or_nothing(Reply::Json(hyper::StatusCode::OK, Value::Null));
    }
    crate::base::csv::reply(crate::base::csv::export(&records)).await
}

#[cfg(test)]
mod tests {
    use super::{csv_records, set_index};
    use serde_json::json;

    #[test]
    fn csv_pairs_values_by_index_as_php() {
        let data = [
            json!({"key": "in", "values": [[60000, 10.0], [120000, 0.5], [180000, null]]}),
            json!({"key": "out", "values": [[180000, 20.0]]}),
        ];
        let rows = csv_records(&data, &jiff::tz::TimeZone::UTC);
        let text = |row: &Vec<(String, String)>| {
            row.iter()
                .map(|(key, value)| format!("{key}={value}"))
                .collect::<Vec<_>>()
                .join(" ")
        };
        let rows: Vec<String> = rows.iter().map(text).collect();
        assert_eq!(
            rows,
            [
                "iso_time=1970-01-01T00:01:00+00:00 in=10 out=20",
                "iso_time=1970-01-01T00:02:00+00:00 in=0.5 out=",
                "iso_time=1970-01-01T00:03:00+00:00 in= out=",
            ]
        );
    }

    #[test]
    fn a_day_archive_exports_in_linear_time() {
        // The 24-hour archive's 2284 rows of nine datasets: each row reads its values in
        // place (cloning every dataset's values per row was quadratic: seconds per export).
        let values: Vec<serde_json::Value> = (0..2284)
            .map(|row| json!([row * 86_400_000_i64, 1.5]))
            .collect();
        let data: Vec<serde_json::Value> = (0..9)
            .map(|k| json!({"key": format!("ds{k}"), "values": values.clone()}))
            .collect();
        let started = std::time::Instant::now();
        let rows = csv_records(&data, &jiff::tz::TimeZone::UTC);
        assert_eq!(rows.len(), 2284);
        assert_eq!(rows[0].len(), 10);
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
    }

    #[test]
    fn a_set_is_found_by_php_integer_keys_only() {
        assert_eq!(set_index("0"), Some(0));
        assert_eq!(set_index("3"), Some(3));
        assert_eq!(set_index("-1"), None);
        assert_eq!(set_index("01"), None);
        assert_eq!(set_index("1.0"), None);
        assert_eq!(set_index(""), None);
    }
}
