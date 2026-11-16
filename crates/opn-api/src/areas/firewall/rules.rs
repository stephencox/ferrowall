//! `Firewall\Api\FilterController` (26.7) with the `FilterBaseController`
//! actions for `/api/firewall/filter/*`: the rule grid (MVC rules merged with
//! the internal/legacy rules configd lists), rule CRUD with the `Filter`
//! model's own validations, ordering, logging toggles, CSV export/import and
//! the option lists the page loads.

use std::collections::BTreeMap;
use std::net::IpAddr;

use axum::http::header;
use axum::response::{IntoResponse, Response};
use opn_model::{ArrayItem, Document, Model, NodeValue};
use serde_json::{json, Map, Value};

use super::filterbase::{self, Meta};
use super::mvc::{self, interfaces, natcmp, ok, reply, Ctl, Env, ItemView, ONode};
use crate::areas::Request;
use crate::App;

const MODEL: &str = "OPNsense/Firewall/Filter.xml";
const RULES: Ctl = Ctl { model: MODEL, path: "rules.rule", key: "rule" };

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    if request.module != "firewall" || request.controller != "filter" {
        return None;
    }
    let post = !request.is_get;
    match request.action {
        "search_rule" => ok(search_rule(app, &mvc::query_and_body(request.uri, request.body)).await),
        "get_rule" => {
            let fetchmode = request.query("fetchmode");
            Some(reply(get_rule(app, request.arg(0), fetchmode.as_deref()).await))
        }
        "add_rule" => ok(if post { write_rule(app, None, request.body) } else { json!({"result": "failed"}) }),
        "set_rule" => ok(if post { write_rule(app, Some(request.arg(0).unwrap_or("")), request.body) } else { json!({"result": "failed"}) }),
        "del_rule" => ok(if post { RULES.del(app, request.arg(0).unwrap_or("")) } else { json!({"result": "failed"}) }),
        "toggle_rule" => ok(if post { RULES.toggle(app, request.arg(0).unwrap_or(""), request.arg(1)) } else { json!({"result": "failed"}) }),
        "toggle_rule_log" => {
            if !post {
                return ok(json!({"status": "error", "message": "Invalid request method"}));
            }
            let log = request.arg(1).unwrap_or("");
            ok(filterbase::toggle_log(app, RULES, request.arg(0).unwrap_or(""), log).unwrap_or_else(|message| filterbase::user_error(&message, "")))
        }
        "move_rule_before" => {
            if !post {
                return ok(json!({"status": "error", "message": "Invalid request method"}));
            }
            ok(move_rule_before(app, request.arg(0).unwrap_or(""), request.arg(1).unwrap_or("")))
        }
        "get_interface_list" => Some(reply(interface_list(app))),
        "get" if request.args.is_empty() => ok(filter_model(app).await),
        "list_categories" => ok(filterbase::list_categories(app, MODEL, Some("rules.rule"))),
        "list_network_select_options" | "list_port_select_options" => {
            let dir = mvc::models_dir();
            let doc = mvc::load_doc(app).ok()?;
            Some(reply(if request.action == "list_network_select_options" {
                filterbase::network_select_options(&dir, &doc)
            } else {
                filterbase::port_select_options(&dir, &doc)
            }))
        }
        "apply" => ok(filterbase::apply(app, post).await),
        "flush_inspect_cache" => {
            if !post {
                return ok(json!({"status": "error", "message": "Invalid request method"}));
            }
            mvc::configd(app, "!filter rule stats").await;
            ok(json!({"status": "ok"}))
        }
        "download_rules" => {
            if post {
                return Some(().into_response());
            }
            Some(csv_response(download_rules(app)))
        }
        "upload_rules" => {
            let payload = request.body.and_then(|body| body.get("payload")).and_then(Value::as_str);
            match (post, payload) {
                (true, Some(payload)) => ok(upload_rules(app, payload)),
                _ => ok(json!({"status": "failed"})),
            }
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// helpers

/// PHP `empty()` on a decoded value.
fn php_empty(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => true,
        Some(Value::Bool(flag)) => !flag,
        Some(Value::String(text)) => text.is_empty() || text == "0",
        Some(Value::Number(number)) => number.as_f64() == Some(0.0),
        Some(Value::Array(items)) => items.is_empty(),
        Some(Value::Object(map)) => map.is_empty(),
    }
}

pub(super) fn text_of(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::Bool(true)) => "1".into(),
        _ => String::new(),
    }
}

fn list_of(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Array(items)) => items.iter().map(|item| text_of(Some(item))).filter(|item| !item.is_empty()).collect(),
        other => text_of(other).split(',').map(str::trim).filter(|item| !item.is_empty()).map(str::to_string).collect(),
    }
}

pub(super) fn is_ip(value: &str) -> bool {
    value.parse::<IpAddr>().is_ok()
}

pub(super) fn is_subnet(value: &str) -> bool {
    let Some((addr, bits)) = value.split_once('/') else { return false };
    let Ok(ip) = addr.parse::<IpAddr>() else { return false };
    let Ok(bits) = bits.parse::<u8>() else { return false };
    bits <= if ip.is_ipv4() { 32 } else { 128 }
}

fn leaf(children: &[(String, NodeValue)], name: &str) -> String {
    children
        .iter()
        .find(|(key, _)| key == name)
        .and_then(|(_, value)| match value {
            NodeValue::Leaf(text) => Some(text.clone()),
            _ => None,
        })
        .unwrap_or_default()
}

/// Interface group sequences (`ifgroupentry` ifname -> sequence) for rule priorities.
fn group_sequences(dir: &std::path::Path, doc: &Document) -> BTreeMap<String, i64> {
    mvc::model_rows(dir, doc, "OPNsense/Firewall/Group.xml", "ifgroupentry")
        .into_iter()
        .filter_map(|(_, fields)| {
            let sequence = fields.get("sequence")?.trim().to_string();
            (!sequence.is_empty()).then(|| (fields.get("ifname").cloned().unwrap_or_default(), sequence.parse().unwrap_or(0)))
        })
        .collect()
}

/// `FilterRuleContainerField::getPriority()`.
fn priority(doc: &Document, groups: &BTreeMap<String, i64>, interface: &str, interfacenot: &str) -> i64 {
    let list: Vec<&str> = interface.split(',').filter(|item| !item.is_empty()).collect();
    if list.len() != 1 || !(interfacenot.is_empty() || interfacenot == "0") {
        return 200_000;
    }
    let is_group = doc
        .root
        .child("interfaces")
        .and_then(|node| node.child(list[0]))
        .and_then(|node| node.child("type"))
        .is_some_and(|kind| kind.text() == "group");
    if is_group {
        return 300_000 + groups.get(list[0]).copied().unwrap_or(0);
    }
    400_000
}

fn sort_order(prio: i64, sequence: &str) -> String {
    format!("{prio}.0{:06}", sequence.trim().parse::<i64>().unwrap_or(0))
}

// ---------------------------------------------------------------------------
// search

/// `searchRuleAction`.
pub async fn search_rule(app: &App, request: &Value) -> Value {
    let dir = mvc::models_dir();
    let (model, doc) = match (mvc::load_model(&dir, MODEL), mvc::load_doc(app)) {
        (Ok(model), Ok(doc)) => (model, doc),
        (Err(message), _) | (_, Err(message)) => return json!({"total": 0, "rowCount": 0, "current": 1, "rows": [], "errorMessage": message}),
    };
    let show_all = !php_empty(request.get("show_all"));
    let configd_rules = mvc::configd_json(app, "filter list non_mvc_rules").await;
    let stats = if show_all { mvc::configd_json(app, "filter rule stats").await } else { None };
    let mut clauses: Vec<Vec<String>> = Vec::new();
    for token in mvc::request_str(request, "searchPhrase").split_whitespace() {
        if show_all && is_ip(token) {
            let mut alternatives = vec![token.to_string()];
            let found = mvc::configdp(app, "filter find_table_references", &[token]).await;
            if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(found.trim()) {
                alternatives.extend(list_of(map.get("matches")));
            }
            clauses.push(alternatives);
        } else {
            clauses.push(vec![token.to_string()]);
        }
    }
    let mut env = Env::new(dir.clone(), &doc);
    let metas = mvc::item_meta(&dir, MODEL, "rules.rule");
    env.prefetch(app, &metas).await;
    search_records(&env, &model, request, configd_rules, stats, clauses)
}

/// The synchronous part of `searchRuleAction`, fed with the configd replies.
fn search_records(env: &Env, model: &Model, request: &Value, configd_rules: Option<Value>, stats: Option<Value>, clauses: Vec<Vec<String>>) -> Value {
    let doc = env.doc;
    let view = ItemView::new(env, model, MODEL, "rules.rule");
    let groups = group_sequences(&env.dir, doc);
    let bound = model.bind(doc);
    let items: Vec<ArrayItem> = model.array(&bound, "rules.rule").cloned().unwrap_or_default();
    let mut records: Vec<Map<String, Value>> = items
        .iter()
        .map(|item| {
            let mut row = view.row(env, &item.uuid, &item.children);
            // BaseListField::getDescription() of an empty value is "" (no `%field`), even when the blank option has a label
            let blank: Vec<String> = row.iter().filter(|(key, value)| !key.starts_with('%') && value.as_str() == Some("")).map(|(key, _)| format!("%{key}")).collect();
            for key in blank {
                row.shift_remove(&key);
            }
            let prio = priority(doc, &groups, &leaf(&item.children, "interface"), &leaf(&item.children, "interfacenot"));
            row.insert("sort_order".into(), json!(sort_order(prio, &leaf(&item.children, "sequence"))));
            row.insert("prio_group".into(), json!(prio.to_string()));
            row
        })
        .collect();
    if let Some(Value::Array(extra)) = configd_rules {
        records.extend(extra.into_iter().filter_map(|row| match row {
            Value::Object(map) => Some(map),
            _ => None,
        }));
    }
    let categories = list_of(request.get("category"));
    let interfaces_filter: Option<Vec<String>> = request.get("interface").map(|value| {
        let mut list = list_of(Some(value));
        if !list.is_empty() {
            for (_, fields) in mvc::model_rows(&env.dir, doc, "OPNsense/Firewall/Group.xml", "ifgroupentry") {
                let members: Vec<&str> = fields.get("members").map(|m| m.split(',').collect()).unwrap_or_default();
                if members.iter().any(|member| list.iter().any(|item| item == member)) {
                    list.push(fields.get("ifname").cloned().unwrap_or_default());
                }
            }
        }
        list
    });
    let legacy = legacy_field_map(env);
    let meta = Meta::new(&env.dir, doc);
    let stats = stats.and_then(|value| match value {
        Value::Object(map) => Some(map),
        _ => None,
    });
    let mut filter = |record: &mut Map<String, Value>| -> bool {
        let r_categories = list_of(record.get("categories"));
        let is_cat = categories.is_empty() || r_categories.iter().any(|cat| categories.contains(cat));
        let rule_interfaces = list_of(record.get("interface"));
        let is_if = match &interfaces_filter {
            None => true,
            Some(_) if php_empty(record.get("interface")) => true,
            Some(wanted) if !php_empty(record.get("interfacenot")) => !rule_interfaces.iter().any(|item| wanted.contains(item)),
            Some(wanted) if wanted.is_empty() && rule_interfaces.len() != 1 => true,
            Some(wanted) => rule_interfaces.iter().any(|item| wanted.contains(item)),
        };
        if !is_cat || !is_if {
            return false;
        }
        if !php_empty(record.get("legacy")) {
            for (topic, map) in &legacy {
                if php_empty(record.get(topic.as_str())) {
                    continue;
                }
                let translated = text_of(record.get(topic.as_str()))
                    .split(',')
                    .map(|item| map.get(item).cloned().unwrap_or_else(|| item.to_string()))
                    .collect::<Vec<_>>()
                    .join(",");
                record.insert(topic.clone(), Value::String(translated));
            }
        }
        let uuid = text_of(record.get("uuid"));
        if let Some(found) = stats.as_ref().and_then(|stats| stats.get(&uuid)).and_then(Value::as_object) {
            for (key, value) in found {
                record.insert(key.clone(), value.clone());
            }
        }
        record.insert("category_colors".into(), meta.category_colors(&r_categories));
        for field in ["source_net", "source_port", "destination_net", "destination_port"] {
            if !php_empty(record.get(field)) {
                record.insert(format!("alias_meta_{field}"), meta.networks(&text_of(record.get(field))));
            }
        }
        true
    };
    mvc::recordset_search(records, request, Some("sort_order"), &mut filter, Some(clauses))
}

/// `getLegacyFieldMap()`: translations applied to legacy/internal rules.
fn legacy_field_map(env: &Env) -> Vec<(String, BTreeMap<String, String>)> {
    let categories: BTreeMap<String, String> = mvc::model_rows(&env.dir, env.doc, "OPNsense/Firewall/Category.xml", "categories.category")
        .into_iter()
        .map(|(uuid, fields)| (uuid, fields.get("name").cloned().unwrap_or_default()))
        .collect();
    let interface: BTreeMap<String, String> = interfaces(env.doc).into_iter().map(|(key, node)| { let label = mvc::if_descr(&key, &node); (key, label) }).collect();
    let pairs = |list: &[(&str, &str)]| list.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<BTreeMap<_, _>>();
    vec![
        ("category".into(), categories),
        ("interface".into(), interface),
        ("%action".into(), pairs(&[("block", "Block"), ("pass", "Pass"), ("reject", "Reject")])),
        ("%direction".into(), pairs(&[("in", "In"), ("out", "Out"), ("any", "Any")])),
        ("%ipprotocol".into(), pairs(&[("inet", "IPv4"), ("inet6", "IPv6"), ("inet46", "")])),
    ]
}

// ---------------------------------------------------------------------------
// get / write

/// `FilterBaseController::getAction` (filter, npt, one_to_one): the whole
/// Filter model, each rule as its own controller's `get_rule` builds it.
pub(super) async fn filter_model(app: &App) -> Value {
    let mut base = crate::areas::system::container(app, MODEL, "filter");
    for section in ["rules", "snatrules", "npt", "onetoone"] {
        let uuids: Vec<String> = base["filter"][section]["rule"].as_object().map(|map| map.keys().cloned().collect()).unwrap_or_default();
        for uuid in uuids {
            let node = if section == "rules" { get_rule(app, Some(&uuid), None).await } else { super::nat::section_rule(app, section, &uuid).await };
            if let Ok(Value::Object(mut map)) = serde_json::to_value(node) {
                if let Some(rule) = map.shift_remove("rule") {
                    base["filter"][section]["rule"][&uuid] = rule;
                }
            }
        }
    }
    base
}

async fn get_rule(app: &App, uuid: Option<&str>, fetchmode: Option<&str>) -> ONode {
    let uuid = uuid.filter(|uuid| !uuid.is_empty());
    let mut result = RULES.get(app, uuid).await;
    let Ok(loaded) = RULES.load(app) else { return result };
    let items = RULES.items(&loaded);
    if let ONode::M(pairs) = &mut result {
        if let Some((_, rule)) = pairs.iter_mut().find(|(key, _)| key == "rule") {
            match uuid.and_then(|uuid| items.iter().find(|item| item.uuid == uuid)) {
                Some(item) => {
                    let groups = group_sequences(&loaded.dir, &loaded.doc);
                    let prio = priority(&loaded.doc, &groups, &leaf(&item.children, "interface"), &leaf(&item.children, "interfacenot"));
                    rule.set("sort_order", ONode::s(sort_order(prio, &leaf(&item.children, "sequence"))));
                    rule.set("prio_group", ONode::s(prio.to_string()));
                }
                None if uuid.is_none() => rule.set("sequence", ONode::s(next_sequence(&items).to_string())),
                None => {}
            }
        }
    }
    if let ONode::M(pairs) = &mut result {
        if let Some((_, rule)) = pairs.iter_mut().find(|(key, _)| key == "rule") {
            php_list_quirks(rule, std::fs::read_to_string("/etc/protocols").ok().as_deref());
        }
    }
    filterbase::copy_sequence(app, RULES, result, fetchmode)
}

/// Details of PHP's list fields the shared node renderer does not reproduce:
/// an `<OptionValues>` entry without text is labelled with its key, an empty
/// option list encodes as `[]`, and `ProtocolField` reads `/etc/protocols`.
fn php_list_quirks(rule: &mut ONode, protocols: Option<&str>) {
    let ONode::M(fields) = rule else { return };
    for (name, node) in fields.iter_mut() {
        let ONode::M(options) = node else { continue };
        if options.is_empty() {
            *node = ONode::V(json!([]));
            continue;
        }
        for (key, entry) in options.iter_mut() {
            if key.is_empty() {
                continue;
            }
            if let Some(ONode::V(Value::String(label))) = entry.get("value") {
                if label.is_empty() {
                    entry.set("value", ONode::s(key.clone()));
                }
            }
        }
        if name == "protocol" {
            if let Some(text) = protocols {
                let selected = options
                    .iter()
                    .find(|(_, entry)| matches!(entry.get("selected"), Some(ONode::V(Value::Number(n))) if n.as_i64() == Some(1)))
                    .map(|(key, _)| key.clone())
                    .unwrap_or_default();
                *node = protocol_options(text, &selected);
            }
        }
    }
}

/// `ProtocolField::actionPostLoadingEvent()` for the filter's protocol (Required, `TCP/UDP` added).
fn protocol_options(etc_protocols: &str, selected: &str) -> ONode {
    let ipv6_ext = ["IPV6-ROUTE", "IPV6-FRAG", "IPV6-OPTS", "IPV6-NONXT", "MOBILITY-HEADER"];
    let prio_set = ["TCP", "UDP", "TCP/UDP", "ICMP", "ESP", "AH", "GRE", "IGMP", "PIM", "OSPF"];
    let mut list: Vec<(String, String)> = Vec::new();
    for line in etc_protocols.lines() {
        if line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() >= 4 && parts[1].parse::<i64>().unwrap_or(0) > 0 {
            let protocol = parts[0].to_uppercase();
            if ipv6_ext.contains(&protocol.as_str()) {
                continue;
            }
            match list.iter_mut().find(|(key, _)| *key == protocol) {
                Some(slot) => slot.1 = protocol.clone(),
                None => list.push((protocol.clone(), protocol)),
            }
        }
    }
    if !list.iter().any(|(key, _)| key == "TCP/UDP") {
        list.push(("TCP/UDP".into(), "TCP/UDP".into()));
    }
    list.sort_by(|a, b| natcmp(&a.1, &b.1));
    let mut ordered: Vec<(String, String)> = vec![("any".into(), "any".into())];
    for prio in prio_set {
        if let Some(index) = list.iter().position(|(key, _)| key == prio) {
            ordered.push(list.remove(index));
        }
    }
    ordered.extend(list);
    ONode::M(
        ordered
            .into_iter()
            .map(|(key, label)| {
                let on = i32::from(key == selected);
                (key, ONode::M(vec![("value".into(), ONode::s(label)), ("selected".into(), ONode::V(json!(on)))]))
            })
            .collect(),
    )
}

/// `FilterSequenceField::applyDefault()`: highest sequence (at least 1) + 100.
fn next_sequence(items: &[ArrayItem]) -> i64 {
    items.iter().map(|item| leaf(&item.children, "sequence").trim().parse::<i64>().unwrap_or(0)).fold(1, i64::max) + 100
}

/// `TrafficShaper::fetchAllTargets()`: uuid -> pipe/queue.
pub(super) fn shaper_targets(dir: &std::path::Path, doc: &Document) -> BTreeMap<String, &'static str> {
    let mut targets = BTreeMap::new();
    for (uuid, _) in mvc::model_rows(dir, doc, "OPNsense/TrafficShaper/TrafficShaper.xml", "pipes.pipe") {
        targets.insert(uuid, "pipe");
    }
    for (uuid, _) in mvc::model_rows(dir, doc, "OPNsense/TrafficShaper/TrafficShaper.xml", "queues.queue") {
        targets.insert(uuid, "queue");
    }
    targets
}

/// `Filter::performValidation()` for one filter rule (`rules.rule`), as `(field, message)`.
pub fn rule_messages(rule: &indexmap::IndexMap<String, String>, targets: &BTreeMap<String, &'static str>) -> Vec<(String, String)> {
    let get = |name: &str| rule.get(name).cloned().unwrap_or_default();
    let set = |name: &str| !get(name).is_empty();
    let int = |name: &str| get(name).trim().parse::<i64>().unwrap_or(0);
    let mut out: Vec<(String, String)> = Vec::new();
    let mut push = |field: &str, message: &str| out.push((field.to_string(), message.to_string()));
    let protocol = get("protocol");
    let port_proto = ["TCP", "UDP", "TCP/UDP"].contains(&protocol.as_str());
    if set("source_port") && !port_proto {
        push("source_port", "Source ports are only valid for tcp or udp type rules.");
    }
    if set("destination_port") && !port_proto {
        push("destination_port", "Destination ports are only valid for tcp or udp type rules.");
    }
    let ipprotocol = get("ipprotocol");
    for (field, label) in [("destination_net", "Destination"), ("source_net", "Source")] {
        let value = get(field);
        let family = if value.contains(':') { "inet6" } else { "inet" };
        if (is_subnet(&value) || is_ip(&value)) && family != ipprotocol {
            push(field, &format!("{label} address type should match selected TCP/IP protocol version."));
        }
    }
    for field in ["source_net", "destination_net"] {
        let value = get(field);
        if value.contains(',') && value.split(',').any(|item| item == "any") {
            push(field, "Any can not be combined with other aliases");
        }
    }
    if set("icmptype") && protocol != "ICMP" {
        push("icmptype", "Option only applies to ICMP packets");
    }
    if set("icmp6type") && protocol != "IPV6-ICMP" {
        push("icmp6type", "Option only applies to IPV6-ICMP packets");
    }
    if get("source_net").contains(',') && get("source_not") == "1" {
        push("source_not", "Inverting sources is only allowed for single targets to avoid mis-interpretations");
    }
    if get("destination_net").contains(',') && get("destination_not") == "1" {
        push("destination_net", "Inverting destinations is only allowed for single targets to avoid mis-interpretations");
    }
    let truthy = |name: &str| !get(name).is_empty() && get(name) != "0";
    if truthy("interfacenot") && (get("interface").split(',').count() != 1 || get("interface").is_empty()) {
        push("interfacenot", "Inverting interfaces is only allowed for single targets to avoid mis-interpretations");
    }
    if !["TCP", "TCP/UDP"].contains(&protocol.as_str()) {
        for field in ["statetimeout", "max-src-conn", "tcpflags1", "tcpflags2", "tcpflags_any", "max-src-conn-rate", "max-src-conn-rates", "overload"] {
            if truthy(field) {
                push(field, "Invalid option for other than TCP protocol choices.");
            }
        }
    }
    let start = get("adaptivestart");
    let end = get("adaptiveend");
    if !truthy("max") && (start == "0" || end == "0") {
        push("max", "Disabling adaptive timeouts is only supported in \".\n                                    \"combination with a configured maximum number of states for the same rule.");
    } else if (start == "0") ^ (end == "0") {
        push("adaptivestart", "Adaptive timeouts must be disabled together.");
    } else if truthy("adaptivestart") ^ truthy("adaptiveend") {
        push("adaptivestart", "The adaptive timouts values must be set together.");
    } else if set("max") && set("adaptiveend") && int("max") > int("adaptiveend") {
        push("adaptiveend", "The value of adaptive.end must be greater than the Max states value.");
    } else if set("adaptivestart") && set("adaptiveend") && int("adaptivestart") > int("adaptiveend") {
        push("adaptiveend", "The value of adaptive.end must be greater than adaptive.start value.");
    }
    if get("statetype") == "none" {
        for field in ["statetimeout", "max", "max-src-states", "max-src-nodes", "adaptivestart", "adaptiveend", "max-src-conn"] {
            if truthy(field) {
                push(field, "Invalid option when statetype is none.");
            }
        }
    }
    if truthy("max-src-conn-rate") ^ truthy("max-src-conn-rates") {
        let field = if truthy("max-src-conn-rate") { "max-src-conn-rates" } else { "max-src-conn-rate" };
        push(field, "Need to specify both a number of connections and a time interval.");
    }
    if truthy("tcpflags1") && !truthy("tcpflags2") {
        push("tcpflags2", "If you specify TCP flags that should be set you should specify out of which flags as well.");
    }
    if set("tcpflags1") && set("tcpflags2") && truthy("tcpflags_any") {
        push("tcpflags_any", "If you select any TCP flags, you cannot also select specific ones.");
    }
    if get("set-prio").is_empty() && !get("set-prio-low").is_empty() {
        push("set-prio-low", "Set priority for low latency and acknowledgements requires a set priority for normal packets.");
    }
    if truthy("shaper1") || truthy("shaper2") {
        if truthy("shaper2") && !truthy("shaper1") {
            push("shaper2", "A shaper is required when configuring one in the reverse direction.");
        } else if truthy("shaper2") {
            let first = targets.get(&get("shaper1")).copied().unwrap_or("-");
            let second = targets.get(&get("shaper2")).copied().unwrap_or("-");
            if first != second {
                push("shaper2", "Pipes and queues can not be combined.");
            }
        }
    }
    if set("divert-to") && get("action") != "pass" {
        push("divert-to", "Divert-to is only valid for pass rules.");
    }
    if set("gateway") && set("replyto") {
        push("replyto", "You can not assign a reply-to destination to a rule that uses a gateway.");
    }
    out
}

pub(super) fn add_validation(validations: &mut Map<String, Value>, key: String, message: String) {
    match validations.get_mut(&key) {
        None => {
            validations.insert(key, Value::String(message));
        }
        Some(Value::String(existing)) => {
            if *existing != message {
                let first = existing.clone();
                validations.insert(key, json!([first, message]));
            }
        }
        Some(Value::Array(list)) => {
            if !list.iter().any(|item| item.as_str() == Some(&message)) {
                list.push(Value::String(message));
            }
        }
        Some(_) => {}
    }
}

/// `addBase`/`setBase` for `rules.rule`, with `Filter::performValidation()`.
fn write_rule(app: &App, uuid: Option<&str>, body: Option<&Value>) -> Value {
    let Some(posted) = body.and_then(|body| body.get("rule")).and_then(Value::as_object) else {
        return json!({"result": "failed"});
    };
    let _guard = app.inner.gate.lock().expect("lock");
    let dir = mvc::models_dir();
    let (model, mut doc) = match (mvc::load_model(&dir, MODEL), mvc::load_doc(app)) {
        (Ok(model), Ok(doc)) => (model, doc),
        (Err(message), _) | (_, Err(message)) => return json!({"result": "failed", "errorMessage": message}),
    };
    let bound = model.bind(&doc);
    let items: Vec<ArrayItem> = model.array(&bound, "rules.rule").cloned().unwrap_or_default();
    let base: Vec<(String, NodeValue)> = match uuid {
        Some(uuid) => match items.iter().find(|item| item.uuid == uuid) {
            Some(item) => item.children.clone(),
            None => return json!({"result": "failed"}),
        },
        None => model.new_item("rules.rule").map(|(_, children)| children).unwrap_or_default(),
    };
    let mut merged = mvc::leaves(&base, "");
    if uuid.is_none() {
        merged.insert("sequence".into(), next_sequence(&items).to_string());
    }
    for (key, value) in posted {
        merged.insert(key.clone(), text_of(Some(value)));
    }
    let mut payload = posted.clone();
    if uuid.is_none() && php_empty(payload.get("sequence")) {
        payload.insert("sequence".into(), json!(merged.get("sequence").cloned().unwrap_or_default()));
    }
    let request = json!({"rule": payload});
    let api = crate::grid::ArrayApi { items: "rules.rule", key: "rule" };
    let mut result = match uuid {
        Some(uuid) => api.set(&model, &mut doc, uuid, &request),
        None => api.add(&model, &mut doc, &request),
    };
    let own = rule_messages(&merged, &shaper_targets(&dir, &doc));
    if !own.is_empty() {
        let mut validations = result.get("validations").and_then(Value::as_object).cloned().unwrap_or_default();
        for (field, message) in own {
            add_validation(&mut validations, format!("rule.{field}"), message);
        }
        return json!({"result": "failed", "validations": validations});
    }
    if result.get("result").and_then(Value::as_str) != Some("saved") {
        return result;
    }
    if let Err(message) = mvc::store_doc(app, &doc) {
        return json!({"result": "failed", "errorMessage": message});
    }
    if uuid.is_some() {
        if let Some(obj) = result.as_object_mut() {
            obj.shift_remove("uuid");
        }
    }
    result
}

fn move_rule_before(app: &App, selected: &str, target: &str) -> Value {
    let dir = mvc::models_dir();
    let Ok(doc) = mvc::load_doc(app) else { return json!({"status": "error"}) };
    let groups = group_sequences(&dir, &doc);
    let group_of = |children: &[(String, NodeValue)]| priority(&doc, &groups, &leaf(children, "interface"), &leaf(children, "interfacenot")).to_string();
    match filterbase::move_before(app, RULES, selected, target, "sequence", Some(&group_of)) {
        Ok(value) => value,
        Err(message) => filterbase::user_error(&message, "Filter"),
    }
}

/// `getInterfaceListAction`.
fn interface_list(app: &App) -> ONode {
    let doc = mvc::load_doc(app).ok();
    let mut groups: Vec<(String, String)> = Vec::new();
    let mut ifaces: Vec<(String, String)> = Vec::new();
    if let Some(doc) = &doc {
        for (key, node) in interfaces(doc) {
            if key == "lo0" {
                continue;
            }
            let label = node.child("descr").map(|d| d.text()).filter(|d| !d.is_empty()).unwrap_or_else(|| key.to_uppercase());
            if node.child("type").map(|t| t.text()).as_deref() == Some("group") {
                groups.push((key, label));
            } else {
                ifaces.push((key, label));
            }
        }
    }
    groups.sort_by(|a, b| natcmp(&a.1, &b.1));
    ifaces.sort_by(|a, b| natcmp(&a.1, &b.1));
    let item = |value: &str, label: &str, kind: &str| json!({"value": value, "label": label, "type": kind});
    let section = |label: &str, icon: &str, items: Vec<Value>| {
        ONode::M(vec![("label".into(), ONode::s(label)), ("icon".into(), ONode::s(icon)), ("items".into(), ONode::V(Value::Array(items)))])
    };
    ONode::M(vec![
        ("floating".into(), section("Floating", "fa fa-layer-group fa-fw text-primary", vec![item("__floating", "Floating", "floating")])),
        ("groups".into(), section("Groups", "fa fa-sitemap fa-fw text-warning", groups.iter().map(|(k, l)| item(k, l, "group")).collect())),
        ("interfaces".into(), section("Interfaces", "fa fa-ethernet fa-fw text-info", ifaces.iter().map(|(k, l)| item(k, l, "interface")).collect())),
        ("any".into(), section("Any", "fa fa-globe-europe fa-fw", vec![item("__any", "All rules", "any")])),
    ])
}

// ---------------------------------------------------------------------------
// CSV

/// PHP `fputcsv($stream, $record, ';', '"', '\\')`.
fn csv_line(fields: &[String]) -> String {
    let mut out = Vec::new();
    for field in fields {
        let needs = field.chars().any(|ch| matches!(ch, ';' | '"' | '\n' | '\r' | '\t' | ' ' | '\\'));
        if needs {
            out.push(format!("\"{}\"", field.replace('"', "\"\"")));
        } else {
            out.push(field.clone());
        }
    }
    out.join(";") + "\n"
}

fn csv_response(body: String) -> Response {
    ([(header::CONTENT_TYPE, "text/csv"), (header::PRAGMA, "no-cache"), (header::EXPIRES, "0")], body).into_response()
}

/// `downloadRulesAction`: rules as `;` CSV without the volatile fields, categories and overload by name.
fn download_rules(app: &App) -> String {
    let dir = mvc::models_dir();
    let (Ok(model), Ok(doc)) = (mvc::load_model(&dir, MODEL), mvc::load_doc(app)) else { return String::new() };
    let categories: BTreeMap<String, String> = mvc::model_rows(&dir, &doc, "OPNsense/Firewall/Category.xml", "categories.category")
        .into_iter()
        .map(|(uuid, fields)| (uuid, fields.get("name").cloned().unwrap_or_default()))
        .collect();
    let aliases: BTreeMap<String, String> = mvc::model_rows(&dir, &doc, "OPNsense/Firewall/Alias.xml", "aliases.alias")
        .into_iter()
        .map(|(uuid, fields)| (uuid, fields.get("name").cloned().unwrap_or_default()))
        .collect();
    let bound = model.bind(&doc);
    let items = model.array(&bound, "rules.rule").cloned().unwrap_or_default();
    let mut out = String::new();
    for (index, item) in items.iter().enumerate() {
        let mut header = vec!["@uuid".to_string()];
        let mut row = vec![item.uuid.clone()];
        for (name, value) in &item.children {
            if name == "sort_order" || name == "prio_group" {
                continue;
            }
            let NodeValue::Leaf(text) = value else { continue };
            let text = match name.as_str() {
                "categories" if !text.is_empty() => text.split(',').filter_map(|uuid| categories.get(uuid).cloned()).collect::<Vec<_>>().join(","),
                "overload" => aliases.get(text).cloned().unwrap_or_else(|| text.clone()),
                _ => text.clone(),
            };
            header.push(name.clone());
            row.push(text);
        }
        if index == 0 {
            out.push_str(&csv_line(&header));
        }
        out.push_str(&csv_line(&row));
    }
    out
}

/// PHP `fgetcsv` with the separator detected from the header (`,` or `;`).
fn parse_csv(payload: &str) -> (Vec<String>, Vec<Vec<String>>) {
    let first_comma = payload.find(',').unwrap_or(usize::MAX);
    let first_semi = payload.find(';').unwrap_or(usize::MAX);
    let sep = if first_comma < first_semi { ',' } else { ';' };
    let mut lines: Vec<Vec<String>> = Vec::new();
    let mut field = String::new();
    let mut line: Vec<String> = Vec::new();
    let mut quoted = false;
    let mut chars = payload.chars().peekable();
    while let Some(ch) = chars.next() {
        if quoted {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    field.push('"');
                    chars.next();
                } else {
                    quoted = false;
                }
            } else {
                field.push(ch);
            }
        } else if ch == '"' {
            quoted = true;
        } else if ch == sep {
            line.push(std::mem::take(&mut field));
        } else if ch == '\n' || ch == '\r' {
            if ch == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            line.push(std::mem::take(&mut field));
            lines.push(std::mem::take(&mut line));
        } else {
            field.push(ch);
        }
    }
    if !field.is_empty() || !line.is_empty() {
        line.push(field);
        lines.push(line);
    }
    let mut iter = lines.into_iter().filter(|line| !(line.len() == 1 && line[0].is_empty()));
    let heading = iter.next().unwrap_or_default();
    (heading, iter.collect())
}

fn is_uuid_v4(value: &str) -> bool {
    let bytes = value.as_bytes();
    mvc::looks_like_uuid(value) && value == value.to_lowercase() && bytes.get(14) == Some(&b'4') && matches!(bytes.get(19), Some(b'8' | b'9' | b'a' | b'b'))
}

/// `uploadRulesAction` (`importCsv('rules.rule', payload, ['@uuid'], ...)`).
fn upload_rules(app: &App, payload: &str) -> Value {
    let (heading, lines) = parse_csv(payload);
    let mut data: Vec<Option<BTreeMap<String, String>>> = lines
        .into_iter()
        .map(|line| Some(line.into_iter().enumerate().filter_map(|(idx, value)| heading.get(idx).map(|key| (key.clone(), value))).collect()))
        .collect();
    let _guard = app.inner.gate.lock().expect("lock");
    let dir = mvc::models_dir();
    let (Ok(model), Ok(doc)) = (mvc::load_model(&dir, MODEL), mvc::load_doc(app)) else {
        return json!({"status": "failed"});
    };
    let categories: BTreeMap<String, String> = mvc::model_rows(&dir, &doc, "OPNsense/Firewall/Category.xml", "categories.category")
        .into_iter()
        .map(|(uuid, fields)| (fields.get("name").cloned().unwrap_or_default(), uuid))
        .collect();
    let aliases: BTreeMap<String, String> = mvc::model_rows(&dir, &doc, "OPNsense/Firewall/Alias.xml", "aliases.alias")
        .into_iter()
        .map(|(uuid, fields)| (fields.get("name").cloned().unwrap_or_default(), uuid))
        .collect();
    let targets = shaper_targets(&dir, &doc);
    let mut response: Option<Value> = None;
    for _ in 0..2 {
        let mut working = doc.clone();
        let mut bound = model.bind(&working);
        let mut items: Vec<ArrayItem> = model.array(&bound, "rules.rule").cloned().unwrap_or_default();
        let mut validations: Vec<Value> = Vec::new();
        let (mut inserted, mut updated) = (0, 0);
        let mut uuids = Map::new();
        let mut touched: Vec<(String, usize)> = Vec::new();
        for (idx, record) in data.iter().enumerate() {
            let Some(record) = record else { continue };
            let wanted = record.get("@uuid").cloned().unwrap_or_default();
            if !wanted.is_empty() && !is_uuid_v4(&wanted) {
                validations.push(json!({"sequence": idx, "field": "@uuid", "message": format!("Invalid UUID offered ({wanted})")}));
                continue;
            }
            let mut record = record.clone();
            if let Some(cats) = record.get("categories").filter(|c| !c.is_empty()).cloned() {
                let mapped: Vec<String> = cats.split(',').filter_map(|name| categories.get(name).cloned()).collect();
                record.insert("categories".into(), mapped.join(","));
            }
            if let Some(name) = record.get("overload").filter(|c| !c.is_empty()).cloned() {
                if let Some(uuid) = aliases.get(&name) {
                    record.insert("overload".into(), uuid.clone());
                }
            }
            record.remove("sort_order");
            record.remove("prio_group");
            let position = if wanted.is_empty() { None } else { items.iter().position(|item| item.uuid == wanted) };
            let index = match position {
                Some(index) => {
                    updated += 1;
                    index
                }
                None => {
                    inserted += 1;
                    let Ok((fresh, mut children)) = model.new_item("rules.rule") else { continue };
                    let next = next_sequence(&items).to_string();
                    if let Some((_, NodeValue::Leaf(text))) = children.iter_mut().find(|(key, _)| key == "sequence") {
                        *text = next;
                    }
                    let uuid = if wanted.is_empty() { fresh } else { wanted.clone() };
                    items.push(ArrayItem { uuid, children });
                    items.len() - 1
                }
            };
            for (name, value) in &record {
                if let Some((_, NodeValue::Leaf(text))) = items[index].children.iter_mut().find(|(key, _)| key == name) {
                    *text = value.clone();
                }
            }
            uuids.insert(items[index].uuid.clone(), json!(idx));
            touched.push((items[index].uuid.clone(), idx));
        }
        let _ = model.replace_items(&mut bound, "rules.rule", items.clone());
        model.fill_auto_numbers(&mut bound);
        let catalog = opn_model::Catalog::from_document(&working);
        let mut seen = Vec::new();
        for issue in model.validate_with(&bound, &catalog) {
            let Some(rest) = issue.reference.strip_prefix("rules.rule.") else { continue };
            if seen.contains(&issue.reference) {
                continue;
            }
            seen.push(issue.reference.clone());
            let uuid = rest.split('.').next().unwrap_or("");
            let field = rest.rsplit('.').next().unwrap_or("");
            validations.push(json!({"sequence": uuids.get(uuid).cloned().unwrap_or(Value::Null), "message": issue.message, "field": field}));
        }
        for (uuid, idx) in &touched {
            if let Some(item) = items.iter().find(|item| &item.uuid == uuid) {
                for (field, message) in rule_messages(&mvc::leaves(&item.children, ""), &targets) {
                    validations.push(json!({"sequence": idx, "message": message, "field": field}));
                }
            }
        }
        let result = json!({"validations": validations, "inserted": inserted, "updated": updated, "uuids": uuids});
        if response.is_none() {
            response = Some(result.clone());
        }
        if validations.is_empty() {
            if inserted > 0 || updated > 0 {
                model.write(&mut working, &bound);
                if mvc::store_doc(app, &working).is_err() {
                    return json!({"status": "failed"});
                }
            }
            break;
        }
        for idx in validations.iter().filter_map(|v| v.get("sequence").and_then(Value::as_u64)) {
            if let Some(slot) = data.get_mut(idx as usize) {
                *slot = None;
            }
        }
    }
    let mut response = response.unwrap_or_else(|| json!({}));
    if let Some(obj) = response.as_object_mut() {
        obj.insert("fieldnames".into(), json!(heading));
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::areas::firewall::mvc::tests::test_app;
    use crate::tests::{fake_configd, send};

    const LAN_RULE: &str = "1931f6bb-5120-4237-b5bf-6ca0611f558b";

    fn non_mvc(event: &str) -> &'static str {
        if event.starts_with("filter list non_mvc_rules") {
            include_str!("../../../testdata/firewall/rules/non_mvc_rules.json")
        } else if event.starts_with("filter rule stats") {
            include_str!("../../../testdata/firewall/rules/rule_stats.json")
        } else if event.starts_with("interface gateways list") {
            include_str!("../../../testdata/firewall/rules/gateways.json")
        } else if event.starts_with("filter list diverts") {
            "{}"
        } else {
            "OK"
        }
    }

    fn app_with_configd(expect: usize) -> (App, std::path::PathBuf, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
        let (_, dir) = test_app();
        let (socket, seen, _thread) = fake_configd(non_mvc, expect.max(40));
        let config = dir.join("config.xml");
        let model = opn_model::Model::parse(include_str!("../../../../../fixtures/Cron.xml")).unwrap();
        (App::with_socket(config, model, socket), dir, seen)
    }

    #[tokio::test]
    async fn search_merges_internal_rules_and_translates_them() {
        let (app, dir, seen) = app_with_configd(4);
        let found = send(&app, "POST", "/api/firewall/filter/search_rule", r#"{"current":1,"rowCount":500,"sort":{}}"#).await;
        assert_eq!(found["total"], 25, "{found}");
        let rows = found["rows"].as_array().unwrap();
        assert_eq!(rows[0]["description"], "Default deny / state violation rule");
        assert_eq!(rows[0]["%action"], "Block");
        let dhcp = rows.iter().find(|row| row["description"] == "allow access to DHCP server").unwrap();
        assert_eq!(dhcp["interface"], "LAN", "legacy interfaces are translated: {dhcp}");
        let lan = rows.iter().find(|row| row["uuid"] == LAN_RULE).unwrap();
        assert_eq!(lan["sort_order"], "400000.0000001");
        assert_eq!(lan["prio_group"], "400000");
        assert_eq!(lan["%source_net"], "LAN net");
        assert_eq!(lan["alias_meta_source_net"][0]["%value"], "LAN network");
        assert_eq!(lan["category_colors"], json!([]));
        assert!(lan.get("%tos").is_none(), "an empty value has no description: {lan}");
        assert!(seen.lock().unwrap().iter().any(|event| event.starts_with("filter list non_mvc_rules")));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn search_filters_by_interface_and_merges_stats_when_inspecting() {
        let (app, dir, _seen) = app_with_configd(6);
        let lan = send(&app, "POST", "/api/firewall/filter/search_rule", r#"{"current":1,"rowCount":500,"interface":"lan","show_all":"1"}"#).await;
        let rows = lan["rows"].as_array().unwrap();
        assert!(rows.iter().all(|row| row["interface"] == "lan" || row["interface"] == "LAN" || row["interface"].as_str().unwrap_or("").is_empty()), "{lan}");
        let rule = rows.iter().find(|row| row["uuid"] == LAN_RULE).unwrap();
        assert_eq!(rule["evaluations"], 2412, "{rule}");
        let floating = send(&app, "POST", "/api/firewall/filter/search_rule", r#"{"current":1,"rowCount":500,"interface":""}"#).await;
        assert!(!floating["rows"].as_array().unwrap().iter().any(|row| row["uuid"] == LAN_RULE), "{floating}");
        let phrase = send(&app, "POST", "/api/firewall/filter/search_rule", r#"{"current":1,"rowCount":500,"searchPhrase":"b40e3a78"}"#).await;
        assert_eq!(phrase["total"], 1, "{phrase}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn get_rule_reports_computed_order_and_copy_sequence() {
        let (app, dir, _seen) = app_with_configd(2);
        let got = send(&app, "GET", &format!("/api/firewall/filter/get_rule/{LAN_RULE}"), "").await;
        assert_eq!(got["rule"]["sort_order"], "400000.0000001", "{got}");
        assert_eq!(got["rule"]["action"]["pass"]["selected"], 1);
        assert_eq!(got["rule"]["gateway"]["Null4"]["value"], "Null4 - 127.0.0.1", "{got}");
        assert_eq!(got["rule"]["tcpflags1"]["syn"]["value"], "syn", "{got}");
        assert_eq!(got["rule"]["categories"], json!([]), "{got}");
        let copy = send(&app, "GET", &format!("/api/firewall/filter/get_rule/{LAN_RULE}?fetchmode=copy"), "").await;
        assert_eq!(copy["rule"]["sequence"], 111, "{copy}");
        let fresh = send(&app, "GET", "/api/firewall/filter/get_rule", "").await;
        assert_eq!(fresh["rule"]["sequence"], "111", "{fresh}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn rule_crud_applies_filter_model_validations() {
        let (app, dir) = test_app();
        let bad = send(
            &app,
            "POST",
            "/api/firewall/filter/add_rule",
            r#"{"rule":{"enabled":"0","interface":"lan","protocol":"any","destination_port":"80","source_net":"10.0.0.0/8","ipprotocol":"inet6","description":"agent-firewall-test"}}"#,
        )
        .await;
        assert_eq!(bad["result"], "failed", "{bad}");
        assert_eq!(bad["validations"]["rule.destination_port"], "Destination ports are only valid for tcp or udp type rules.");
        assert_eq!(bad["validations"]["rule.source_net"], "Source address type should match selected TCP/IP protocol version.");
        let added = send(
            &app,
            "POST",
            "/api/firewall/filter/add_rule",
            r#"{"rule":{"enabled":"0","interface":"lan","protocol":"TCP","destination_port":"80","description":"agent-firewall-test"}}"#,
        )
        .await;
        assert_eq!(added["result"], "saved", "{added}");
        let uuid = added["uuid"].as_str().unwrap().to_string();
        let log = send(&app, "POST", &format!("/api/firewall/filter/toggle_rule_log/{uuid}/1"), "{}").await;
        assert_eq!(log["status"], "ok");
        let toggled = send(&app, "POST", &format!("/api/firewall/filter/toggle_rule/{uuid}/0"), "{}").await;
        assert_eq!(toggled, json!({"result": "Disabled", "changed": false}));
        let moved = send(&app, "POST", &format!("/api/firewall/filter/move_rule_before/{uuid}/{LAN_RULE}"), "{}").await;
        assert_eq!(moved["status"], "ok", "{moved}");
        let got = send(&app, "GET", &format!("/api/firewall/filter/get_rule/{uuid}"), "").await;
        assert_eq!(got["rule"]["log"], "1");
        assert_eq!(got["rule"]["sequence"], "1", "moved before the first LAN rule: {got}");
        let lan = send(&app, "GET", &format!("/api/firewall/filter/get_rule/{LAN_RULE}"), "").await;
        assert_eq!(lan["rule"]["sequence"], "51", "{lan}");
        let csv = download_rules(&app);
        assert!(csv.starts_with("@uuid;enabled;statetype;"), "{csv}");
        assert!(csv.contains("agent-firewall-test"));
        let gone = send(&app, "POST", &format!("/api/firewall/filter/del_rule/{uuid}"), "{}").await;
        assert_eq!(gone["result"], "deleted");
        let get_del = send(&app, "GET", &format!("/api/firewall/filter/del_rule/{LAN_RULE}"), "").await;
        assert_eq!(get_del["result"], "failed");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn upload_round_trips_a_download() {
        let (app, dir) = test_app();
        let csv = "@uuid;enabled;interface;protocol;description\n;0;lan;any;agent-firewall-test\n;0;nope;any;bad interface\n";
        let result = send(&app, "POST", "/api/firewall/filter/upload_rules", &json!({"payload": csv}).to_string()).await;
        assert_eq!(result["inserted"], 2, "{result}");
        assert_eq!(result["validations"][0]["sequence"], 1, "{result}");
        assert_eq!(result["fieldnames"], json!(["@uuid", "enabled", "interface", "protocol", "description"]));
        let found = send(&app, "POST", "/api/firewall/filter/search_rule", r#"{"searchPhrase":"agent-firewall-test"}"#).await;
        assert_eq!(found["total"], 1, "the valid row was imported on the second pass: {found}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn protocol_list_follows_etc_protocols_like_php() {
        let etc = "# comment\nip\t0\tIP\t\t# internet protocol\nicmp\t1\tICMP\t\t# control\ntcp\t6\tTCP\t# tcp\nudp\t17\tUDP\t# udp\nipv6-frag\t44\tIPv6-Frag\t# frag\ndivert\t258\tDIVERT\t# divert\nah\t51\tAH\t# ah\n";
        let node = protocol_options(etc, "TCP");
        let text = serde_json::to_string(&node).unwrap();
        assert!(text.starts_with(r#"{"any":{"value":"any","selected":0},"TCP":{"value":"TCP","selected":1},"UDP":"#), "{text}");
        assert!(text.contains(r#""TCP/UDP":{"value":"TCP/UDP","selected":0},"ICMP""#), "{text}");
        assert!(text.ends_with(r#""AH":{"value":"AH","selected":0},"DIVERT":{"value":"DIVERT","selected":0}}"#), "{text}");
        assert!(!text.contains("IPV6-FRAG") && !text.contains(r#""IP""#), "{text}");
    }

    #[tokio::test]
    async fn interface_list_and_moves_between_types_are_refused() {
        let (app, dir) = test_app();
        let list = send(&app, "GET", "/api/firewall/filter/get_interface_list", "").await;
        assert_eq!(list["interfaces"]["items"], json!([{"value": "lan", "label": "LAN", "type": "interface"}]));
        assert_eq!(list["any"]["items"][0]["value"], "__any");
        let same = send(&app, "POST", &format!("/api/firewall/filter/move_rule_before/{LAN_RULE}/{LAN_RULE}"), "{}").await;
        assert_eq!(same["errorMessage"], "Cannot move to the same spot.");
        let bad_get = send(&app, "GET", &format!("/api/firewall/filter/move_rule_before/{LAN_RULE}/{LAN_RULE}"), "").await;
        assert_eq!(bad_get["status"], "error");
        let _ = std::fs::remove_dir_all(dir);
    }
}
