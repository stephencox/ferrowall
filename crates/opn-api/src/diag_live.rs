//! Diagnostics reads answered from configd on the running firewall.
//!
//! Ported from the OPNsense 26.7 controllers in
//! `mvc/app/controllers/OPNsense/Diagnostics/Api/`: `TrafficController`
//! (`interface`, `top`), `SystemhealthController` (`getRrdList`,
//! `getInterfaces`, `getSystemHealth`), `SystemController` (`memory`,
//! `systemResources`, `systemDisk`, `systemMbuf`, `systemSwap`),
//! `FirewallController::stats`, and `CpuUsageController::getCPUType`.
//!
//! Parameters are appended the way `Backend::configdpRun` does it: a space
//! and `escapeshellarg($param)`. Where PHP returns `null`, the body is empty,
//! because `ApiControllerBase::afterExecuteRoute` only writes arrays and
//! strings. Where PHP returns an empty array, the body is `[]`.

use std::cmp::Ordering;
use std::collections::HashMap;

use axum::extract::Query;
use axum::http::{StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use serde_json::{json, Map, Value};

use super::{configd, load_config, App, Json};

/// Answers one of the ported actions, or `None` when the path is not one of
/// them. `args` are the path segments after the action.
pub async fn answer(
    app: &App,
    is_get: bool,
    module: &str,
    controller: &str,
    action: &str,
    args: &[&str],
    uri: &Uri,
) -> Option<Response> {
    if module != "diagnostics" {
        return None;
    }
    let arg = |index: usize| args.get(index).copied();
    let response = match (controller, action) {
        ("traffic", "interface") => php_return(configd_json(app, "interface show traffic").await),
        ("traffic", "top") => reply(traffic_top(app, arg(0)?).await),
        ("systemhealth", "get_rrd_list") => reply(rrd_list(app).await),
        ("systemhealth", "get_interfaces") => reply(php_array(health_interfaces(app))),
        ("systemhealth", "get_system_health") => {
            reply(system_health(app, arg(0).unwrap_or(""), arg(1).unwrap_or("-1")).await)
        }
        ("system", "memory") => reply(memory(configd_json(app, "system show vmstat_mem").await)),
        ("system", "system_resources") => reply(system_resources(
            configd_json(app, &configdp("system sysctl values", &[RESOURCE_SYSCTLS])).await,
        )),
        ("system", "system_disk") => reply(system_disk(configd_json(app, "system diag disk").await)),
        ("system", "system_mbuf") => php_return(configd_json(app, "system show mbuf").await),
        ("system", "system_swap") => php_return(configd_json(app, "system show swapinfo").await),
        ("firewall", "stats") => {
            if !is_get {
                return Some(php_return(None));
            }
            let query = Query::<HashMap<String, String>>::try_from_uri(uri)
                .map(|query| query.0)
                .unwrap_or_default();
            reply(firewall_stats(app, &query).await)
        }
        ("cpu_usage", "get_c_p_u_type") => reply(cpu_type(
            configd_json(app, "system sysctl values hw.model,kern.smp.cpus,kern.smp.cores").await,
        )),
        _ => return None,
    };
    Some(response)
}

/// `SystemController::systemResourcesAction` sysctl names on 26.7.
const RESOURCE_SYSCTLS: &str = "hw.physmem,vm.stats.vm.v_page_count,vm.stats.vm.v_inactive_count,vm.stats.vm.v_cache_count,vm.stats.vm.v_free_count,kstat.zfs.misc.arcstats.size";

fn reply(value: Value) -> Response {
    Json(value).into_response()
}

/// What `afterExecuteRoute` sends for a controller return value: arrays as
/// JSON, strings as they are, anything else (null) as an empty body.
fn php_return(value: Option<Value>) -> Response {
    match value {
        Some(value @ (Value::Array(_) | Value::Object(_))) => reply(value),
        Some(Value::String(text)) => text.into_response(),
        _ => StatusCode::OK.into_response(),
    }
}

/// `Backend::configdpRun`: each parameter is appended as `escapeshellarg`.
fn configdp(event: &str, params: &[&str]) -> String {
    let mut out = event.to_string();
    for param in params {
        out.push(' ');
        out.push_str(&escapeshellarg(param));
    }
    out
}

fn escapeshellarg(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

/// `json_decode(configdRun(event), true)`; a failed call or a body that is
/// not JSON is PHP's `null`.
async fn configd_json(app: &App, event: &str) -> Option<Value> {
    let body = configd::run(&app.inner.configd_socket, event).await.ok()?;
    decode(&body)
}

fn decode(body: &str) -> Option<Value> {
    serde_json::from_str::<Value>(body.trim()).ok().map(php_floats)
}

/// PHP decodes `0.0` as a float and `json_encode` writes it back as `0`.
/// Integral floats below 1e17 are printed without a fraction, so they become
/// integers here too.
fn php_floats(value: Value) -> Value {
    match value {
        Value::Number(number) if !number.is_i64() && !number.is_u64() => {
            match number.as_f64() {
                Some(float) if float.fract() == 0.0 && float.abs() < 1e17 => json!(float as i64),
                _ => Value::Number(number),
            }
        }
        Value::Array(items) => Value::Array(items.into_iter().map(php_floats).collect()),
        Value::Object(map) => {
            Value::Object(map.into_iter().map(|(key, value)| (key, php_floats(value))).collect())
        }
        other => other,
    }
}

/// An associative PHP array: `[]` when empty, an object otherwise.
fn php_array(map: Map<String, Value>) -> Value {
    if map.is_empty() {
        json!([])
    } else {
        Value::Object(map)
    }
}

/// PHP `empty()` on a decoded JSON value.
fn php_empty(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => true,
        Some(Value::Bool(flag)) => !flag,
        Some(Value::Number(number)) => number.as_f64() == Some(0.0),
        Some(Value::String(text)) => text.is_empty() || text == "0",
        Some(Value::Array(items)) => items.is_empty(),
        Some(Value::Object(map)) => map.is_empty(),
    }
}

/// PHP string conversion of a scalar (`null` and `false` are empty).
fn php_string(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::Bool(true)) => "1".into(),
        _ => String::new(),
    }
}

/// PHP numeric conversion of a scalar; non-numeric text is 0.
fn php_number(value: Option<&Value>) -> f64 {
    match value {
        Some(Value::Number(number)) => number.as_f64().unwrap_or(0.0),
        Some(Value::String(text)) => text.trim().parse::<f64>().unwrap_or(0.0),
        Some(Value::Bool(true)) => 1.0,
        _ => 0.0,
    }
}

/// An array key as PHP stores it: a decimal integer string becomes an int.
fn php_key(key: &str) -> Value {
    let digits = key.strip_prefix('-').unwrap_or(key);
    let canonical = !digits.is_empty()
        && digits.bytes().all(|byte| byte.is_ascii_digit())
        && (digits == "0" || !digits.starts_with('0'))
        && key != "-0";
    match key.parse::<i64>() {
        Ok(number) if canonical => json!(number),
        _ => json!(key),
    }
}

fn ucfirst(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) if first.is_ascii() => {
            format!("{}{}", first.to_ascii_uppercase(), chars.as_str())
        }
        _ => text.to_string(),
    }
}

/// `number_format($value)`: no decimals, comma thousands separator.
fn number_format(value: f64) -> String {
    let rounded = value.round();
    let digits = format!("{:.0}", rounded.abs());
    let mut out = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            out.push(',');
        }
        out.push(digit);
    }
    if rounded < 0.0 {
        format!("-{out}")
    } else {
        out
    }
}

/// A PHP float result: integral values print as integers.
fn php_float(value: f64) -> Value {
    php_floats(json!(value))
}

struct ConfigInterface {
    key: String,
    device: String,
    descr: String,
    enabled: bool,
}

/// The children of `<interfaces>` in config.xml, in file order.
fn config_interfaces(app: &App) -> Vec<ConfigInterface> {
    let _guard = app.inner.gate.lock().expect("lock");
    let Ok(document) = load_config(app) else {
        return Vec::new();
    };
    let Some(interfaces) = document.root.child("interfaces") else {
        return Vec::new();
    };
    let text = |element: &opn_model::Element, name: &str| {
        element.child(name).map(|node| node.text()).unwrap_or_default()
    };
    interfaces
        .element_children()
        .map(|element| {
            let enable = text(element, "enable");
            ConfigInterface {
                key: element.name.clone(),
                device: text(element, "if"),
                descr: text(element, "descr"),
                enabled: !enable.is_empty() && enable != "0",
            }
        })
        .collect()
}

/// `TrafficController::topAction`: named interfaces that are enabled and have
/// a device are asked for by device and answered by name.
async fn traffic_top(app: &App, interfaces: &str) -> Value {
    let configured = config_interfaces(app);
    let mut devices = Vec::new();
    let mut names = HashMap::new();
    for name in interfaces.split(',') {
        let Some(found) = configured.iter().find(|item| item.key == name) else {
            continue;
        };
        if found.device.is_empty() || found.device == "0" || !found.enabled {
            continue;
        }
        devices.push(found.device.clone());
        names.insert(found.device.clone(), name.to_string());
    }
    let mut response = Map::new();
    if !devices.is_empty() {
        let event = configdp("interface show top", &[&devices.join(",")]);
        if let Some(Value::Object(data)) = configd_json(app, &event).await {
            for (device, content) in data {
                if let Some(name) = names.get(&device) {
                    response.insert(name.clone(), content);
                }
            }
        }
    }
    php_array(response)
}

/// `SystemhealthController::getInterfacesAction`.
fn health_interfaces(app: &App) -> Map<String, Value> {
    config_interfaces(app)
        .into_iter()
        .map(|item| {
            let descr = if item.descr.is_empty() || item.descr == "0" {
                item.key.clone()
            } else {
                item.descr
            };
            (item.key, json!({"descr": descr}))
        })
        .collect()
}

/// `SystemhealthController::getRrdListAction`. PHP 8 stops on `ksort(null)`
/// when `health list` is not JSON; this returns the empty lists instead.
async fn rrd_list(app: &App) -> Value {
    let health = configd_json(app, "health list").await;
    let interfaces = health_interfaces(app);
    let mut files = Vec::new();
    // topic -> (itemName key, description) for packets/traffic, or items.
    let mut keyed: Vec<(String, Vec<(String, String)>)> = Vec::new();
    let mut listed: Vec<(String, Vec<Value>)> = Vec::new();
    if let Some(Value::Object(list)) = &health {
        // ksort($healthList)
        let mut list: Vec<(&String, &Value)> = list.iter().collect();
        list.sort_by(|left, right| left.0.cmp(right.0));
        for (key, details) in list {
            files.push(json!({"key": php_key(key), "filename": details.get("filename").cloned().unwrap_or(Value::Null)}));
            let topic = php_string(details.get("topic"));
            let item = details.get("itemName");
            if topic == "packets" || topic == "traffic" {
                let item = php_string(item);
                let descr = interfaces
                    .get(&item)
                    .and_then(|entry| entry.get("descr"))
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .unwrap_or_else(|| item.clone());
                let index = match keyed.iter().position(|(name, _)| *name == topic) {
                    Some(index) => index,
                    None => {
                        keyed.push((topic.clone(), Vec::new()));
                        keyed.len() - 1
                    }
                };
                let entries = &mut keyed[index].1;
                match entries.iter_mut().find(|(name, _)| *name == item) {
                    Some(entry) => entry.1 = descr,
                    None => entries.push((item, descr)),
                }
            } else {
                let index = match listed.iter().position(|(name, _)| *name == topic) {
                    Some(index) => index,
                    None => {
                        listed.push((topic.clone(), Vec::new()));
                        listed.len() - 1
                    }
                };
                listed[index].1.push(item.cloned().unwrap_or(Value::Null));
            }
        }
    }
    let mut data = Map::new();
    for (topic, items) in listed {
        data.insert(topic, Value::Array(items));
    }
    for (topic, mut entries) in keyed {
        // natcasesort keeps keys and is stable; array_keys drops the labels.
        entries.sort_by(|left, right| strnatcasecmp(&left.1, &right.1));
        let keys = entries.into_iter().map(|(name, _)| php_key(&name)).collect();
        data.insert(topic, Value::Array(keys));
    }
    // ksort($result['data'])
    data.sort_keys();
    json!({
        "data": php_array(data),
        "files": files,
        "interfaces": php_array(interfaces),
        "result": "ok",
    })
}

/// `getRRDdetails`: the `health list` entry whose `itemName-topic` is `rrd`,
/// with `filename` set to its key, or PHP's empty set when none matches.
async fn rrd_details(app: &App, rrd: &str) -> Map<String, Value> {
    if let Some(Value::Object(list)) = configd_json(app, "health list").await {
        for (filename, item) in list {
            let label = format!("{}-{}", php_string(item.get("itemName")), php_string(item.get("topic")));
            if label == rrd {
                let mut item = match item {
                    Value::Object(map) => map,
                    _ => Map::new(),
                };
                item.insert("filename".into(), json!(filename));
                return item;
            }
        }
    }
    let Value::Object(empty) = json!({
        "title": "", "y-axis_label": "", "field_units": [], "itemName": "", "filename": ""
    }) else {
        return Map::new();
    };
    empty
}

/// `SystemhealthController::getSystemHealthAction`. `detail` picks one entry
/// of `sets` (0 is the finest resolution); anything else gives an empty set.
async fn system_health(app: &App, rrd: &str, detail: &str) -> Value {
    let details = rrd_details(app, rrd).await;
    let filename = php_string(details.get("filename"));
    let event = configdp("health fetch", &[&filename]);
    let response = configd_json(app, &event).await;
    let mut response = match response {
        Some(Value::Object(map)) if !map.is_empty() => map,
        _ => return json!({"set": [], "title": "error", "y-axis_label": ""}),
    };
    let mut set = json!({"count": 0, "data": [], "step_size": 0});
    let chosen = match (response.get("sets"), php_key(detail)) {
        (Some(Value::Array(sets)), Value::Number(index)) => {
            index.as_u64().and_then(|index| sets.get(usize::try_from(index).ok()?))
        }
        (Some(Value::Object(sets)), key) => sets.get(&php_string(Some(&key))),
        _ => None,
    };
    if let Some(chosen) = chosen.filter(|value| !value.is_null()) {
        let records: Vec<Value> = match chosen.get("ds") {
            Some(Value::Array(items)) => items.clone(),
            Some(Value::Object(map)) => map.values().cloned().collect(),
            _ => Vec::new(),
        };
        set = json!({
            "count": records.len(),
            "data": records,
            "step_size": chosen.get("step_size").cloned().unwrap_or(Value::Null),
        });
    }
    response.shift_remove("sets");
    response.insert("set".into(), set);
    let item = ucfirst(&php_string(details.get("itemName")));
    let title = if php_empty(details.get("title")) {
        item
    } else {
        format!("{} | {item}", php_string(details.get("title")))
    };
    response.insert("title".into(), json!(title));
    response.insert(
        "y-axis_label".into(),
        details.get("y-axis_label").cloned().unwrap_or(Value::Null),
    );
    Value::Object(response)
}

/// `SystemController::memoryAction`.
fn memory(data: Option<Value>) -> Value {
    let mut data = match data {
        Some(Value::Object(map)) if !map.is_empty() => map,
        Some(Value::Array(items)) if !items.is_empty() => return Value::Array(items),
        _ => return json!([]),
    };
    for (section, list, field, rename) in [
        ("malloc-statistics", "memory", "memory-use", true),
        ("memory-zone-statistics", "zone", "used", false),
    ] {
        let Some(Value::Object(stats)) = data.get_mut(section) else {
            continue;
        };
        if php_empty(stats.get(list)) {
            continue;
        }
        let mut used = 0.0;
        let items: Vec<&mut Value> = match stats.get_mut(list) {
            Some(Value::Array(items)) => items.iter_mut().collect(),
            Some(Value::Object(map)) => map.values_mut().collect(),
            _ => Vec::new(),
        };
        for item in items {
            if let Value::Object(item) = item {
                used += php_number(item.get(field));
                if rename {
                    let name = item.shift_remove("type").unwrap_or(Value::Null);
                    item.insert("name".into(), name);
                }
            }
        }
        stats.insert(
            "totals".into(),
            json!({"used": php_float(used), "used_fmt": format!("{} k", number_format(used))}),
        );
    }
    Value::Object(data)
}

/// `SystemController::systemResourcesAction` (26.7: no laundry count).
fn system_resources(mem: Option<Value>) -> Value {
    let get = |key: &str| mem.as_ref().and_then(|value| value.get(key));
    let page_count = php_number(get("vm.stats.vm.v_page_count"));
    if php_empty(get("vm.stats.vm.v_page_count")) || page_count == 0.0 {
        return json!({"memory": {"used": "N/A"}});
    }
    let inactive = php_number(get("vm.stats.vm.v_inactive_count"));
    let cache = php_number(get("vm.stats.vm.v_cache_count"));
    let free = php_number(get("vm.stats.vm.v_free_count"));
    let physmem = php_number(get("hw.physmem"));
    let used = ((page_count - (inactive + cache + free)) / page_count * physmem).round();
    let mut memory = Map::new();
    memory.insert("total".into(), get("hw.physmem").cloned().unwrap_or(Value::Null));
    memory.insert("total_frmt".into(), json!(sprintf_d(physmem / 1024.0 / 1024.0)));
    memory.insert("used".into(), php_float(used));
    memory.insert("used_frmt".into(), json!(sprintf_d(used / 1024.0 / 1024.0)));
    if !php_empty(get("kstat.zfs.misc.arcstats.size")) {
        let arc = php_number(get("kstat.zfs.misc.arcstats.size"));
        memory.insert("arc".into(), get("kstat.zfs.misc.arcstats.size").cloned().unwrap_or(Value::Null));
        memory.insert("arc_frmt".into(), json!(sprintf_d(arc / 1024.0 / 1024.0)));
        memory.insert(
            "arc_txt".into(),
            json!(format!("ARC size {} MB", sprintf_d(arc / 1024.0 / 1024.0))),
        );
    }
    json!({"memory": memory})
}

/// `sprintf('%d', $float)`: truncated toward zero.
fn sprintf_d(value: f64) -> String {
    format!("{}", value.trunc() as i64)
}

/// `SystemController::systemDiskAction` on 26.7: local filesystems only.
fn system_disk(info: Option<Value>) -> Value {
    let filesystems = info
        .as_ref()
        .and_then(|value| value.get("storage-system-information"))
        .filter(|value| !php_empty(Some(value)))
        .and_then(|value| value.get("filesystem"));
    let rows: Vec<&Value> = match filesystems {
        Some(Value::Array(items)) => items.iter().collect(),
        Some(Value::Object(map)) => map.values().collect(),
        _ => Vec::new(),
    };
    let mut devices = Vec::new();
    for fs in rows {
        let kind = php_string(fs.get("type")).trim().to_string();
        if !["cd9660", "msdosfs", "tmpfs", "ufs", "zfs"].contains(&kind.as_str()) {
            continue;
        }
        let field = |key: &str| fs.get(key).cloned().unwrap_or(Value::Null);
        devices.push(json!({
            "device": field("name"),
            "type": kind,
            "blocks": field("blocks"),
            "used": field("used"),
            "available": field("available"),
            "used_pct": field("used-percent"),
            "mountpoint": field("mounted-on"),
        }));
    }
    if devices.is_empty() {
        json!([])
    } else {
        json!({"devices": devices})
    }
}

/// `FirewallController::statsAction`: the last `limit` log lines (default
/// 5000) counted by `group_by` (default `interface`), top ten plus `other`.
async fn firewall_stats(app: &App, query: &HashMap<String, String>) -> Value {
    let param = |key: &str, default: &str| match query.get(key) {
        Some(value) if !value.is_empty() && value != "0" => value.clone(),
        _ => default.to_string(),
    };
    let limit = param("limit", "5000");
    let group_by = param("group_by", "interface");
    let records = configd_json(app, &configdp("filter read log", &[&limit])).await;
    let labels = if group_by == "interface" {
        let mut labels = HashMap::from([("lo0".to_string(), "loopback".to_string())]);
        for item in config_interfaces(app) {
            let label = if item.descr.is_empty() || item.descr == "0" { item.key } else { item.descr };
            labels.insert(item.device, label);
        }
        labels
    } else {
        HashMap::new()
    };
    firewall_tally(records.as_ref(), &group_by, &labels)
}

fn firewall_tally(records: Option<&Value>, group_by: &str, labels: &HashMap<String, String>) -> Value {
    if php_empty(records) {
        return json!([]);
    }
    let rows: Vec<&Value> = match records {
        Some(Value::Array(items)) => items.iter().collect(),
        Some(Value::Object(map)) => map.values().collect(),
        _ => Vec::new(),
    };
    let total = rows.len() as i64;
    // First-seen order, then a stable sort by count: PHP 8 `arsort`.
    let mut counts: Vec<(String, i64)> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    for row in &rows {
        let key = match row.get(group_by) {
            Some(Value::String(text)) => text.clone(),
            Some(Value::Number(number)) => match number.as_i64() {
                Some(int) => int.to_string(),
                None => (number.as_f64().unwrap_or(0.0).trunc() as i64).to_string(),
            },
            Some(Value::Bool(flag)) => i64::from(*flag).to_string(),
            _ => continue,
        };
        match index.get(&key) {
            Some(&slot) => counts[slot].1 += 1,
            None => {
                index.insert(key.clone(), counts.len());
                counts.push((key, 1));
            }
        }
    }
    counts.sort_by_key(|entry| std::cmp::Reverse(entry.1));
    let mut response = Vec::new();
    let mut top = 0;
    for (recno, (key, value)) in counts.into_iter().enumerate() {
        if recno < 10 {
            let label = match labels.get(&key) {
                Some(label) if !label.is_empty() && label != "0" => json!(label),
                _ => php_key(&key),
            };
            response.push(json!({"label": label, "value": value}));
            top += value;
        } else {
            response.push(json!({"label": "other", "value": total - top}));
            break;
        }
    }
    Value::Array(response)
}

/// `CpuUsageController::getCPUTypeAction`.
fn cpu_type(sysctls: Option<Value>) -> Value {
    let get = |key: &str| php_string(sysctls.as_ref().and_then(|value| value.get(key)));
    json!([format!(
        "{} ({} cores, {} threads)",
        get("hw.model"),
        get("kern.smp.cores"),
        get("kern.smp.cpus")
    )])
}

/// PHP `strnatcasecmp`, as used by `natcasesort`.
fn strnatcasecmp(left: &str, right: &str) -> Ordering {
    let a = left.as_bytes();
    let b = right.as_bytes();
    if a.is_empty() || b.is_empty() {
        return a.len().cmp(&b.len());
    }
    let (mut i, mut j) = (0, 0);
    // Leading zeros before a digit are skipped once at the start.
    while i + 1 < a.len() && a[i] == b'0' && a[i + 1].is_ascii_digit() {
        i += 1;
    }
    while j + 1 < b.len() && b[j] == b'0' && b[j + 1].is_ascii_digit() {
        j += 1;
    }
    loop {
        while i < a.len() && a[i].is_ascii_whitespace() {
            i += 1;
        }
        while j < b.len() && b[j].is_ascii_whitespace() {
            j += 1;
        }
        let ca = a.get(i).copied().unwrap_or(0);
        let cb = b.get(j).copied().unwrap_or(0);
        if ca.is_ascii_digit() && cb.is_ascii_digit() {
            let fractional = ca == b'0' || cb == b'0';
            let result = if fractional {
                compare_left(a, &mut i, b, &mut j)
            } else {
                compare_right(a, &mut i, b, &mut j)
            };
            if result != Ordering::Equal {
                return result;
            }
            match (i >= a.len(), j >= b.len()) {
                (true, true) => return Ordering::Equal,
                (true, false) => return Ordering::Less,
                (false, true) => return Ordering::Greater,
                _ => continue,
            }
        }
        let fold_a = ca.to_ascii_uppercase();
        let fold_b = cb.to_ascii_uppercase();
        match fold_a.cmp(&fold_b) {
            Ordering::Equal => {}
            other => return other,
        }
        i += 1;
        j += 1;
        match (i >= a.len(), j >= b.len()) {
            (true, true) => return Ordering::Equal,
            (true, false) => return Ordering::Less,
            (false, true) => return Ordering::Greater,
            _ => {}
        }
    }
}

/// Right-aligned digit runs: the longer run is larger, else the first
/// differing digit decides.
fn compare_right(a: &[u8], i: &mut usize, b: &[u8], j: &mut usize) -> Ordering {
    let mut bias = Ordering::Equal;
    loop {
        let da = a.get(*i).is_some_and(u8::is_ascii_digit);
        let db = b.get(*j).is_some_and(u8::is_ascii_digit);
        match (da, db) {
            (false, false) => return bias,
            (false, true) => return Ordering::Less,
            (true, false) => return Ordering::Greater,
            (true, true) => {
                if bias == Ordering::Equal {
                    bias = a[*i].cmp(&b[*j]);
                }
            }
        }
        *i += 1;
        *j += 1;
    }
}

/// Left-aligned (fractional) digit runs: the first differing digit decides.
fn compare_left(a: &[u8], i: &mut usize, b: &[u8], j: &mut usize) -> Ordering {
    loop {
        let da = a.get(*i).is_some_and(u8::is_ascii_digit);
        let db = b.get(*j).is_some_and(u8::is_ascii_digit);
        match (da, db) {
            (false, false) => return Ordering::Equal,
            (false, true) => return Ordering::Less,
            (true, false) => return Ordering::Greater,
            (true, true) => match a[*i].cmp(&b[*j]) {
                Ordering::Equal => {}
                other => return other,
            },
        }
        *i += 1;
        *j += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn php_helpers_match_php() {
        assert_eq!(escapeshellarg("a'b"), "'a'\\''b'");
        assert_eq!(configdp("health fetch", &[""]), "health fetch ''");
        assert_eq!(php_key("53"), json!(53));
        assert_eq!(php_key("053"), json!("053"));
        assert_eq!(php_key("-1"), json!(-1));
        assert_eq!(php_key("-0"), json!("-0"));
        assert_eq!(php_key("vtnet0"), json!("vtnet0"));
        assert_eq!(number_format(1234567.0), "1,234,567");
        assert_eq!(number_format(999.0), "999");
        assert_eq!(php_floats(json!([0.0, 1.5, 3])), json!([0, 1.5, 3]));
        assert_eq!(ucfirst("processor"), "Processor");
        assert_eq!(strnatcasecmp("opt10", "OPT9"), Ordering::Greater);
        assert_eq!(strnatcasecmp("ipsec", "LAN"), Ordering::Less);
        assert_eq!(strnatcasecmp("img12", "img12"), Ordering::Equal);
        assert_eq!(strnatcasecmp("", "a"), Ordering::Less);
    }
}
