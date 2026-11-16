//! `TrafficShaper\Api\SettingsController` and `ServiceController` (26.7).
//!
//! The PHP router camelizes the module, so both `/api/trafficshaper/...` (what
//! the 26.7 views call) and `/api/traffic_shaper/...` reach these actions.

use axum::response::Response;
use opn_model::{Document, Model, NodeValue};
use serde_json::{json, Map, Value};

use super::mvc::{self, ok, reply, Ctl, ONode};
use crate::areas::Request;
use crate::App;

const MODEL: &str = "OPNsense/TrafficShaper/TrafficShaper.xml";
const PIPES: Ctl = Ctl { model: MODEL, path: "pipes.pipe", key: "pipe" };
const QUEUES: Ctl = Ctl { model: MODEL, path: "queues.queue", key: "queue" };
const RULES: Ctl = Ctl { model: MODEL, path: "rules.rule", key: "rule" };

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    if request.module != "trafficshaper" && request.module != "traffic_shaper" {
        return None;
    }
    match request.controller {
        "settings" => settings(app, request).await,
        "service" => service(app, request).await,
        _ => None,
    }
}

async fn settings(app: &App, request: &Request<'_>) -> Option<Response> {
    let body = mvc::query_and_body(request.uri, request.body);
    let post = !request.is_get;
    let arg = request.arg(0).unwrap_or("");
    let result = match request.action {
        "search_pipes" => PIPES.search(app, &body, &["number"], &|_| true).await,
        "search_queues" => QUEUES.search(app, &body, &["number"], &|_| true).await,
        "search_rules" => RULES.search(app, &body, &["sequence"], &|_| true).await,
        "get_pipe" => return Some(reply(PIPES.get(app, request.arg(0)).await)),
        "get_queue" => return Some(reply(QUEUES.get(app, request.arg(0)).await)),
        "get_rule" => {
            let mut result = RULES.get(app, request.arg(0)).await;
            let copy = body.get("fetchmode").and_then(Value::as_str) == Some("copy");
            if request.arg(0).is_none_or(str::is_empty) || copy {
                let next = (max_rule_sequence(app) + 1).to_string();
                if let Some(rule) = rule_node(&mut result) {
                    rule.set("sequence", ONode::s(next));
                }
            }
            return Some(reply(result));
        }
        "add_pipe" if post => add(app, PIPES, request.body, true),
        "add_queue" if post => add(app, QUEUES, request.body, true),
        "add_rule" if post => add(app, RULES, request.body, false),
        "set_pipe" if post => set(app, PIPES, arg, request.body),
        "set_queue" if post => set(app, QUEUES, arg, request.body),
        "set_rule" if post => set(app, RULES, arg, request.body),
        "del_pipe" if post => del(app, PIPES, arg),
        "del_queue" if post => del(app, QUEUES, arg),
        "del_rule" if post => del(app, RULES, arg),
        "toggle_pipe" if post => PIPES.toggle(app, arg, request.arg(1)),
        "toggle_queue" if post => QUEUES.toggle(app, arg, request.arg(1)),
        "toggle_rule" if post => RULES.toggle(app, arg, request.arg(1)),
        "download_pipes" if request.is_get => return Some(download(app, PIPES)),
        "download_queues" if request.is_get => return Some(download(app, QUEUES)),
        "upload_pipes" | "upload_queues" => {
            let ctl = if request.action == "upload_pipes" { PIPES } else { QUEUES };
            match request.body.and_then(|b| b.get("payload")).and_then(Value::as_str).filter(|_| post) {
                Some(payload) => upload(app, ctl, payload),
                None => json!({"status": "failed"}),
            }
        }
        "download_pipes" | "download_queues" => return Some(axum::response::IntoResponse::into_response(String::new())),
        "add_pipe" | "add_queue" | "add_rule" | "set_pipe" | "set_queue" | "set_rule" | "del_pipe" | "del_queue"
        | "del_rule" | "toggle_pipe" | "toggle_queue" | "toggle_rule" => json!({"result": "failed"}),
        _ => return None,
    };
    ok(result)
}

fn rule_node(result: &mut ONode) -> Option<&mut ONode> {
    match result {
        ONode::M(pairs) => pairs.iter_mut().find(|(name, _)| name == "rule").map(|(_, node)| node),
        ONode::V(_) => None,
    }
}

fn field(children: &[(String, NodeValue)], name: &str) -> String {
    children
        .iter()
        .find(|(key, _)| key == name)
        .and_then(|(_, value)| match value {
            NodeValue::Leaf(text) => Some(text.clone()),
            _ => None,
        })
        .unwrap_or_default()
}

/// `TrafficShaper::getMaxRuleSequence()`.
fn max_rule_sequence(app: &App) -> i64 {
    RULES
        .load(app)
        .map(|loaded| RULES.items(&loaded).iter().filter_map(|item| field(&item.children, "sequence").parse::<i64>().ok()).max().unwrap_or(0))
        .unwrap_or(0)
}

/// `TrafficShaper::generateNewId(10000, sorted numbers)`.
pub fn new_number(mut all: Vec<i64>) -> i64 {
    all.sort_unstable();
    let mut new_id = 10000;
    for index in 0..all.len() {
        if all[index] > new_id && index + 1 < all.len() {
            if all[index + 1] - all[index] > 1 {
                new_id = all[index] + 1;
                break;
            }
        } else if all[index] >= new_id {
            new_id = all[index] + 1;
        }
    }
    new_id
}

/// `TrafficShaper::performValidation`: bandwidth may not exceed 2^32-1 bit/s.
fn bandwidth_issue(key: &str, merged: &Map<String, Value>, changed: &[&str]) -> Map<String, Value> {
    let mut out = Map::new();
    let text = |name: &str| merged.get(name).and_then(Value::as_str).unwrap_or("").to_string();
    let metric = text("bandwidthMetric");
    let current: i64 = text("bandwidth").trim().parse().unwrap_or(0);
    let mut maximum = 4_294_967_295f64;
    match metric.as_str() {
        "Kbit" => maximum /= 1000.0,
        "Mbit" => maximum /= 1_000_000.0,
        "Gbit" => maximum /= 1_000_000_000.0,
        _ => {}
    }
    if (current as f64) > maximum {
        let message = format!("{current} {metric}/s exceeds the maximum bandwidth of {} {metric}/s.", maximum as i64);
        for name in ["bandwidth", "bandwidthMetric"] {
            if changed.contains(&name) {
                out.insert(format!("{key}.{name}"), Value::String(message.clone()));
            }
        }
    }
    out
}

fn posted(body: Option<&Value>, key: &str) -> Option<Map<String, Value>> {
    body.and_then(|b| b.get(key)).and_then(Value::as_object).cloned()
}

/// Write with the model's own validation plus the shaper's bandwidth check.
fn write(app: &App, ctl: Ctl, uuid: Option<&str>, item: Map<String, Value>) -> Value {
    let _guard = app.inner.gate.lock().expect("lock");
    let dir = mvc::models_dir();
    let model: Model = match mvc::load_model(&dir, ctl.model) {
        Ok(model) => model,
        Err(message) => return json!({"result": "failed", "errorMessage": message}),
    };
    let mut doc: Document = match mvc::load_doc(app) {
        Ok(doc) => doc,
        Err(message) => return json!({"result": "failed", "errorMessage": message}),
    };
    // values before the change, for "changed" fields and the merged record
    let bound = model.bind(&doc);
    let existing: Map<String, Value> = match uuid {
        Some(uuid) => model
            .array(&bound, ctl.path)
            .ok()
            .and_then(|items| items.iter().find(|item| item.uuid == uuid).cloned())
            .map(|item| mvc::leaves(&item.children, "").into_iter().map(|(k, v)| (k, Value::String(v))).collect())
            .unwrap_or_default(),
        None => model
            .new_item(ctl.path)
            .map(|(_, children)| mvc::leaves(&children, "").into_iter().map(|(k, v)| (k, Value::String(v))).collect())
            .unwrap_or_default(),
    };
    let mut merged = existing.clone();
    for (key, value) in &item {
        merged.insert(key.clone(), Value::String(value.as_str().map(str::to_string).unwrap_or_else(|| value.to_string())));
    }
    let changed: Vec<&str> = ["bandwidth", "bandwidthMetric"]
        .into_iter()
        .filter(|name| uuid.is_none() || existing.get(*name) != merged.get(*name))
        .collect();
    let extra = if ctl.key == "pipe" { bandwidth_issue(ctl.key, &merged, &changed) } else { Map::new() };
    let api = crate::grid::ArrayApi { items: ctl.path, key: ctl.key };
    let payload = json!({ ctl.key: Value::Object(item) });
    let mut trial = doc.clone();
    let mut result = match uuid {
        Some(uuid) => api.set(&model, &mut trial, uuid, &payload),
        None => api.add(&model, &mut trial, &payload),
    };
    if !extra.is_empty() {
        let mut validations = result.get("validations").and_then(Value::as_object).cloned().unwrap_or_default();
        for (key, message) in extra {
            validations.entry(key).or_insert(message);
        }
        return json!({"result": "failed", "validations": validations});
    }
    if result.get("result").and_then(Value::as_str) == Some("saved") {
        doc = trial;
        if let Err(message) = mvc::store_doc(app, &doc) {
            return json!({"result": "failed", "errorMessage": message});
        }
        if uuid.is_some() {
            if let Some(obj) = result.as_object_mut() {
                obj.shift_remove("uuid");
            }
        }
    }
    result
}

/// `addBase` with the overlay `origin` (and a fresh `number` for pipes and queues).
fn add(app: &App, ctl: Ctl, body: Option<&Value>, numbered: bool) -> Value {
    let Some(mut item) = posted(body, ctl.key) else {
        return json!({"result": "failed"});
    };
    item.insert("origin".into(), json!("TrafficShaper"));
    if numbered {
        let numbers = ctl
            .load(app)
            .map(|loaded| ctl.items(&loaded).iter().filter_map(|it| field(&it.children, "number").parse::<i64>().ok()).collect())
            .unwrap_or_default();
        item.insert("number".into(), json!(new_number(numbers).to_string()));
    }
    write(app, ctl, None, item)
}

fn set(app: &App, ctl: Ctl, uuid: &str, body: Option<&Value>) -> Value {
    let Some(item) = posted(body, ctl.key) else {
        return json!({"result": "failed"});
    };
    let exists = ctl.load(app).map(|loaded| ctl.items(&loaded).iter().any(|it| it.uuid == uuid)).unwrap_or(false);
    if !exists {
        return json!({"result": "failed"});
    }
    write(app, ctl, Some(uuid), item)
}

/// `delBase` with `$internalModelUseSafeDelete`: refuse while another item references the uuid.
fn del(app: &App, ctl: Ctl, uuids: &str) -> Value {
    if let (Ok(doc), Ok(loaded)) = (mvc::load_doc(app), ctl.load(app)) {
        let items = ctl.items(&loaded);
        for uuid in uuids.split(',').filter(|u| !u.is_empty()) {
            let usages: Vec<String> = mvc::value_in_use(&doc, uuid);
            if !usages.is_empty() {
                let name = items
                    .iter()
                    .find(|it| it.uuid == uuid)
                    .map(|it| {
                        ["description", "descr", "name"]
                            .iter()
                            .map(|key| field(&it.children, key))
                            .find(|value| !value.is_empty())
                            .unwrap_or_else(|| uuid.to_string())
                    })
                    .unwrap_or_else(|| uuid.to_string());
                let message: String = usages.iter().map(|u| format!("{u}\n")).collect();
                return json!({"errorMessage": message, "errorTitle": format!("Item {} {{{name}}} in use by:", ctl.path)});
            }
        }
    }
    ctl.del(app, uuids)
}

/// PHP `fputcsv` with `;` separator, `"` enclosure.
fn csv_field(value: &str) -> String {
    if value.chars().any(|c| matches!(c, ';' | '"' | '\n' | '\r' | '\t' | ' ' | '\\')) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

/// `exportCsv(asRecordSet(...))` with `@uuid` first.
fn download(app: &App, ctl: Ctl) -> Response {
    let mut out = String::new();
    if let Ok(loaded) = ctl.load(app) {
        let items = ctl.items(&loaded);
        for (index, item) in items.iter().enumerate() {
            let mut names = vec!["@uuid".to_string()];
            let mut values = vec![item.uuid.clone()];
            for (name, value) in &item.children {
                if let NodeValue::Leaf(text) = value {
                    names.push(name.clone());
                    values.push(text.clone());
                }
            }
            if index == 0 {
                out.push_str(&names.iter().map(|n| csv_field(n)).collect::<Vec<_>>().join(";"));
                out.push('\n');
            }
            out.push_str(&values.iter().map(|v| csv_field(v)).collect::<Vec<_>>().join(";"));
            out.push('\n');
        }
    }
    axum::response::IntoResponse::into_response((
        [
            (axum::http::header::CONTENT_TYPE, "text/csv"),
            (axum::http::header::HeaderName::from_static("content-transfer-encoding"), "binary"),
            (axum::http::header::PRAGMA, "no-cache"),
            (axum::http::header::EXPIRES, "0"),
        ],
        out,
    ))
}

/// `fgetcsv` with an auto-detected `,` or `;` separator.
pub fn parse_csv(payload: &str) -> Vec<Vec<String>> {
    let comma = payload.find(',').unwrap_or(usize::MAX);
    let semi = payload.find(';').unwrap_or(usize::MAX);
    let sep = if comma < semi { ',' } else { ';' };
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = payload.chars().peekable();
    let mut any = false;
    while let Some(ch) = chars.next() {
        any = true;
        if quoted {
            match ch {
                '"' if chars.peek() == Some(&'"') => {
                    cell.push('"');
                    chars.next();
                }
                '"' => quoted = false,
                other => cell.push(other),
            }
            continue;
        }
        match ch {
            '"' => quoted = true,
            c if c == sep => row.push(std::mem::take(&mut cell)),
            '\r' => {}
            '\n' => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
                any = false;
            }
            other => cell.push(other),
        }
    }
    if any {
        row.push(cell);
        rows.push(row);
    }
    rows.retain(|r| !(r.len() == 1 && r[0].is_empty()));
    rows
}

fn is_v4_uuid(value: &str) -> bool {
    let parts: Vec<&str> = value.split('-').collect();
    parts.len() == 5
        && [8, 4, 4, 4, 12].iter().zip(&parts).all(|(len, part)| part.len() == *len && part.chars().all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)))
        && parts[2].starts_with('4')
        && parts[3].starts_with(['8', '9', 'a', 'b'])
}

/// `importCsv($path, $payload, ['@uuid'])`: update by uuid or insert; invalid records are left out.
fn upload(app: &App, ctl: Ctl, payload: &str) -> Value {
    let rows = parse_csv(payload);
    let Some((heading, data)) = rows.split_first() else {
        return json!({"validations": [], "inserted": 0, "updated": 0, "uuids": {}, "fieldnames": []});
    };
    let _guard = app.inner.gate.lock().expect("lock");
    let dir = mvc::models_dir();
    let (Ok(model), Ok(mut doc)) = (mvc::load_model(&dir, ctl.model), mvc::load_doc(app)) else {
        return json!({"status": "failed"});
    };
    let api = crate::grid::ArrayApi { items: ctl.path, key: ctl.key };
    let mut validations = Vec::new();
    let (mut inserted, mut updated) = (0, 0);
    let mut uuids = Map::new();
    for (index, line) in data.iter().enumerate() {
        let mut record = Map::new();
        for (column, content) in line.iter().enumerate() {
            if let Some(name) = heading.get(column) {
                record.insert(name.clone(), Value::String(content.clone()));
            }
        }
        let uuid = record.shift_remove("@uuid").and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default();
        if !uuid.is_empty() && !is_v4_uuid(&uuid) {
            validations.push(json!({"sequence": index, "field": "@uuid", "message": format!("Invalid UUID offered ({uuid})")}));
            continue;
        }
        let bound = model.bind(&doc);
        let exists = !uuid.is_empty() && model.array(&bound, ctl.path).map(|items| items.iter().any(|it| it.uuid == uuid)).unwrap_or(false);
        let mut trial = doc.clone();
        let body = json!({ ctl.key: Value::Object(record) });
        let result = if uuid.is_empty() { api.add(&model, &mut trial, &body) } else { api.set(&model, &mut trial, &uuid, &body) };
        let id = result.get("uuid").and_then(Value::as_str).map(str::to_string).unwrap_or(uuid.clone());
        if result.get("result").and_then(Value::as_str) == Some("saved") {
            doc = trial;
            if exists { updated += 1 } else { inserted += 1 }
            uuids.insert(id, json!(index));
        } else {
            for (field, message) in result.get("validations").and_then(Value::as_object).cloned().unwrap_or_default() {
                let text = match message {
                    Value::Array(list) => list.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" "),
                    other => other.as_str().unwrap_or_default().to_string(),
                };
                validations.push(json!({"sequence": index, "message": text, "field": field.rsplit('.').next().unwrap_or("")}));
            }
        }
    }
    if inserted + updated > 0 {
        if let Err(message) = mvc::store_doc(app, &doc) {
            return json!({"status": "failed", "errorMessage": message});
        }
    }
    json!({"validations": validations, "inserted": inserted, "updated": updated, "uuids": uuids, "fieldnames": heading})
}

async fn service(app: &App, request: &Request<'_>) -> Option<Response> {
    let result = match request.action {
        "reconfigure" => {
            if request.is_get {
                json!({"status": "failed"})
            } else {
                mvc::configd(app, "template reload OPNsense/Shaper").await;
                mvc::configd(app, "template reload OPNsense/IPFW").await;
                let shaper = mvc::configd(app, "shaper reload").await.trim().to_string();
                if shaper != "OK" {
                    json!({"status": format!("error reloading shaper ({shaper})")})
                } else {
                    let ipfw = mvc::configd(app, "ipfw reload").await.trim().to_string();
                    if ipfw != "OK" {
                        json!({"status": format!("error reloading ipfw ({ipfw})")})
                    } else {
                        json!({"status": "ok"})
                    }
                }
            }
        }
        "flushreload" => {
            if request.is_get {
                json!({"status": "failed"})
            } else {
                mvc::configd(app, "ipfw flush").await;
                mvc::configd(app, "shaper reload").await;
                let status = mvc::configd(app, "ipfw reload").await.trim().to_string();
                json!({"status": status})
            }
        }
        "statistics" => {
            if !request.is_get {
                json!({"status": "failed"})
            } else {
                let stats = mvc::configd_json(app, "shaper stats").await;
                let rows = |ctl: Ctl| ctl.load(app).map(|loaded| ctl.items(&loaded)).unwrap_or_default();
                let lookup = |items: &[opn_model::ArrayItem]| -> Vec<(String, String, String)> {
                    items.iter().map(|it| (field(&it.children, "number"), field(&it.children, "description"), it.uuid.clone())).collect()
                };
                statistics(stats, &lookup(&rows(PIPES)), &lookup(&rows(QUEUES)), &lookup(&rows(RULES)))
            }
        }
        _ => return None,
    };
    ok(result)
}

fn text_of(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

/// PHP loose `==` between two scalars as the stats reshaping uses it (numeric strings compare as numbers).
fn loose_eq(left: &str, right: &str) -> bool {
    match (left.trim().parse::<f64>(), right.trim().parse::<f64>()) {
        (Ok(a), Ok(b)) => a == b,
        _ => left == right,
    }
}

/// `ServiceController::statisticsAction` reshaping of `shaper stats`.
/// `pipes`/`queues`/`rules` are `(number, description, uuid)` from the model.
pub fn statistics(stats: Option<Value>, pipes: &[(String, String, String)], queues: &[(String, String, String)], rules: &[(String, String, String)]) -> Value {
    let Some(stats) = stats.filter(|v| !v.is_null()) else {
        return json!({"status": "failed"});
    };
    let mut items: Vec<Value> = Vec::new();
    let as_list = |name: &str| -> Vec<(String, Map<String, Value>)> {
        stats
            .get(name)
            .and_then(Value::as_object)
            .map(|map| map.iter().map(|(k, v)| (k.clone(), v.as_object().cloned().unwrap_or_default())).collect())
            .unwrap_or_default()
    };
    let has_pipes = stats.get("pipes").is_some_and(|p| p.as_object().is_some_and(|m| !m.is_empty()) || p.as_array().is_some_and(|a| !a.is_empty()));
    if has_pipes {
        let linked = |list: Vec<(String, Map<String, Value>)>, model: &[(String, String, String)], idfield: &str| {
            let mut list: Vec<(String, Map<String, Value>)> = list
                .into_iter()
                .map(|(key, mut obj)| {
                    obj.insert("description".into(), json!(""));
                    let id = text_of(obj.get(idfield));
                    if let Some((_, descr, uuid)) = model.iter().find(|(number, _, _)| loose_eq(number, &id)) {
                        obj.insert("description".into(), json!(descr));
                        obj.insert("uuid".into(), json!(uuid));
                    }
                    (key, obj)
                })
                .collect();
            list.sort_by_key(|item| text_of(item.1.get("description")));
            list
        };
        let pipe_list = linked(as_list("pipes"), pipes, "pipe");
        let queue_list = linked(as_list("queues"), queues, "flow_set_nr");
        let mut pipe_ids = Vec::new();
        for (pipe_id, pipe) in &pipe_list {
            pipe_ids.push(pipe_id.clone());
            let mut item = pipe.clone();
            item.insert("type".into(), json!("pipe"));
            item.insert("id".into(), json!(pipe_id));
            item.insert("flows".into(), json!([]));
            items.push(Value::Object(item));
            if let Some(flowset) = pipe.get("flowset").and_then(Value::as_object).filter(|f| !f.is_empty()) {
                let mut item = flowset.clone();
                item.insert("type".into(), json!("queue"));
                item.insert("template".into(), json!(true));
                item.insert("pipe".into(), json!(pipe_id));
                item.insert("id".into(), json!(format!("{pipe_id}.{}", text_of(flowset.get("flow_set_nr")))));
                item.insert("flows".into(), pipe.get("flows").cloned().unwrap_or(json!([])));
                items.push(Value::Object(item));
            }
            for (queue_id, queue) in &queue_list {
                if loose_eq(&text_of(queue.get("sched_nr")), pipe_id) {
                    let mut item = queue.clone();
                    item.insert("type".into(), json!("queue"));
                    item.insert("id".into(), json!(format!("{pipe_id}.{queue_id}")));
                    items.push(Value::Object(item));
                }
            }
        }
        let mut stray = false;
        for (queue_id, queue) in &queue_list {
            if !pipe_ids.iter().any(|id| loose_eq(id, &text_of(queue.get("sched_nr")))) {
                if !stray {
                    items.push(json!({"type": "unknown", "id": "XXXXX"}));
                    stray = true;
                }
                let mut item = queue.clone();
                item.insert("type".into(), json!("queue"));
                item.insert("id".into(), json!(format!("XXXXX.{queue_id}")));
                items.push(Value::Object(item));
            }
        }
        for item in &mut items {
            let Some(obj) = item.as_object_mut() else { continue };
            obj.insert("rules".into(), json!([]));
            if obj.get("type").and_then(Value::as_str) == Some("pipe") {
                continue;
            }
            let template = obj.get("template").is_some_and(|t| t == &json!(true));
            let idfield = if template { "pipe" } else { "flow_set_nr" };
            let rule_type = if template { "pipes" } else { "queues" };
            let mut attached = Vec::new();
            if let Some(list) = stats.get("rules").and_then(|r| r.get(rule_type)).and_then(Value::as_array) {
                for rule in list {
                    let Some(rule_obj) = rule.as_object() else { continue };
                    if loose_eq(&text_of(obj.get(idfield)), &text_of(rule_obj.get("attached_to"))) {
                        let mut rule_obj = rule_obj.clone();
                        let mut description = String::new();
                        if let Some(uuid) = rule_obj.get("rule_uuid").and_then(Value::as_str) {
                            if let Some((_, descr, _)) = rules.iter().find(|(_, _, id)| id == uuid) {
                                description = descr.clone();
                            }
                        }
                        rule_obj.insert("description".into(), json!(description));
                        attached.push(Value::Object(rule_obj));
                    }
                }
            }
            obj.insert("rules".into(), Value::Array(attached));
        }
    }
    json!({"status": "ok", "items": items})
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::areas::firewall::mvc::tests::test_app;
    use crate::tests::send;

    #[test]
    fn new_numbers_fill_gaps_like_php() {
        assert_eq!(new_number(vec![]), 10000);
        assert_eq!(new_number(vec![10000]), 10001);
        assert_eq!(new_number(vec![10000, 10001, 10003]), 10004);
        assert_eq!(new_number(vec![10000, 10003, 10004, 10005]), 10006);
        assert_eq!(new_number(vec![10002, 10000]), 10003);
    }

    #[tokio::test]
    async fn pipes_queues_and_rules_round_trip() {
        let (app, dir) = test_app();
        let added = send(&app, "POST", "/api/trafficshaper/settings/add_pipe", r#"{"pipe":{"enabled":"1","bandwidth":"10","bandwidthMetric":"Mbit","description":"agent-firewall-test"}}"#).await;
        assert_eq!(added["result"], "saved", "{added}");
        let pipe = added["uuid"].as_str().unwrap().to_string();
        let pipes = send(&app, "POST", "/api/trafficshaper/settings/search_pipes", r#"{"current":1,"rowCount":50,"sort":{}}"#).await;
        assert_eq!(pipes["rows"][0]["number"], "10000", "{pipes}");
        assert_eq!(pipes["rows"][0]["origin"], "TrafficShaper");
        assert_eq!(pipes["rows"][0]["%bandwidthMetric"], "Mbit/s");
        let too_fast = send(&app, "POST", "/api/trafficshaper/settings/add_pipe", r#"{"pipe":{"bandwidth":"5000","bandwidthMetric":"Gbit","description":"x"}}"#).await;
        assert_eq!(too_fast["result"], "failed", "{too_fast}");
        assert_eq!(too_fast["validations"]["pipe.bandwidth"], "5000 Gbit/s exceeds the maximum bandwidth of 4 Gbit/s.");
        let queue = send(&app, "POST", "/api/traffic_shaper/settings/add_queue", &format!(r#"{{"queue":{{"pipe":"{pipe}","description":"agent-firewall-test-q"}}}}"#)).await;
        assert_eq!(queue["result"], "saved", "{queue}");
        let fresh = send(&app, "GET", "/api/trafficshaper/settings/get_rule", "").await;
        assert_eq!(fresh["rule"]["sequence"], "1", "{fresh}");
        assert_eq!(fresh["rule"]["target"][&pipe]["value"], "agent-firewall-test", "{fresh}");
        let rule = send(&app, "POST", "/api/trafficshaper/settings/add_rule", &format!(r#"{{"rule":{{"interface":"lan","target":"{pipe}","description":"r"}}}}"#)).await;
        assert_eq!(rule["result"], "saved", "{rule}");
        let in_use = send(&app, "POST", &format!("/api/trafficshaper/settings/del_pipe/{pipe}"), "{}").await;
        assert_eq!(in_use["errorTitle"], "Item pipes.pipe {agent-firewall-test} in use by:", "{in_use}");
        let rules = send(&app, "POST", "/api/trafficshaper/settings/search_rules", "{}").await;
        assert_eq!(rules["rows"][0]["%target"], "agent-firewall-test", "{rules}");
        let get_reconfigure = send(&app, "GET", "/api/trafficshaper/service/reconfigure", "").await;
        assert_eq!(get_reconfigure["status"], "failed");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn pipes_import_from_csv_and_report_bad_rows() {
        let (app, dir) = test_app();
        let payload = "@uuid;number;enabled;bandwidth;bandwidthMetric;mask;description\n;10007;1;5;Mbit;none;agent-firewall-test\nnot-a-uuid;1;1;5;Mbit;none;x\n;10008;1;abc;Mbit;none;bad\n";
        let result = send(&app, "POST", "/api/trafficshaper/settings/upload_pipes", &serde_json::to_string(&json!({"payload": payload})).unwrap()).await;
        assert_eq!(result["inserted"], 1, "{result}");
        assert_eq!(result["validations"][0]["field"], "@uuid", "{result}");
        assert_eq!(result["validations"][1]["sequence"], 2, "{result}");
        assert_eq!(result["fieldnames"][0], "@uuid");
        let rows = parse_csv("a,b\n\"x,1\",2\n");
        assert_eq!(rows, vec![vec!["a".to_string(), "b".to_string()], vec!["x,1".to_string(), "2".to_string()]]);
        assert_eq!(csv_field("a b"), "\"a b\"");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn reconfigure_and_reset_send_the_php_events() {
        let (socket, seen, thread) = crate::tests::fake_configd(|_| "OK", 7);
        let (base, dir) = test_app();
        let app = App::with_socket(base.inner.config_path.clone(), opn_model::Model::parse("<model><mount>//x</mount><items/></model>").unwrap(), socket);
        let applied = send(&app, "POST", "/api/trafficshaper/service/reconfigure", "{}").await;
        assert_eq!(applied, json!({"status": "ok"}));
        let reset = send(&app, "POST", "/api/trafficshaper/service/flushreload", "{}").await;
        assert_eq!(reset, json!({"status": "OK"}));
        let stats = send(&app, "GET", "/api/trafficshaper/service/statistics", "").await;
        assert_eq!(stats["status"], "failed", "{stats}");
        thread.join().unwrap();
        assert_eq!(
            seen.lock().unwrap().as_slice(),
            ["template reload OPNsense/Shaper", "template reload OPNsense/IPFW", "shaper reload", "ipfw reload", "ipfw flush", "shaper reload", "ipfw reload"]
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn statistics_links_pipes_queues_and_rules() {
        // Shape of /usr/local/opnsense/scripts/shaper/dummynet_stats.py output.
        let stats = json!({
            "pipes": {"10000": {"pipe": "10000", "bw": "10.000 Mbit/s", "delay": "0", "burst": "0", "flows": [],
                "flowset": {"flow_set_nr": "10000", "queue_params": "q50"}}},
            "queues": {"10001": {"flow_set_nr": "10001", "sched_nr": "10000", "weight": "100", "queue_params": "q100", "flows": []}},
            "scheds": {},
            "rules": {"pipes": [{"rule": "60001", "pkts": 3, "bytes": 120, "accessed": "", "accessed_epoch": 0, "attached_to": "10000", "rule_uuid": "r-1"}], "queues": []}
        });
        let out = statistics(Some(stats), &[("10000".into(), "p1".into(), "u-p".into())], &[("10001".into(), "q1".into(), "u-q".into())], &[("".into(), "rule one".into(), "r-1".into())]);
        assert_eq!(out["status"], "ok");
        let items = out["items"].as_array().unwrap();
        assert_eq!(items[0]["type"], "pipe");
        assert_eq!(items[0]["description"], "p1");
        assert_eq!(items[1]["id"], "10000.10000");
        assert_eq!(items[1]["rules"][0]["description"], "rule one");
        assert_eq!(items[2]["id"], "10000.10001");
        assert_eq!(items[2]["description"], "q1");
        let empty = statistics(Some(json!({"pipes": {}, "queues": {}, "scheds": {}, "rules": {"queues": [], "pipes": []}})), &[], &[], &[]);
        assert_eq!(empty, json!({"status": "ok", "items": []}));
        assert_eq!(statistics(None, &[], &[], &[]), json!({"status": "failed"}));
    }
}
