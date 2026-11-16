//! NAT controllers (26.7): `SourceNatController`, `DNatController`,
//! `OneToOneController` and `NptController`, plus the `FilterBaseController`
//! actions each of them inherits.

use std::collections::BTreeMap;

use axum::http::header;
use axum::response::{IntoResponse, Response};
use opn_model::{ArrayItem, Document, Model, NodeValue};
use serde_json::{json, Map, Value};

use super::filterbase::{self, Meta};
use super::mvc::{self, ok, reply, Ctl, Env, ItemView, ONode, Opt};
use crate::areas::Request;
use crate::App;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Snat,
    Dnat,
    OneToOne,
    Npt,
}

const SNAT: Ctl = Ctl { model: "OPNsense/Firewall/Filter.xml", path: "snatrules.rule", key: "rule" };
const DNAT: Ctl = Ctl { model: "OPNsense/Firewall/DNat.xml", path: "rule", key: "rule" };
const ONETOONE: Ctl = Ctl { model: "OPNsense/Firewall/Filter.xml", path: "onetoone.rule", key: "rule" };
const NPT: Ctl = Ctl { model: "OPNsense/Firewall/Filter.xml", path: "npt.rule", key: "rule" };

impl Kind {
    fn from(controller: &str) -> Option<Self> {
        Some(match controller {
            "source_nat" => Kind::Snat,
            "d_nat" => Kind::Dnat,
            "one_to_one" => Kind::OneToOne,
            "npt" => Kind::Npt,
            _ => return None,
        })
    }

    fn ctl(self) -> Ctl<'static> {
        match self {
            Kind::Snat => SNAT,
            Kind::Dnat => DNAT,
            Kind::OneToOne => ONETOONE,
            Kind::Npt => NPT,
        }
    }

    /// Fields the search decorates with `alias_meta_<field>`.
    fn alias_fields(self) -> &'static [&'static str] {
        match self {
            Kind::Snat => &["source_net", "source_port", "destination_net", "destination_port", "target", "target_port"],
            Kind::Dnat => &["source.network", "source.port", "destination.network", "destination.port", "target", "local-port"],
            Kind::OneToOne => &["source_net", "destination_net"],
            Kind::Npt => &[],
        }
    }
}

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    if request.module != "firewall" {
        return None;
    }
    let kind = Kind::from(request.controller)?;
    let ctl = kind.ctl();
    let post = !request.is_get;
    let invalid_method = || ok(json!({"status": "error", "message": "Invalid request method"}));
    match request.action {
        "list_categories" => ok(list_categories(app, kind)),
        "list_network_select_options" => {
            let doc = mvc::load_doc(app).ok()?;
            Some(reply(filterbase::network_select_options(&mvc::models_dir(), &doc)))
        }
        "list_port_select_options" => {
            let doc = mvc::load_doc(app).ok()?;
            Some(reply(filterbase::port_select_options(&mvc::models_dir(), &doc)))
        }
        "apply" => ok(filterbase::apply(app, post).await),
        // FilterBaseController::getAction: the whole Filter model.
        "get" if request.args.is_empty() && matches!(kind, Kind::Npt | Kind::OneToOne) => ok(super::rules::filter_model(app).await),
        "search_rule" => {
            let body = mvc::query_and_body(request.uri, request.body);
            ok(search(app, kind, &body).await)
        }
        "get_rule" => {
            let fetchmode = request.query("fetchmode");
            let got = get_rule(app, kind, request.arg(0)).await;
            Some(reply(copy_sequence(app, ctl, got, fetchmode.as_deref())))
        }
        "add_rule" | "set_rule" | "del_rule" if !post => ok(json!({"result": "failed"})),
        "add_rule" => ok(add_rule(app, kind, request)),
        "set_rule" => ok(set_rule(app, kind, request, request.arg(0).unwrap_or(""))),
        "del_rule" => ok(del(app, ctl, request.arg(0).unwrap_or(""))),
        "toggle_rule" if !post => ok(json!({"result": "failed"})),
        "toggle_rule" => {
            if kind == Kind::Dnat {
                ok(toggle_dnat(app, request.arg(0).unwrap_or(""), request.arg(1)))
            } else {
                ok(ctl.toggle(app, request.arg(0).unwrap_or(""), request.arg(1)))
            }
        }
        "move_rule_before" if !post => invalid_method(),
        "move_rule_before" => {
            ok(move_before(app, ctl, request.arg(0).unwrap_or(""), request.arg(1).unwrap_or("")))
        }
        "toggle_rule_log" if !post => invalid_method(),
        "toggle_rule_log" => {
            ok(toggle_log(app, ctl, request.arg(0).unwrap_or(""), request.arg(1).unwrap_or("")))
        }
        "download_rules" if request.is_get => Some(download_rules(app, kind)),
        "download_rules" => ok(Value::Null),
        "upload_rules" => ok(upload_rules(app, kind, post, request.body)),
        "get" if kind == Kind::Snat => Some(reply(snat_mode_get(app))),
        "set" if kind == Kind::Snat => ok(snat_mode_set(app, post, request.body)),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// helpers

fn leaf<'a>(children: &'a [(String, NodeValue)], name: &str) -> &'a str {
    children
        .iter()
        .find(|(key, _)| key == name)
        .and_then(|(_, value)| match value {
            NodeValue::Leaf(text) => Some(text.as_str()),
            _ => None,
        })
        .unwrap_or("")
}

fn sort_order(prio: i64, sequence: &str) -> String {
    format!("{prio}.0{:06}", sequence.trim().parse::<i64>().unwrap_or(0))
}

/// Category filter from the request (`category` as array or comma string).
fn requested_categories(body: &Value) -> Vec<String> {
    match body.get("category") {
        Some(Value::Array(items)) => items.iter().filter_map(|v| v.as_str().map(str::to_string)).filter(|v| !v.is_empty()).collect(),
        Some(Value::String(text)) => text.split(',').filter(|v| !v.is_empty()).map(str::to_string).collect(),
        _ => Vec::new(),
    }
}

/// Category name -> uuid, as `CategoryMapField` maps them.
fn category_ids(dir: &std::path::Path, doc: &Document) -> Vec<(String, String)> {
    mvc::model_rows(dir, doc, "OPNsense/Firewall/Category.xml", "categories.category")
        .into_iter()
        .map(|(uuid, fields)| (fields.get("name").cloned().unwrap_or_default(), uuid))
        .collect()
}

/// `CategoryMapField`: names in `category` -> comma separated uuids (in category order).
fn map_categories(ids: &[(String, String)], names: &str) -> String {
    let wanted: Vec<&str> = names.split(',').filter(|n| !n.is_empty()).collect();
    ids.iter().filter(|(name, _)| wanted.contains(&name.as_str())).map(|(_, uuid)| uuid.clone()).collect::<Vec<_>>().join(",")
}

/// DNat (legacy `nat/rule`) needs a few fields the generic view does not know.
fn patch_dnat_view(view: &mut ItemView, ids: &[(String, String)]) {
    view.options.insert("category".into(), ids.iter().map(|(name, _)| Opt { key: name.clone(), label: name.clone(), group: None }).collect());
    // ProtocolField with <ChangeCase>lower</ChangeCase>: lower-case keys, upper-case
    // labels, the priority protocols first and the rest in natural order.
    if let Some(options) = view.options.get_mut("protocol") {
        let mut rest: Vec<Opt> = options
            .iter()
            .filter(|opt| opt.key != "any" && !opt.key.is_empty())
            .map(|opt| {
                let key = opt.key.to_lowercase();
                let label = if opt.label.eq_ignore_ascii_case(&key) { key.to_uppercase() } else { opt.label.clone() };
                Opt { key, label, group: None }
            })
            .collect();
        rest.sort_by(|a, b| mvc::natcmp(&a.label, &b.label));
        let mut ordered = Vec::new();
        for prio in ["tcp", "udp", "tcp/udp", "icmp", "esp", "ah", "gre", "igmp", "pim", "ospf"] {
            if let Some(index) = rest.iter().position(|opt| opt.key == prio) {
                ordered.push(rest.remove(index));
            }
        }
        ordered.extend(rest);
        *options = ordered;
    }
}

struct Loaded {
    model: Model,
    doc: Document,
    dir: std::path::PathBuf,
}

fn load(app: &App, ctl: Ctl) -> Result<Loaded, String> {
    let dir = mvc::models_dir();
    let doc = mvc::load_doc(app)?;
    Ok(Loaded { model: mvc::load_model(&dir, ctl.model)?, doc, dir })
}

// `DNat.xml` mounts on `/nat/rule+`: the model engine binds it as PHP's
// legacy mapper (every `<rule>` directly under `<nat>`), so no wrapping is needed.

/// Load, change and (when `op` reports a change) store the config for one NAT model.
fn write(app: &App, ctl: Ctl, op: impl FnOnce(&Model, &mut Document) -> Value) -> Value {
    let _guard = app.inner.gate.lock().expect("lock");
    let loaded = match load(app, ctl) {
        Ok(loaded) => loaded,
        Err(message) => return json!({"result": "failed", "errorMessage": message}),
    };
    let mut doc = loaded.doc;
    let result = op(&loaded.model, &mut doc);
    let wrote = matches!(result.get("result").and_then(Value::as_str), Some("saved" | "deleted" | "Enabled" | "Disabled"))
        || result.get("status").and_then(Value::as_str) == Some("ok");
    if wrote && result.get("unchanged").is_none() {
        if let Err(message) = mvc::store_doc(app, &doc) {
            return json!({"result": "failed", "errorMessage": message});
        }
    }
    let mut result = result;
    if let Some(obj) = result.as_object_mut() {
        obj.shift_remove("unchanged");
    }
    result
}

fn api(ctl: Ctl<'static>) -> crate::grid::ArrayApi<'static> {
    crate::grid::ArrayApi { items: ctl.path, key: ctl.key }
}

fn add(app: &App, ctl: Ctl<'static>, body: Option<&Value>) -> Value {
    let body = body.cloned().unwrap_or_else(|| json!({}));
    if body.get(ctl.key).is_none() {
        return json!({"result": "failed"});
    }
    write(app, ctl, |model, doc| {
        let checks = model_checks(ctl, model, doc, None, &body);
        with_checks(api(ctl).add(model, doc, &body), ctl, checks)
    })
}

/// The rule as it would be stored: its current leaves (or a new item's
/// defaults) with the posted values over them, as `setNodes()` leaves it.
fn posted_leaves(ctl: Ctl<'static>, model: &Model, doc: &Document, uuid: Option<&str>, body: &Value) -> indexmap::IndexMap<String, String> {
    let bound = model.bind(doc);
    let base = match uuid {
        Some(uuid) => model.array(&bound, ctl.path).ok().and_then(|items| items.iter().find(|item| item.uuid == uuid).map(|item| item.children.clone())),
        None => model.new_item(ctl.path).ok().map(|(_, children)| children),
    }
    .unwrap_or_default();
    let mut merged = mvc::leaves(&base, "");
    fn flatten(value: &Value, prefix: &str, out: &mut indexmap::IndexMap<String, String>) {
        match value {
            Value::Object(map) => {
                for (key, inner) in map {
                    flatten(inner, &if prefix.is_empty() { key.clone() } else { format!("{prefix}.{key}") }, out);
                }
            }
            other => {
                out.insert(prefix.to_string(), super::rules::text_of(Some(other)));
            }
        }
    }
    if let Some(posted) = body.get(ctl.key) {
        flatten(posted, "", &mut merged);
    }
    merged
}

/// The model's own `performValidation()` for the rule being saved:
/// `Filter.php` for source NAT rules, `DNat.php` for destination NAT rules.
fn model_checks(ctl: Ctl<'static>, model: &Model, doc: &Document, uuid: Option<&str>, body: &Value) -> Vec<(String, String)> {
    let rule = posted_leaves(ctl, model, doc, uuid, body);
    if ctl.path == SNAT.path && ctl.model == SNAT.model {
        snat_messages(&rule)
    } else if ctl.path == DNAT.path && ctl.model == DNAT.model {
        dnat_messages(&rule)
    } else {
        Vec::new()
    }
}

/// Field validation first, then the model's messages, as PHP appends them;
/// any model message fails the save.
fn with_checks(result: Value, ctl: Ctl<'static>, checks: Vec<(String, String)>) -> Value {
    if checks.is_empty() {
        return result;
    }
    let mut validations = result.get("validations").and_then(Value::as_object).cloned().unwrap_or_default();
    for (field, message) in checks {
        super::rules::add_validation(&mut validations, format!("{}.{field}", ctl.key), message);
    }
    json!({"result": "failed", "validations": validations})
}

fn family_of(value: &str) -> &'static str {
    if value.contains(':') { "inet6" } else { "inet" }
}

fn is_address(value: &str) -> bool {
    super::rules::is_subnet(value) || super::rules::is_ip(value)
}

/// `Filter::performValidation()` for a `snatrules.rule`: the checks shared
/// with filter rules (fields a source NAT rule lacks are null there), then the
/// source NAT target checks.
pub(super) fn snat_messages(rule: &indexmap::IndexMap<String, String>) -> Vec<(String, String)> {
    let get = |name: &str| rule.get(name).cloned().unwrap_or_default();
    let mut out: Vec<(String, String)> = Vec::new();
    let mut push = |field: &str, message: &str| out.push((field.to_string(), message.to_string()));
    let protocol = get("protocol");
    let port_proto = ["TCP", "UDP", "TCP/UDP"].contains(&protocol.as_str());
    if !get("source_port").is_empty() && !port_proto {
        push("source_port", "Source ports are only valid for tcp or udp type rules.");
    }
    if !get("destination_port").is_empty() && !port_proto {
        push("destination_port", "Destination ports are only valid for tcp or udp type rules.");
    }
    let ipprotocol = get("ipprotocol");
    for (field, label) in [("destination_net", "Destination"), ("source_net", "Source")] {
        let value = get(field);
        if is_address(&value) && family_of(&value) != ipprotocol {
            push(field, &format!("{label} address type should match selected TCP/IP protocol version."));
        }
    }
    for field in ["source_net", "destination_net"] {
        let value = get(field);
        if value.contains(',') && value.split(',').any(|item| item == "any") {
            push(field, "Any can not be combined with other aliases");
        }
    }
    if get("source_net").contains(',') && get("source_not") == "1" {
        push("source_not", "Inverting sources is only allowed for single targets to avoid mis-interpretations");
    }
    if get("destination_net").contains(',') && get("destination_not") == "1" {
        push("destination_net", "Inverting destinations is only allowed for single targets to avoid mis-interpretations");
    }
    let target = get("target");
    if target == "any" {
        push("target", "Target address cannot be any.");
    }
    if is_address(&target) && family_of(&target) != ipprotocol {
        push("target", "Target address type should match selected TCP/IP protocol version.");
    }
    if !get("target_port").is_empty() && !port_proto {
        push("target_port", "Target ports are only valid for tcp or udp type rules.");
    }
    out
}

/// `DNat::performValidation()` for one rule.
pub(super) fn dnat_messages(rule: &indexmap::IndexMap<String, String>) -> Vec<(String, String)> {
    let get = |name: &str| rule.get(name).cloned().unwrap_or_default();
    // isEmpty(): PHP's empty() on the text ("0" is empty).
    let empty = |name: &str| {
        let value = get(name);
        value.is_empty() || value == "0"
    };
    let mut out: Vec<(String, String)> = Vec::new();
    let protocol = get("protocol");
    for port in ["source.port", "destination.port", "local-port"] {
        if !get(port).is_empty() && !["tcp", "udp", "tcp/udp"].contains(&protocol.as_str()) {
            out.push((port.to_string(), "Ports are only valid for TCP or UDP type rules.".to_string()));
        }
    }
    let ipprotocol = get("ipprotocol");
    for address in ["source.network", "destination.network", "target"] {
        let value = get(address);
        if is_address(&value) && ["inet", "inet6"].contains(&ipprotocol.as_str()) && ipprotocol != family_of(&value) {
            out.push((address.to_string(), "Address type should match selected TCP/IP protocol version.".to_string()));
        }
    }
    if !empty("nordr") && !empty("target") {
        out.push(("target".to_string(), "Target must be empty when No RDR is set.".to_string()));
    }
    if !empty("nordr") && !empty("local-port") {
        out.push(("local-port".to_string(), "Port must be empty when No RDR is set.".to_string()));
    }
    out
}

fn set(app: &App, ctl: Ctl<'static>, uuid: &str, body: Option<&Value>) -> Value {
    let body = body.cloned().unwrap_or_else(|| json!({}));
    let exists = load(app, ctl).map(|loaded| items(&loaded, ctl).iter().any(|item| item.uuid == uuid)).unwrap_or(false);
    if body.get(ctl.key).is_none() || !exists {
        return json!({"result": "failed"});
    }
    let mut result = write(app, ctl, |model, doc| {
        let checks = model_checks(ctl, model, doc, Some(uuid), &body);
        with_checks(api(ctl).set(model, doc, uuid, &body), ctl, checks)
    });
    if let Some(obj) = result.as_object_mut() {
        obj.shift_remove("uuid");
    }
    result
}

fn del(app: &App, ctl: Ctl<'static>, uuids: &str) -> Value {
    let result = write(app, ctl, |model, doc| api(ctl).del(model, doc, uuids));
    if result.get("errorMessage").and_then(Value::as_str) == Some("not found") {
        return json!({"result": "not found"});
    }
    result
}

/// Change one leaf of one item (`log`, `disabled`, `uuid` renames use `rename`).
fn update_item(app: &App, ctl: Ctl<'static>, uuid: &str, change: impl FnOnce(&mut ArrayItem) -> Value) -> Value {
    write(app, ctl, |model, doc| {
        let mut bound = model.bind(doc);
        let Ok(mut list) = model.array(&bound, ctl.path).cloned() else { return json!({"result": "failed"}) };
        let Some(item) = list.iter_mut().find(|item| item.uuid == uuid) else {
            return json!({"errorMessage": "Rule not found", "errorTitle": ""});
        };
        let result = change(item);
        if model.replace_items(&mut bound, ctl.path, list).is_err() {
            return json!({"result": "failed"});
        }
        model.write(doc, &bound);
        result
    })
}

fn set_leaf(item: &mut ArrayItem, name: &str, value: &str) {
    for (key, slot) in item.children.iter_mut() {
        if key == name {
            *slot = NodeValue::Leaf(value.to_string());
        }
    }
}

/// `toggleRuleLogBase`.
fn toggle_log(app: &App, ctl: Ctl<'static>, uuid: &str, log: &str) -> Value {
    update_item(app, ctl, uuid, |item| {
        set_leaf(item, "log", log);
        json!({"status": "ok"})
    })
}

/// `moveRuleBeforeBase` (sort key `sequence`), renumbering in steps of 50 when needed.
fn move_before(app: &App, ctl: Ctl<'static>, selected: &str, target: &str) -> Value {
    write(app, ctl, |model, doc| {
        let mut bound = model.bind(doc);
        let Ok(mut list) = model.array(&bound, ctl.path).cloned() else { return json!({"result": "failed"}) };
        let (Some(selected_index), true) = (list.iter().position(|i| i.uuid == selected), list.iter().any(|i| i.uuid == target)) else {
            return json!({"errorMessage": "Either source or destination is not a rule managed with this component", "errorTitle": ""});
        };
        let seq = |item: &ArrayItem| leaf(&item.children, "sequence").trim().parse::<f64>().unwrap_or(0.0);
        let mut order: Vec<usize> = (0..list.len()).collect();
        order.sort_by(|a, b| seq(&list[*a]).partial_cmp(&seq(&list[*b])).unwrap_or(std::cmp::Ordering::Equal));
        let step = 50.0;
        let mut new_key: Option<f64> = None;
        let mut prev: Option<usize> = None;
        for index in order {
            if list[index].uuid == target {
                let prev_seq = prev.map(|p| seq(&list[p])).unwrap_or(1.0);
                let distance = seq(&list[index]) - prev_seq;
                if distance > 2.0 {
                    new_key = Some((distance / 2.0).trunc() + prev_seq);
                    break;
                }
                let key = if prev.is_none() { 1.0 } else { prev_seq + step };
                new_key = Some(key);
                set_leaf(&mut list[index], "sequence", &num(key + step));
            } else if new_key.is_some() {
                if let Some(p) = prev {
                    if seq(&list[index]) < seq(&list[p]) {
                        let next = seq(&list[p]) + step;
                        set_leaf(&mut list[index], "sequence", &num(next));
                    }
                }
            }
            prev = Some(index);
        }
        let Some(key) = new_key else { return json!({"status": "ok", "unchanged": true}) };
        set_leaf(&mut list[selected_index], "sequence", &num(key));
        if model.replace_items(&mut bound, ctl.path, list).is_err() {
            return json!({"result": "failed"});
        }
        model.write(doc, &bound);
        json!({"status": "ok"})
    })
}

fn num(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{}", value as i64)
    } else {
        value.to_string()
    }
}

/// `setCopySequence`: a copy goes after the last rule (max sequence + 100).
fn copy_sequence(app: &App, ctl: Ctl<'static>, mut result: ONode, fetchmode: Option<&str>) -> ONode {
    if fetchmode != Some("copy") || result.get(ctl.key).is_none() {
        return result;
    }
    let max = load(app, ctl)
        .map(|loaded| items(&loaded, ctl).iter().map(|item| leaf(&item.children, "sequence").trim().parse::<i64>().unwrap_or(0)).max().unwrap_or(0))
        .unwrap_or(0);
    if let ONode::M(pairs) = &mut result {
        if let Some((_, rule)) = pairs.iter_mut().find(|(name, _)| name == ctl.key) {
            rule.set("sequence", ONode::V(json!(max + 100)));
        }
    }
    result
}

fn items(loaded: &Loaded, ctl: Ctl) -> Vec<ArrayItem> {
    let bound = loaded.model.bind(&loaded.doc);
    loaded.model.array(&bound, ctl.path).cloned().unwrap_or_default()
}

/// Leaf values with `DNat`'s mapped/volatile fields filled in as PHP loads them.
fn dnat_children(item: &ArrayItem, ids: &[(String, String)]) -> Vec<(String, NodeValue)> {
    let mut children = item.children.clone();
    let names = leaf(&children, "category").to_string();
    for (key, value) in children.iter_mut() {
        if key == "categories" {
            *value = NodeValue::Leaf(map_categories(ids, &names));
        }
        if key == "source" || key == "destination" {
            if let NodeValue::Container(inner) = value {
                // NetworkMappedField: a legacy <address> also lands in <network>
                let address = leaf(inner, "address").to_string();
                if !address.is_empty() && leaf(inner, "network").is_empty() {
                    for (name, slot) in inner.iter_mut() {
                        if name == "network" {
                            *slot = NodeValue::Leaf(address.clone());
                        }
                    }
                }
            }
        }
    }
    children
}

/// Rows the way `getNodeContent()`/`UIModelGrid::fetch` render them, for any NAT kind.
async fn model_rows(app: &App, kind: Kind) -> Result<(Vec<Map<String, Value>>, Vec<String>, Loaded), String> {
    let ctl = kind.ctl();
    let loaded = load(app, ctl)?;
    let mut env = Env::new(loaded.dir.clone(), &loaded.doc);
    let metas = mvc::item_meta(&env.dir, ctl.model, ctl.path);
    env.prefetch(app, &metas).await;
    let mut view = ItemView::new(&env, &loaded.model, ctl.model, ctl.path);
    let ids = category_ids(&loaded.dir, &loaded.doc);
    if kind == Kind::Dnat {
        patch_dnat_view(&mut view, &ids);
    }
    let mut rows = Vec::new();
    for item in items(&loaded, ctl) {
        let children = if kind == Kind::Dnat { dnat_children(&item, &ids) } else { item.children.clone() };
        let mut row = view.row(&env, &item.uuid, &children);
        if kind == Kind::Dnat {
            for field in ["source.network", "source.address", "destination.network", "destination.address"] {
                let value = row.get(field).and_then(Value::as_str).unwrap_or("").to_string();
                let descr = mvc::network_alias_descr(&env, &value);
                if descr != value {
                    row.insert(format!("%{field}"), Value::String(descr));
                }
            }
        } else {
            let seq = row.get("sequence").and_then(Value::as_str).unwrap_or("0").to_string();
            row.insert("sort_order".into(), Value::String(sort_order(400000, &seq)));
            row.insert("prio_group".into(), Value::String("400000".into()));
        }
        rows.push(row);
    }
    let fields: Vec<String> = view.metas.iter().map(|(name, _)| name.clone()).collect();
    Ok((rows, fields, loaded))
}

// ---------------------------------------------------------------------------
// search

async fn search(app: &App, kind: Kind, body: &Value) -> Value {
    let (rows, fields, loaded) = match model_rows(app, kind).await {
        Ok(found) => found,
        Err(message) => return json!({"rows": [], "rowCount": 0, "total": 0, "current": 1, "errorMessage": message}),
    };
    let wanted = requested_categories(body);
    let meta = Meta::new(&loaded.dir, &loaded.doc);
    let in_category = |row: &Map<String, Value>| {
        let cats: Vec<&str> = row.get("categories").and_then(Value::as_str).unwrap_or("").split(',').filter(|c| !c.is_empty()).collect();
        wanted.is_empty() || cats.iter().any(|cat| wanted.iter().any(|w| w == cat))
    };
    match kind {
        Kind::Snat => {
            let mode = snat_mode(&loaded.doc);
            let mut all = Vec::new();
            if mode == "hybrid" || mode == "advanced" {
                all.extend(rows);
            }
            if mode == "automatic" || mode == "hybrid" {
                all.extend(automatic_outbound_rules(&loaded.doc));
            }
            let mut filter = |record: &mut Map<String, Value>| {
                meta.decorate(record, kind.alias_fields());
                record.get("is_automatic") == Some(&Value::Bool(true)) || in_category(record)
            };
            mvc::recordset_search(all, body, Some("sort_order"), &mut filter, None)
        }
        Kind::Dnat | Kind::OneToOne | Kind::Npt => {
            let mut result = mvc::grid_fetch(rows, body, &fields, &["sequence"], &in_category);
            if let Some(list) = result.get_mut("rows").and_then(Value::as_array_mut) {
                for row in list.iter_mut() {
                    if let Some(record) = row.as_object_mut() {
                        meta.decorate(record, kind.alias_fields());
                        if kind == Kind::Dnat {
                            let seq = record.get("sequence").and_then(Value::as_str).unwrap_or("0").to_string();
                            record.insert("sort_order".into(), Value::String(sort_order(400000, &seq)));
                            record.insert("prio_group".into(), Value::String("400000".into()));
                        }
                    }
                }
                if kind == Kind::Dnat {
                    for lockout in anti_lockout_rows(&loaded.doc, &meta) {
                        list.insert(0, lockout);
                    }
                }
            }
            result
        }
    }
}

/// `Util::getAntiLockout()`: the primary local interface and its GUI/SSH ports.
fn anti_lockout(doc: &Document) -> Option<(String, Vec<String>)> {
    let system = doc.root.child("system");
    let webgui = system.and_then(|s| s.child("webgui"));
    if webgui.is_some_and(|w| w.child("noantilockout").is_some()) {
        return None;
    }
    let mut names: Vec<String> = mvc::interfaces(doc).into_iter().map(|(key, _)| key).collect();
    names.sort_by(|a, b| mvc::natcmp(a, b));
    let lockout_if = names.into_iter().find(|name| {
        name == "lan" || name == "wan" || name.strip_prefix("opt").is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
    })?;
    let protocol = webgui.and_then(|w| w.child("protocol")).map(|p| p.text()).unwrap_or_default();
    let port = webgui.and_then(|w| w.child("port")).map(|p| p.text()).unwrap_or_default();
    let mut ports = vec![if port.is_empty() { if protocol == "https" { "443".to_string() } else { "80".to_string() } } else { port }];
    if protocol == "https" && webgui.is_some_and(|w| w.child("disablehttpredirect").is_none()) {
        ports.push("80".into());
    }
    let ssh = system.and_then(|s| s.child("ssh"));
    if ssh.is_some_and(|s| s.child("enabled").is_some()) {
        let ssh_port = ssh.and_then(|s| s.child("port")).map(|p| p.text()).unwrap_or_default();
        ports.push(if ssh_port.is_empty() { "22".into() } else { ssh_port });
    }
    // PHP sort(): numeric strings compare as numbers
    ports.sort_by(|a, b| match (a.parse::<i64>(), b.parse::<i64>()) {
        (Ok(x), Ok(y)) => x.cmp(&y),
        _ => a.cmp(b),
    });
    Some((lockout_if, ports))
}

fn anti_lockout_rows(doc: &Document, meta: &Meta) -> Vec<Value> {
    let Some((iface, ports)) = anti_lockout(doc) else { return Vec::new() };
    ports
        .iter()
        .enumerate()
        .map(|(idx, port)| {
            json!({
                "uuid": format!("lockout_{idx}"),
                "ipprotocol": "",
                "protocol": "tcp",
                "%protocol": "TCP",
                "disabled": "0",
                "nordr": "1",
                "interface": iface,
                "%interface": iface.to_uppercase(),
                "destination.network": format!("{iface}ip"),
                "destination.port": port,
                "alias_meta_destination.port": meta.networks(port),
                "alias_meta_destination.network": meta.networks(&format!("{iface}ip")),
                "descr": "Anti-Lockout Rule",
                "is_automatic": true,
                "sort_order": sort_order(100000, &idx.to_string()),
                "prio_group": "100000",
            })
        })
        .collect()
}

fn is_ipv4(text: &str) -> bool {
    let parts: Vec<&str> = text.split('.').collect();
    parts.len() == 4 && parts.iter().all(|p| !p.is_empty() && p.len() <= 3 && p.chars().all(|c| c.is_ascii_digit()) && p.parse::<u16>().is_ok_and(|n| n <= 255))
}

/// `SourceNatController::getAutomaticOutboundNatRules()` (display only).
fn automatic_outbound_rules(doc: &Document) -> Vec<Map<String, Value>> {
    let mut sources = Vec::new();
    let mut nat_ifs = Vec::new();
    for (key, node) in mvc::interfaces(doc) {
        let text = |name: &str| node.child(name).map(|n| n.text()).unwrap_or_default();
        let ipaddr = text("ipaddr");
        let gateway = text("gateway");
        let device = text("if");
        let descr = if text("descr").is_empty() { key.to_uppercase() } else { text("descr") };
        let dynamic = ipaddr == "dhcp" || ipaddr == "pppoe";
        if !dynamic && !is_ipv4(&ipaddr) {
            continue;
        }
        let wan = dynamic || (!gateway.is_empty() && gateway != "none");
        if wan && !device.starts_with("ovpn") {
            nat_ifs.push((key, descr));
        } else {
            sources.push(key);
        }
    }
    let source_net = sources.join(",");
    let mut rows = Vec::new();
    let mut sequence = 1;
    for (iface, descr) in nat_ifs {
        for (prefix, port, staticport, description) in
            [("automatic_isakmp_", "500", "1", "Auto created rule for ISAKMP"), ("automatic_", "", "0", "Auto created rule")]
        {
            let row = json!({
                "uuid": format!("{prefix}{iface}"),
                "enabled": "1", "nonat": "0", "nosync": "0",
                "sequence": sequence.to_string(),
                "interface": iface, "%interface": descr,
                "ipprotocol": "inet", "%ipprotocol": "IPv4",
                "protocol": "any", "%protocol": "*",
                "source_net": source_net, "source_not": "0", "source_port": "",
                "destination_net": "any", "destination_not": "0", "destination_port": port,
                "target": format!("{iface}ip"), "target_port": "",
                "staticnatport": staticport, "log": "0", "categories": "", "tag": "", "tagged": "",
                "description": description,
                "is_automatic": true,
                "sort_order": sort_order(500000, &sequence.to_string()),
                "prio_group": "500000",
            });
            if let Value::Object(map) = row {
                rows.push(map);
            }
            sequence += 1;
        }
    }
    rows
}

// ---------------------------------------------------------------------------
// categories

fn list_categories(app: &App, kind: Kind) -> Value {
    if kind != Kind::Dnat {
        return filterbase::list_categories(app, kind.ctl().model, Some(kind.ctl().path));
    }
    let Ok(Loaded { doc, dir, .. }) = load(app, DNAT) else { return json!({"rows": []}) };
    let ids = category_ids(&dir, &doc);
    let mut used: BTreeMap<String, i64> = BTreeMap::new();
    for (_, fields) in mvc::model_rows(&dir, &doc, DNAT.model, DNAT.path) {
        for uuid in map_categories(&ids, fields.get("category").map(String::as_str).unwrap_or("")).split(',').filter(|c| !c.is_empty()) {
            *used.entry(uuid.to_string()).or_default() += 1;
        }
    }
    let mut result = filterbase::list_categories_in(&dir, &doc, DNAT.model, None);
    if let Some(rows) = result.get_mut("rows").and_then(Value::as_array_mut) {
        for row in rows {
            let uuid = row["uuid"].as_str().unwrap_or("").to_string();
            row["used"] = json!(used.get(&uuid).copied().unwrap_or(0));
        }
    }
    result
}

// ---------------------------------------------------------------------------
// get / add / set / toggle

/// One rule of a Filter model section (`snatrules`, `npt`, `onetoone`) as its controller's `get_rule` builds it.
pub(super) async fn section_rule(app: &App, section: &str, uuid: &str) -> ONode {
    let kind = match section {
        "snatrules" => Kind::Snat,
        "npt" => Kind::Npt,
        _ => Kind::OneToOne,
    };
    get_rule(app, kind, Some(uuid)).await
}

async fn get_rule(app: &App, kind: Kind, uuid: Option<&str>) -> ONode {
    let ctl = kind.ctl();
    let Ok(loaded) = load(app, ctl) else { return ONode::M(Vec::new()) };
    let mut env = Env::new(loaded.dir.clone(), &loaded.doc);
    let metas = mvc::item_meta(&env.dir, ctl.model, ctl.path);
    env.prefetch(app, &metas).await;
    let mut view = ItemView::new(&env, &loaded.model, ctl.model, ctl.path);
    let ids = category_ids(&loaded.dir, &loaded.doc);
    if kind == Kind::Dnat {
        patch_dnat_view(&mut view, &ids);
    }
    let all = items(&loaded, ctl);
    let mut children = match uuid.filter(|u| !u.is_empty()) {
        Some(uuid) => match all.iter().find(|item| item.uuid == uuid) {
            Some(item) => {
                if kind == Kind::Dnat {
                    dnat_children(item, &ids)
                } else {
                    item.children.clone()
                }
            }
            None => return ONode::M(Vec::new()),
        },
        None => match loaded.model.new_item(ctl.path) {
            Ok((_, children)) => children,
            Err(_) => return ONode::M(Vec::new()),
        },
    };
    let fresh = uuid.is_none_or(str::is_empty);
    if fresh {
        // DNatSequenceField adds 100 when the empty template loads and again in
        // applyDefault (highest + 200); FilterSequenceField takes highest + 100.
        let max = all.iter().map(|item| leaf(&item.children, "sequence").parse::<i64>().unwrap_or(0)).max().unwrap_or(0).max(0);
        let step = if kind == Kind::Dnat { 200 } else { 100 };
        for (key, value) in children.iter_mut() {
            if key == "sequence" {
                *value = NodeValue::Leaf((max + step).to_string());
            }
        }
    }
    let mut node = view.nodes(&env, &children);
    if kind == Kind::Dnat {
        for side in ["source", "destination"] {
            let inner = children.iter().find(|(k, _)| k == side).and_then(|(_, v)| match v {
                NodeValue::Container(inner) => Some(inner.clone()),
                _ => None,
            });
            if let Some(inner) = inner {
                let mut pairs = Vec::new();
                for (name, value) in &inner {
                    let NodeValue::Leaf(text) = value else { continue };
                    pairs.push((name.clone(), ONode::s(text.clone())));
                    if name == "network" || name == "address" {
                        let descr = mvc::network_alias_descr(&env, text);
                        if &descr != text {
                            pairs.push((format!("%{name}"), ONode::s(descr)));
                        }
                    }
                }
                node.set(side, ONode::M(pairs));
            }
        }
    } else if !fresh {
        // volatile fields are only computed for stored rules
        let seq = leaf(&children, "sequence").to_string();
        node.set("sort_order", ONode::s(sort_order(400000, &seq)));
        node.set("prio_group", ONode::s("400000"));
    }
    ONode::M(vec![(ctl.key.to_string(), node)])
}

fn now_stamp() -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
    format!("{now:.2}")
}

/// DNat `setBaseHook`: stamp `updated` (and `created` on first save); posted `created` is ignored.
fn stamp_dnat(body: Option<&Value>, path: &str, existing_created: bool) -> Option<Value> {
    let mut body = body.cloned()?;
    if !dnat_has_stamps() {
        return Some(body);
    }
    let rule = body.get_mut("rule")?.as_object_mut()?;
    rule.shift_remove("created");
    let stamp = json!({"time": now_stamp(), "username": "root", "description": format!("{path} made changes")});
    rule.insert("updated".into(), stamp.clone());
    if !existing_created {
        rule.insert("created".into(), stamp);
    }
    Some(body)
}

/// Whether this DNat model carries the `created`/`updated` containers (26.7 does).
fn dnat_has_stamps() -> bool {
    mvc::load_model(&mvc::models_dir(), DNAT.model)
        .ok()
        .and_then(|model| model.item_schema(DNAT.path).ok().map(|schema| schema.iter().any(|node| node.name == "updated" && matches!(node.kind, opn_model::NodeKind::Container { .. }))))
        .unwrap_or(false)
}

fn add_rule(app: &App, kind: Kind, request: &Request<'_>) -> Value {
    let ctl = kind.ctl();
    if kind == Kind::Dnat {
        let mut body = stamp_dnat(request.body, request.uri.path(), false);
        // DNatSequenceField::applyDefault(): the highest stored sequence (at
        // least MinimumValue 1) plus 100. With no rule stored, the model's empty
        // template item takes the first step (0 + 100), so the new rule gets 200.
        // Both observed on the 26.7 guest (200, then 300).
        if let Some(rule) = body.as_mut().and_then(|body| body.get_mut("rule")).and_then(Value::as_object_mut) {
            if !rule.contains_key("sequence") {
                let stored: Vec<i64> = load(app, ctl)
                    .map(|loaded| items(&loaded, ctl).iter().map(|item| leaf(&item.children, "sequence").trim().parse::<i64>().unwrap_or(0)).collect())
                    .unwrap_or_default();
                let next = match stored.iter().max() {
                    None => 200,
                    Some(highest) => (*highest).max(1) + 100,
                };
                rule.insert("sequence".into(), json!(next.to_string()));
            }
        }
        return add(app, ctl, body.as_ref());
    }
    add(app, ctl, request.body)
}

fn set_rule(app: &App, kind: Kind, request: &Request<'_>, uuid: &str) -> Value {
    let ctl = kind.ctl();
    if kind == Kind::Dnat {
        let has_created = load(app, ctl)
            .ok()
            .and_then(|loaded| items(&loaded, ctl).into_iter().find(|item| item.uuid == uuid))
            .and_then(|item| {
                item.children.iter().find(|(k, _)| k == "created").map(|(_, v)| match v {
                    NodeValue::Container(inner) => !leaf(inner, "time").is_empty(),
                    _ => false,
                })
            })
            .unwrap_or(false);
        let body = stamp_dnat(request.body, request.uri.path(), has_created);
        return set(app, ctl, uuid, body.as_ref());
    }
    set(app, ctl, uuid, request.body)
}

/// `DNatController::toggleRuleAction`: flips `disabled`; the result names the new state.
fn toggle_dnat(app: &App, uuid: &str, disabled: Option<&str>) -> Value {
    let result = update_item(app, DNAT, uuid, |item| {
        let current = leaf(&item.children, "disabled").to_string();
        let next = match disabled {
            Some(v @ ("0" | "1")) => v.to_string(),
            _ => if current == "1" { "0".into() } else { "1".into() },
        };
        set_leaf(item, "disabled", &next);
        json!({"result": if next == "1" { "Disabled" } else { "Enabled" }})
    });
    if result.get("errorMessage").is_some() {
        return json!({"result": "failed"});
    }
    result
}

// ---------------------------------------------------------------------------
// snat mode (Firewall: NAT: Source NAT, "Mode" form)

const SNAT_MODES: [(&str, &str); 4] = [
    ("automatic", "Automatic Source NAT rule generation"),
    ("hybrid", "Hybrid Source NAT rule generation"),
    ("advanced", "Manual Source NAT rule generation"),
    ("disabled", "Disable Source NAT rule generation"),
];

/// `SNatModeField`: `nat/outbound/mode`, `automatic` when unset or unknown.
fn snat_mode(doc: &Document) -> String {
    let mode = doc.root.child("nat").and_then(|n| n.child("outbound")).and_then(|o| o.child("mode")).map(|m| m.text()).unwrap_or_default();
    if SNAT_MODES.iter().any(|(key, _)| *key == mode) {
        mode
    } else {
        "automatic".into()
    }
}

fn snat_mode_get(app: &App) -> ONode {
    let mode = mvc::load_doc(app).map(|doc| snat_mode(&doc)).unwrap_or_else(|_| "automatic".into());
    let options = ONode::M(
        SNAT_MODES
            .iter()
            .map(|(key, label)| (key.to_string(), ONode::M(vec![("value".into(), ONode::s(*label)), ("selected".into(), ONode::V(json!(i32::from(*key == mode))))])))
            .collect(),
    );
    ONode::M(vec![("filter".into(), ONode::M(vec![("general".into(), ONode::M(vec![("snat_mode".into(), options)]))]))])
}

fn snat_mode_set(app: &App, post: bool, body: Option<&Value>) -> Value {
    if !post {
        return json!({"result": "failed"});
    }
    let posted = body.and_then(|b| b.get("filter")).and_then(|f| f.get("general")).and_then(|g| g.get("snat_mode"));
    let _guard = app.inner.gate.lock().expect("lock");
    let Ok(mut doc) = mvc::load_doc(app) else { return json!({"result": "failed"}) };
    let mode = match posted {
        None => snat_mode(&doc),
        Some(value) => {
            let text = value.as_str().unwrap_or("").to_string();
            if !SNAT_MODES.iter().any(|(key, _)| *key == text) {
                let message = if text.is_empty() { "A value is required.".to_string() } else { format!("Option [{text}] not in list.") };
                return json!({"result": "failed", "validations": {"filter.general.snat_mode": message}});
            }
            text
        }
    };
    let nat = doc.root.child_mut("nat");
    let outbound = nat.child_mut("outbound");
    if outbound.child("mode").map(|m| m.text()) != Some(mode.clone()) {
        outbound.child_mut("mode").set_text(&mode);
        if let Err(message) = mvc::store_doc(app, &doc) {
            return json!({"result": "failed", "errorMessage": message});
        }
    }
    json!({"result": "saved"})
}

// ---------------------------------------------------------------------------
// csv download / upload (downloadRulesBase / uploadRulesBase)

fn csv_field(text: &str) -> String {
    if text.contains([';', '"', '\n', '\r', ' ', '\t', '\\']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_string()
    }
}

fn download_rules(app: &App, kind: Kind) -> Response {
    let ctl = kind.ctl();
    let Ok(loaded) = load(app, ctl) else { return axum::http::StatusCode::OK.into_response() };
    let names: BTreeMap<String, String> = category_ids(&loaded.dir, &loaded.doc).into_iter().map(|(name, uuid)| (uuid, name)).collect();
    let ids = category_ids(&loaded.dir, &loaded.doc);
    let mut lines = Vec::new();
    for (index, item) in items(&loaded, ctl).iter().enumerate() {
        let children = if kind == Kind::Dnat { dnat_children(item, &ids) } else { item.children.clone() };
        let mut header = vec!["@uuid".to_string()];
        let mut record = vec![item.uuid.clone()];
        for (name, value) in &children {
            if name == "sort_order" || name == "prio_group" {
                continue;
            }
            let mut text = match value {
                NodeValue::Leaf(text) => text.clone(),
                _ => String::new(),
            };
            if name == "categories" && !text.is_empty() {
                text = text.split(',').filter_map(|uuid| names.get(uuid).cloned()).collect::<Vec<_>>().join(",");
            }
            header.push(name.clone());
            record.push(text);
        }
        if index == 0 {
            lines.push(header.iter().map(|h| csv_field(h)).collect::<Vec<_>>().join(";"));
        }
        lines.push(record.iter().map(|h| csv_field(h)).collect::<Vec<_>>().join(";"));
    }
    let body = if lines.is_empty() { String::new() } else { lines.join("\n") + "\n" };
    (
        [
            (header::CONTENT_TYPE, "text/csv"),
            (header::HeaderName::from_static("content-transfer-encoding"), "binary"),
            (header::PRAGMA, "no-cache"),
            (header::EXPIRES, "0"),
        ],
        body,
    )
        .into_response()
}

fn parse_csv(payload: &str) -> Vec<Vec<String>> {
    let sep1 = payload.find(',').unwrap_or(usize::MAX);
    let sep2 = payload.find(';').unwrap_or(usize::MAX);
    let separator = if sep1 < sep2 { ',' } else { ';' };
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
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
        } else if ch == separator {
            row.push(std::mem::take(&mut field));
        } else if ch == '\n' || ch == '\r' {
            if ch == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            row.push(std::mem::take(&mut field));
            if !(row.len() == 1 && row[0].is_empty()) {
                rows.push(std::mem::take(&mut row));
            }
            row.clear();
        } else {
            field.push(ch);
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}

fn valid_v4_uuid(text: &str) -> bool {
    mvc::looks_like_uuid(text) && text.as_bytes().get(14) == Some(&b'4') && matches!(text.as_bytes().get(19), Some(b'8' | b'9' | b'a' | b'b'))
}

/// `importCsv` keyed on `@uuid`: update matching rules, insert the rest.
fn upload_rules(app: &App, kind: Kind, post: bool, body: Option<&Value>) -> Value {
    let Some(payload) = body.and_then(|b| b.get("payload")).and_then(Value::as_str).filter(|_| post) else {
        return json!({"status": "failed"});
    };
    let ctl = kind.ctl();
    let rows = parse_csv(payload);
    let Some((heading, data)) = rows.split_first() else {
        return json!({"validations": [], "inserted": 0, "updated": 0, "uuids": [], "fieldnames": []});
    };
    let dir = mvc::models_dir();
    let doc = match mvc::load_doc(app) {
        Ok(doc) => doc,
        Err(message) => return json!({"status": "failed", "errorMessage": message}),
    };
    let by_name: BTreeMap<String, String> = category_ids(&dir, &doc).into_iter().collect();
    let existing: Vec<String> = load(app, ctl).map(|loaded| items(&loaded, ctl).into_iter().map(|item| item.uuid).collect()).unwrap_or_default();
    let mut validations = Vec::new();
    let mut inserted = 0;
    let mut updated = 0;
    let mut uuids = Map::new();
    for (idx, line) in data.iter().enumerate() {
        let mut record = Map::new();
        for (col, content) in line.iter().enumerate() {
            if let Some(name) = heading.get(col) {
                record.insert(name.clone(), Value::String(content.clone()));
            }
        }
        let uuid = record.shift_remove("@uuid").and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default();
        if !uuid.is_empty() && !valid_v4_uuid(&uuid) {
            validations.push(json!({"sequence": idx, "field": "@uuid", "message": format!("Invalid UUID offered ({uuid})")}));
            continue;
        }
        if let Some(Value::String(cats)) = record.get("categories").cloned() {
            let mapped: Vec<String> = cats.split(',').filter_map(|name| by_name.get(name).cloned()).collect();
            record.insert("categories".into(), Value::String(mapped.join(",")));
        }
        for ignored in ["sort_order", "prio_group"] {
            record.shift_remove(ignored);
        }
        let posted = json!({"rule": Value::Object(record)});
        let result = if !uuid.is_empty() && existing.contains(&uuid) {
            updated += 1;
            set(app, ctl, &uuid, Some(&posted))
        } else {
            inserted += 1;
            let result = add(app, ctl, Some(&posted));
            if !uuid.is_empty() {
                if let Some(new) = result.get("uuid").and_then(Value::as_str) {
                    rename_uuid(app, ctl, new, &uuid);
                }
            }
            result
        };
        let final_uuid = if uuid.is_empty() { result.get("uuid").and_then(Value::as_str).unwrap_or("").to_string() } else { uuid.clone() };
        if !final_uuid.is_empty() {
            uuids.insert(final_uuid, json!(idx));
        }
        if let Some(found) = result.get("validations").and_then(Value::as_object) {
            for (field, message) in found {
                let message = message.as_str().map(str::to_string).unwrap_or_else(|| message.to_string());
                validations.push(json!({"sequence": idx, "message": message, "field": field.rsplit('.').next().unwrap_or(field)}));
            }
        }
    }
    json!({"validations": validations, "inserted": inserted, "updated": updated, "uuids": uuids, "fieldnames": heading})
}

/// Imported rows keep the uuid they were exported with.
fn rename_uuid(app: &App, ctl: Ctl<'static>, from: &str, to: &str) {
    let target = to.to_string();
    update_item(app, ctl, from, move |item| {
        item.uuid = target;
        json!({"status": "ok"})
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::areas::firewall::mvc::tests::test_app;
    use crate::tests::{fake_configd, send};

    fn with_webgui(app_config: &std::path::Path) {
        let text = std::fs::read_to_string(app_config).unwrap();
        let text = text.replacen("<system>", "<system><webgui><protocol>https</protocol></webgui><ssh><group>admins</group></ssh>", 1);
        std::fs::write(app_config, text).unwrap();
    }

    #[tokio::test]
    async fn dnat_search_prepends_anti_lockout_rows_like_php() {
        let (app, dir) = test_app();
        with_webgui(&dir.join("config.xml"));
        let found = send(&app, "POST", "/api/firewall/d_nat/search_rule", r#"{"current":1,"rowCount":500,"sort":{}}"#).await;
        // guest 26.7: lockout_1 (443) first, then lockout_0 (80); total counts model rules only
        assert_eq!(found["rows"][0]["uuid"], "lockout_1", "{found}");
        assert_eq!(found["rows"][0]["destination.port"], "443");
        assert_eq!(found["rows"][1]["destination.port"], "80");
        assert_eq!(found["rows"][0]["%interface"], "LAN");
        assert_eq!(found["rows"][0]["sort_order"], "100000.0000001");
        assert_eq!(found["rows"][0]["alias_meta_destination.network"][0]["%value"], "LAN address");
        assert_eq!(found["total"], 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn dnat_rule_round_trip_maps_categories_and_stamps() {
        let (app, dir) = test_app();
        let cat = send(&app, "POST", "/api/firewall/category/add_item", r#"{"category":{"name":"agent-firewall-test","color":"","auto":"0"}}"#).await;
        let cat_uuid = cat["uuid"].as_str().unwrap().to_string();
        let fresh = send(&app, "GET", "/api/firewall/d_nat/get_rule", "").await;
        assert_eq!(fresh["rule"]["sequence"], "200", "{fresh}");
        assert_eq!(fresh["rule"]["ipprotocol"][""]["value"], "any");
        assert_eq!(fresh["rule"]["protocol"]["tcp"]["value"], "TCP", "{}", fresh["rule"]["protocol"]);
        let added = send(
            &app,
            "POST",
            "/api/firewall/d_nat/add_rule",
            r#"{"rule":{"sequence":"101","disabled":"1","interface":"lan","protocol":"tcp","destination":{"network":"lanip","port":"8080"},"target":"192.0.2.10","local-port":"80","category":"agent-firewall-test","descr":"agent-firewall-test"}}"#,
        )
        .await;
        assert_eq!(added["result"], "saved", "{added}");
        let uuid = added["uuid"].as_str().unwrap().to_string();
        let written = std::fs::read_to_string(dir.join("config.xml")).unwrap();
        let nat = &written[written.find("<nat>").unwrap()..written.find("</nat>").unwrap()];
        assert!(nat.contains(&format!("<rule uuid=\"{uuid}\">")), "{nat}");
        assert!(nat.contains("<target>192.0.2.10</target>") && nat.contains("<category>agent-firewall-test</category>"), "{nat}");
        assert!(nat.contains("<outbound>") && !nat.contains("<rule version"), "{nat}");
        let found = send(&app, "POST", "/api/firewall/d_nat/search_rule", &format!(r#"{{"current":1,"rowCount":500,"category":["{cat_uuid}"]}}"#)).await;
        assert_eq!(found["total"], 1, "{found}");
        let row = found["rows"].as_array().unwrap().iter().find(|r| r["uuid"] == uuid.as_str()).unwrap().clone();
        assert_eq!(row["categories"], cat_uuid.as_str());
        assert_eq!(row["%destination.network"], "LAN address");
        assert_eq!(row["%protocol"], "TCP");
        assert!(!row["created.time"].as_str().unwrap().is_empty(), "{row}");
        assert_eq!(row["category_colors"][0]["name"], "agent-firewall-test");
        let cats = send(&app, "GET", "/api/firewall/d_nat/list_categories", "").await;
        assert_eq!(cats["rows"][0]["used"], 1, "{cats}");
        let toggled = send(&app, "POST", &format!("/api/firewall/d_nat/toggle_rule/{uuid}"), "{}").await;
        assert_eq!(toggled["result"], "Enabled", "{toggled}");
        let gone = send(&app, "POST", &format!("/api/firewall/d_nat/del_rule/{uuid}"), "{}").await;
        assert_eq!(gone["result"], "deleted");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn snat_mode_round_trips_and_controls_search() {
        let (app, dir) = test_app();
        let got = send(&app, "GET", "/api/firewall/source_nat/get", "").await;
        assert_eq!(got["filter"]["general"]["snat_mode"]["automatic"]["selected"], 1, "{got}");
        let bad = send(&app, "POST", "/api/firewall/source_nat/set", r#"{"filter":{"general":{"snat_mode":"bogus"}}}"#).await;
        assert_eq!(bad["result"], "failed");
        let added = send(&app, "POST", "/api/firewall/source_nat/add_rule", r#"{"rule":{"enabled":"0","interface":"lan","description":"agent-firewall-test","source_net":"lan","destination_net":"any"}}"#).await;
        assert_eq!(added["result"], "saved", "{added}");
        // automatic mode: manual rules are not listed
        let auto = send(&app, "POST", "/api/firewall/source_nat/search_rule", r#"{"current":1,"rowCount":500}"#).await;
        assert_eq!(auto["total"], 0, "{auto}");
        let set = send(&app, "POST", "/api/firewall/source_nat/set", r#"{"filter":{"general":{"snat_mode":"hybrid"}}}"#).await;
        assert_eq!(set["result"], "saved");
        let hybrid = send(&app, "POST", "/api/firewall/source_nat/search_rule", r#"{"current":1,"rowCount":500}"#).await;
        assert_eq!(hybrid["total"], 1, "{hybrid}");
        assert_eq!(hybrid["rows"][0]["sort_order"], "400000.0000001");
        assert_eq!(hybrid["rows"][0]["%interface"], "LAN");
        assert_eq!(hybrid["rows"][0]["alias_meta_source_net"][0]["%value"], "LAN network");
        let uuid = added["uuid"].as_str().unwrap();
        let copy = send(&app, "GET", &format!("/api/firewall/source_nat/get_rule/{uuid}?fetchmode=copy"), "").await;
        assert_eq!(copy["rule"]["sequence"], 101, "{copy}");
        let logged = send(&app, "POST", &format!("/api/firewall/source_nat/toggle_rule_log/{uuid}/1"), "{}").await;
        assert_eq!(logged["status"], "ok");
        let get_method = send(&app, "GET", &format!("/api/firewall/source_nat/toggle_rule_log/{uuid}/1"), "").await;
        assert_eq!(get_method["status"], "error");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn automatic_outbound_rules_follow_wan_candidates() {
        let doc = Document::parse(
            "<opnsense><interfaces><wan><if>vtnet1</if><ipaddr>dhcp</ipaddr></wan><lan><if>vtnet0</if><ipaddr>192.168.1.1</ipaddr></lan></interfaces></opnsense>",
        )
        .unwrap();
        let rows = automatic_outbound_rules(&doc);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["uuid"], "automatic_isakmp_wan");
        assert_eq!(rows[0]["destination_port"], "500");
        assert_eq!(rows[1]["source_net"], "lan");
        assert_eq!(rows[1]["sort_order"], "500000.0000002");
    }

    #[tokio::test]
    async fn one_to_one_and_npt_move_and_apply() {
        let (socket, seen, thread) = fake_configd(|_| "OK", 1);
        let (app_first, dir) = test_app();
        let model = opn_model::Model::parse("<model><mount>//OPNsense/cron</mount><items/></model>").unwrap();
        let app = crate::App::with_socket(dir.join("config.xml"), model, socket);
        drop(app_first);
        let a = send(&app, "POST", "/api/firewall/one_to_one/add_rule", r#"{"rule":{"enabled":"0","interface":"lan","external":"192.0.2.1","source_net":"10.0.0.1","description":"agent-firewall-test a","sequence":"10"}}"#).await;
        assert_eq!(a["result"], "saved", "{a}");
        let b = send(&app, "POST", "/api/firewall/one_to_one/add_rule", r#"{"rule":{"enabled":"0","interface":"lan","external":"192.0.2.2","source_net":"10.0.0.2","description":"agent-firewall-test b","sequence":"20"}}"#).await;
        let (a, b) = (a["uuid"].as_str().unwrap().to_string(), b["uuid"].as_str().unwrap().to_string());
        let moved = send(&app, "POST", &format!("/api/firewall/one_to_one/move_rule_before/{b}/{a}"), "{}").await;
        assert_eq!(moved["status"], "ok", "{moved}");
        let listed = send(&app, "POST", "/api/firewall/one_to_one/search_rule", r#"{"current":1,"rowCount":500}"#).await;
        assert_eq!(listed["rows"][0]["uuid"], b.as_str(), "{listed}");
        assert_eq!(listed["rows"][0]["alias_meta_source_net"][0]["value"], "10.0.0.2");
        let npt = send(&app, "POST", "/api/firewall/npt/search_rule", r#"{"current":1,"rowCount":500}"#).await;
        assert_eq!(npt["total"], 0);
        let applied = send(&app, "POST", "/api/firewall/npt/apply", "{}").await;
        assert_eq!(applied["status"], "OK", "{applied}");
        thread.join().unwrap();
        assert_eq!(seen.lock().unwrap().as_slice(), ["filter reload skip_alias"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn legacy_port_forwards_are_read_in_place_and_kept_flat() {
        let (app, dir) = test_app();
        let config = dir.join("config.xml");
        let text = std::fs::read_to_string(&config).unwrap().replacen(
            "</outbound>",
            "</outbound><rule uuid=\"6a0a5a52-61c1-4f69-9b74-1d3cbbd4f3a1\"><sequence>5</sequence><interface>lan</interface><protocol>tcp</protocol><source><any>1</any></source><destination><address>192.0.2.1</address><port>2222</port></destination><target>192.0.2.9</target><local-port>22</local-port><descr>agent-firewall-test legacy</descr></rule>",
            1,
        );
        std::fs::write(&config, text).unwrap();
        let found = send(&app, "POST", "/api/firewall/d_nat/search_rule", r#"{"current":1,"rowCount":500}"#).await;
        assert_eq!(found["total"], 1, "{found}");
        let row = found["rows"].as_array().unwrap().iter().find(|r| r["uuid"] == "6a0a5a52-61c1-4f69-9b74-1d3cbbd4f3a1").unwrap();
        assert_eq!(row["destination.network"], "192.0.2.1", "{row}");
        assert_eq!(row["sort_order"], "400000.0000005");
        let moved = send(&app, "POST", "/api/firewall/d_nat/toggle_rule_log/6a0a5a52-61c1-4f69-9b74-1d3cbbd4f3a1/1", "{}").await;
        assert_eq!(moved["status"], "ok", "{moved}");
        let written = std::fs::read_to_string(&config).unwrap();
        let nat = &written[written.find("<nat>").unwrap()..written.find("</nat>").unwrap()];
        assert!(nat.contains("<rule uuid=\"6a0a5a52-61c1-4f69-9b74-1d3cbbd4f3a1\">") && !nat.contains("<rule version"), "{nat}");
        assert!(nat.contains("<log>1</log>"), "{nat}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn csv_parser_handles_both_separators_and_quotes() {
        let rows = parse_csv("@uuid;description\n;\"a;b\"\n");
        assert_eq!(rows, vec![vec!["@uuid".to_string(), "description".into()], vec!["".into(), "a;b".into()]]);
        let rows = parse_csv("a,b\r\n1,2");
        assert_eq!(rows[1], vec!["1".to_string(), "2".into()]);
    }
}
