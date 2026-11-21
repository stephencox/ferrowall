//! `TrafficShaper/Api/ServiceController.php`: `reconfigure` (the templates, then the shaper
//! and ipfw, each of which must answer OK), `flushreload` (ipfw flushed, then both
//! reloaded) and `statistics` (`shaper stats` as the page reads it, the model's
//! descriptions and the rules joined in).

use ferrowall_model::Backend;
use hyper::Method;
use serde_json::{json, Map, Value};

use super::SHAPER;
use crate::base::api_mutable_model_controller_base::{with_context, ModelController, Outcome};
use crate::mvc::router::{Call, Endpoints};

pub(super) fn routes(api: &mut Endpoints) {
    api.route("trafficshaper", "service", "reconfigure", |call| {
        Box::pin(ModelController::run(call, reconfigure))
    });
    api.route("trafficshaper", "service", "flushreload", |call| {
        Box::pin(ModelController::run(call, flushreload))
    });
    api.route("trafficshaper", "service", "statistics", |call| {
        Box::pin(ModelController::run(call, statistics))
    });
}

/// configd's answer to `action`, trimmed (nothing when it fails).
fn run(state: &crate::AppState, action: &str) -> String {
    crate::php::trim(&state.configd.configd_run(action).unwrap_or_default()).to_string()
}

/// `reconfigureAction()`.
fn reconfigure(state: &crate::AppState, call: &Call) -> Outcome {
    if call.method != Method::POST {
        return Ok(json!({ "status": "failed" }));
    }
    run(state, "template reload OPNsense/Shaper");
    run(state, "template reload OPNsense/IPFW");
    let result = run(state, "shaper reload");
    if result != "OK" {
        return Ok(json!({ "status": format!("error reloading shaper ({result})") }));
    }
    let result = run(state, "ipfw reload");
    if result != "OK" {
        return Ok(json!({ "status": format!("error reloading ipfw ({result})") }));
    }
    Ok(json!({ "status": "ok" }))
}

/// `flushreloadAction()`: the last step's answer.
fn flushreload(state: &crate::AppState, call: &Call) -> Outcome {
    if call.method != Method::POST {
        return Ok(json!({ "status": "failed" }));
    }
    run(state, "ipfw flush");
    run(state, "shaper reload");
    Ok(json!({ "status": run(state, "ipfw reload") }))
}

/// A stats value as PHP's string cast and loose `==` see it.
fn text(value: Option<&Value>) -> String {
    value.map(crate::php::string).unwrap_or_default()
}

/// PHP 8's loose `==` of two scalars from `shaper stats` (numbers or numeric strings
/// compare as numbers, null as the empty string, otherwise as text).
fn loose_equal(a: Option<&Value>, b: Option<&Value>) -> bool {
    let (a, b) = (text(a), text(b));
    if ferrowall_model::is_numeric(&a) && ferrowall_model::is_numeric(&b) {
        a.trim().parse::<f64>().ok() == b.trim().parse::<f64>().ok()
    } else {
        a == b
    }
}

/// The stored items' numbers with their descriptions and uuids.
fn described(model: &ferrowall_model::Model, path: &str) -> Vec<(String, String, String)> {
    model
        .get_node_by_reference(path)
        .into_iter()
        .flat_map(|array| array.items())
        .map(|(uuid, item)| {
            let value = |tag: &str| {
                item.child(tag)
                    .map(|field| field.value().to_string())
                    .unwrap_or_default()
            };
            (value("number"), value("description"), uuid.to_string())
        })
        .collect()
}

/// An object's entries as PHP iterates an array, keeping its keys.
fn entries(value: Option<&Value>) -> Vec<(String, Value)> {
    match value {
        Some(Value::Object(map)) => map
            .iter()
            .map(|(key, item)| (key.clone(), item.clone()))
            .collect(),
        Some(Value::Array(list)) => list
            .iter()
            .enumerate()
            .map(|(at, item)| (at.to_string(), item.clone()))
            .collect(),
        _ => Vec::new(),
    }
}

/// A PHP array key as `json_encode()` writes it again: a decimal integer's text is the
/// integer.
fn key_value(key: &str) -> Value {
    match key.parse::<i64>() {
        Ok(number) if number.to_string() == key => json!(number),
        _ => json!(key),
    }
}

/// `statisticsAction()`.
fn statistics(state: &crate::AppState, call: &Call) -> Outcome {
    if call.method != Method::GET {
        return Ok(json!({ "status": "failed" }));
    }
    let answer = state
        .configd
        .configd_run("shaper stats")
        .unwrap_or_default();
    let Ok(stats) = serde_json::from_str::<Value>(&answer) else {
        return Ok(json!({ "status": "failed" }));
    };
    if stats.is_null() {
        return Ok(json!({ "status": "failed" }));
    }
    let mut items: Vec<Map<String, Value>> = Vec::new();
    let pipes_given = !crate::php::empty(stats.get("pipes"));
    if pipes_given {
        let doc = ferrowall_model::Config::open(&state.config_path)?.document;
        let shaped = with_context(state, &doc, &call.catalog, |ctx| {
            let model = SHAPER.load(state, ctx)?;
            Ok::<_, ferrowall_model::Error>(shape(&model, &stats))
        })?;
        items = shaped;
    }
    let items: Vec<Value> = items.into_iter().map(Value::Object).collect();
    Ok(json!({ "status": "ok", "items": items }))
}

/// `shaper stats`' pipes or queues, each with its stored item's description and uuid (by
/// number: a queue's `flow_set_nr`), sorted by description as `uasort()` sorts (stably,
/// keys kept).
fn described_objects(
    model: &ferrowall_model::Model,
    stats: &Value,
    kind: &str,
    path: &str,
    id_field: &str,
) -> Vec<(String, Value)> {
    let stored = described(model, path);
    let mut listed: Vec<(String, Value)> = entries(stats.get(kind))
        .into_iter()
        .map(|(key, mut object)| {
            if let Some(object) = object.as_object_mut() {
                object.insert("description".into(), json!(""));
                let wanted = object.get(id_field).cloned();
                if let Some((_, description, uuid)) = stored
                    .iter()
                    .find(|(number, _, _)| loose_equal(Some(&json!(number)), wanted.as_ref()))
                {
                    object.insert("description".into(), json!(description));
                    object.insert("uuid".into(), json!(uuid));
                }
            }
            (key, object)
        })
        .collect();
    listed.sort_by_key(|entry| text(entry.1.get("description")));
    listed
}

/// An item from a stats object, with what `statisticsAction()` sets on it.
fn item(object: &Value, set: &[(&str, Value)]) -> Map<String, Value> {
    let mut item = object.as_object().cloned().unwrap_or_default();
    for (key, value) in set {
        item.insert((*key).into(), value.clone());
    }
    item
}

/// Each pipe, its template queue (with the pipe's flows) and its queues (`sched_nr`); then
/// the queues on no pipe, after an "unknown" heading.
fn listed_items(pipes: &[(String, Value)], queues: &[(String, Value)]) -> Vec<Map<String, Value>> {
    let mut items = Vec::new();
    for (pipe_id, pipe) in pipes {
        items.push(item(
            pipe,
            &[
                ("type", json!("pipe")),
                ("id", key_value(pipe_id)),
                ("flows", json!([])),
            ],
        ));
        if !crate::php::empty(pipe.get("flowset")) {
            let flowset = pipe.get("flowset").cloned().unwrap_or(Value::Null);
            let flow_set = text(flowset.get("flow_set_nr"));
            items.push(item(
                &flowset,
                &[
                    ("type", json!("queue")),
                    ("template", json!(true)),
                    ("pipe", key_value(pipe_id)),
                    ("id", json!(format!("{pipe_id}.{flow_set}"))),
                    ("flows", pipe.get("flows").cloned().unwrap_or(Value::Null)),
                ],
            ));
        }
        for (queue_id, queue) in queues {
            if loose_equal(queue.get("sched_nr"), Some(&json!(pipe_id))) {
                items.push(item(
                    queue,
                    &[
                        ("type", json!("queue")),
                        ("id", json!(format!("{pipe_id}.{queue_id}"))),
                    ],
                ));
            }
        }
    }
    let mut stray = false;
    for (queue_id, queue) in queues {
        let on_pipe = pipes
            .iter()
            .any(|(number, _)| loose_equal(queue.get("sched_nr"), Some(&json!(number))));
        if !on_pipe {
            if !stray {
                items.push(item(
                    &Value::Null,
                    &[("type", json!("unknown")), ("id", json!("XXXXX"))],
                ));
                stray = true;
            }
            items.push(item(
                queue,
                &[
                    ("type", json!("queue")),
                    ("id", json!(format!("XXXXX.{queue_id}"))),
                ],
            ));
        }
    }
    items
}

/// Each queue's rules (a template queue's are its pipe's), each with its stored rule's
/// description; a pipe's are none.
fn link_rules(model: &ferrowall_model::Model, stats: &Value, items: &mut [Map<String, Value>]) {
    for item in items {
        item.insert("rules".into(), json!([]));
        if item.get("type") == Some(&json!("pipe")) {
            continue;
        }
        let template = !crate::php::empty(item.get("template"));
        let (id_field, rule_kind) = if template {
            ("pipe", "pipes")
        } else {
            ("flow_set_nr", "queues")
        };
        let rules = stats.get("rules").and_then(|rules| rules.get(rule_kind));
        if crate::php::empty(rules) {
            continue;
        }
        let mut linked = Vec::new();
        for (_, mut rule) in entries(rules) {
            if !loose_equal(item.get(id_field), rule.get("attached_to")) {
                continue;
            }
            if let Some(rule) = rule.as_object_mut() {
                rule.insert("description".into(), json!(""));
                let uuid = rule.get("rule_uuid").cloned().unwrap_or(Value::Null);
                let node = (!uuid.is_null())
                    .then(|| {
                        model.get_node_by_reference(&format!("rules.rule.{}", text(Some(&uuid))))
                    })
                    .flatten();
                if let Some(node) = node {
                    let description = node
                        .child("description")
                        .map(|field| field.value().to_string())
                        .unwrap_or_default();
                    rule.insert("description".into(), json!(description));
                }
            }
            linked.push(rule);
        }
        item.insert("rules".into(), Value::Array(linked));
    }
}

/// The pipes, their template queues, their queues and the stray queues, each with its rules,
/// as `statisticsAction()` lists them.
fn shape(model: &ferrowall_model::Model, stats: &Value) -> Vec<Map<String, Value>> {
    let pipes = described_objects(model, stats, "pipes", "pipes.pipe", "pipe");
    let queues = described_objects(model, stats, "queues", "queues.queue", "flow_set_nr");
    let mut items = listed_items(&pipes, &queues);
    link_rules(model, stats, &mut items);
    items
}
