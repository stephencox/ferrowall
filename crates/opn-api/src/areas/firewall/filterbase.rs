//! `FilterBaseController` (26.7): the parts shared by Rules and the NAT pages.

use std::collections::BTreeMap;
use std::path::Path;

use opn_model::{Document, NodeValue};
use serde_json::{json, Map, Value};

use super::mvc::{self, all_aliases, interfaces, if_descr, natcmp, Ctl, ONode};
use crate::App;

/// PHP `PortField::$wellknownservices`, as `list_port_select_options` renders it (`NAME (port)`).
const WELL_KNOWN: &str = include_str!("wellknown.json");

/// `listCategoriesAction`: every category with how often `source` items use it.
pub fn list_categories(app: &App, model: &str, source: Option<&str>) -> Value {
    let dir = mvc::models_dir();
    let Ok(doc) = mvc::load_doc(app) else {
        return json!({"rows": []});
    };
    list_categories_in(&dir, &doc, model, source)
}

pub fn list_categories_in(dir: &Path, doc: &Document, model: &str, source: Option<&str>) -> Value {
    let mut used: BTreeMap<String, i64> = BTreeMap::new();
    if let Some(source) = source {
        for (_, fields) in mvc::model_rows(dir, doc, model, source) {
            let cats = fields.get("categories").cloned().unwrap_or_default();
            for cat in cats.split(',').filter(|c| !c.is_empty()) {
                *used.entry(cat.to_string()).or_default() += 1;
            }
        }
    }
    let mut rows: Vec<Value> = mvc::model_rows(dir, doc, "OPNsense/Firewall/Category.xml", "categories.category")
        .into_iter()
        .map(|(uuid, fields)| {
            json!({
                "uuid": uuid,
                "name": fields.get("name").cloned().unwrap_or_default(),
                "color": fields.get("color").cloned().unwrap_or_default(),
                "used": used.get(&uuid).copied().unwrap_or(0),
            })
        })
        .collect();
    rows.sort_by(|a, b| natcmp(a["name"].as_str().unwrap_or(""), b["name"].as_str().unwrap_or("")));
    json!({"rows": rows})
}

fn items(pairs: Vec<(String, String)>) -> ONode {
    ONode::M(pairs.into_iter().map(|(k, v)| (k, ONode::s(v))).collect())
}

fn sorted_by_label(mut pairs: Vec<(String, String)>) -> Vec<(String, String)> {
    pairs.sort_by(|a, b| natcmp(&a.1, &b.1));
    pairs
}

/// `listNetworkSelectOptionsAction`.
pub fn network_select_options(dir: &Path, doc: &Document) -> ONode {
    let mut networks = Vec::new();
    for (key, node) in interfaces(doc) {
        let descr = if_descr(&key, &node);
        networks.push((key.clone(), format!("{descr} network")));
        if node.child("virtual").is_none() {
            networks.push((format!("{key}ip"), format!("{descr} address")));
        }
    }
    let aliases: Vec<(String, String)> = all_aliases(dir, doc)
        .into_iter()
        .filter_map(|(_, fields)| {
            let kind = fields.get("type").cloned().unwrap_or_default();
            let name = fields.get("name").cloned().unwrap_or_default();
            (kind != "internal" && kind != "port" && !name.is_empty()).then(|| (name.clone(), name))
        })
        .collect();
    let mut network_items = vec![("any".to_string(), "any".to_string()), ("(self)".to_string(), "This Firewall".to_string())];
    for pair in sorted_by_label(networks) {
        if !network_items.iter().any(|(k, _)| *k == pair.0) {
            network_items.push(pair);
        }
    }
    ONode::M(vec![
        ("single".into(), ONode::M(vec![("label".into(), ONode::s("Single host or Network"))])),
        ("aliases".into(), ONode::M(vec![("label".into(), ONode::s("Aliases")), ("items".into(), alias_items(sorted_by_label(aliases)))])),
        ("networks".into(), ONode::M(vec![("label".into(), ONode::s("Networks")), ("items".into(), items(network_items))])),
    ])
}

fn alias_items(pairs: Vec<(String, String)>) -> ONode {
    // PHP renders an empty array as `[]`, a filled one as an object.
    if pairs.is_empty() {
        ONode::V(json!([]))
    } else {
        items(pairs)
    }
}

/// `listPortSelectOptionsAction`.
pub fn port_select_options(dir: &Path, doc: &Document) -> ONode {
    let mut ports = vec![(String::new(), "any".to_string())];
    if let Ok(Value::Array(list)) = serde_json::from_str::<Value>(WELL_KNOWN) {
        for pair in list {
            if let (Some(key), Some(label)) = (pair.get(0).and_then(Value::as_str), pair.get(1).and_then(Value::as_str)) {
                ports.push((key.to_string(), label.to_string()));
            }
        }
    }
    let aliases: Vec<(String, String)> = all_aliases(dir, doc)
        .into_iter()
        .filter_map(|(_, fields)| {
            let name = fields.get("name").cloned().unwrap_or_default();
            (fields.get("type").map(String::as_str) == Some("port") && !name.is_empty()).then(|| (name.clone(), name))
        })
        .collect();
    ONode::M(vec![
        ("single".into(), ONode::M(vec![("label".into(), ONode::s("Single port or range"))])),
        ("aliases".into(), ONode::M(vec![("label".into(), ONode::s("Aliases")), ("items".into(), alias_items(sorted_by_label(aliases)))])),
        ("ports".into(), ONode::M(vec![("label".into(), ONode::s("Ports")), ("items".into(), items(ports))])),
    ])
}

/// `applyAction`: `filter reload skip_alias`, the raw configd reply as status.
pub async fn apply(app: &App, is_post: bool) -> Value {
    if !is_post {
        return json!({"status": "error"});
    }
    json!({"status": mvc::configd(app, "filter reload skip_alias").await})
}

/// Per-request caches behind `getNetworks()` and `getCategoryColors()`.
pub struct Meta {
    networks: BTreeMap<String, Value>,
    categories: BTreeMap<String, Value>,
}

impl Meta {
    pub fn new(dir: &Path, doc: &Document) -> Self {
        let mut networks = BTreeMap::new();
        let mut nets: Vec<(String, String)> = vec![("any".into(), "any".into()), ("(self)".into(), "This Firewall".into())];
        for (key, node) in interfaces(doc) {
            let descr = if_descr(&key, &node);
            nets.push((key.clone(), format!("{descr} network")));
            let device = node.child("if").map(|d| d.text()).unwrap_or_default();
            if !device.is_empty() {
                nets.push((device, format!("{descr} network")));
            }
            nets.push((format!("{key}ip"), format!("{descr} address")));
        }
        for (key, label) in nets {
            networks.insert(key.clone(), json!({"value": key, "%value": label, "isAlias": false, "description": ""}));
        }
        for (_, fields) in all_aliases(dir, doc) {
            let name = fields.get("name").cloned().unwrap_or_default();
            if name.is_empty() {
                continue;
            }
            let description = fields.get("description").cloned().unwrap_or_default();
            let mut summary = if description.is_empty() { String::new() } else { format!("<strong>{description}</strong><br/>") };
            let content: Vec<String> = fields.get("content").map(|c| c.split('\n').filter(|l| !l.is_empty()).map(str::to_string).collect()).unwrap_or_default();
            if !content.is_empty() {
                let mut first: Vec<String> = content.iter().take(10).cloned().collect();
                first.sort_by(|a, b| natcmp(a, b));
                if content.len() > 10 {
                    first.push("[...]".into());
                }
                summary.push_str(&first.join("<br/>"));
            }
            networks.insert(
                name.clone(),
                json!({"summary": summary, "description": description, "value": name, "%value": name, "isAlias": true}),
            );
        }
        let mut categories = BTreeMap::new();
        for (uuid, fields) in mvc::model_rows(dir, doc, "OPNsense/Firewall/Category.xml", "categories.category") {
            let color = fields.get("color").cloned().unwrap_or_default();
            categories.insert(
                uuid.clone(),
                json!({"color": if color.is_empty() { String::new() } else { format!("#{color}") }, "name": fields.get("name").cloned().unwrap_or_default(), "uuid": uuid}),
            );
        }
        Self { networks, categories }
    }

    pub fn networks(&self, names: &str) -> Value {
        Value::Array(
            names
                .split(',')
                .map(str::trim)
                .map(|name| {
                    self.networks
                        .get(name)
                        .cloned()
                        .unwrap_or_else(|| json!({"value": name, "%value": name, "isAlias": false, "description": ""}))
                })
                .collect(),
        )
    }

    pub fn category_colors(&self, cats: &[String]) -> Value {
        Value::Array(cats.iter().filter_map(|uuid| self.categories.get(uuid).cloned()).collect())
    }

    /// Add `category_colors` and `alias_meta_*` the way the NAT/filter searches do.
    pub fn decorate(&self, record: &mut Map<String, Value>, fields: &[&str]) {
        let cats: Vec<String> = record
            .get("categories")
            .and_then(Value::as_str)
            .map(|text| text.split(',').map(str::trim).filter(|c| !c.is_empty()).map(str::to_string).collect())
            .unwrap_or_default();
        record.insert("category_colors".into(), self.category_colors(&cats));
        for field in fields {
            let value = record.get(*field).and_then(Value::as_str).unwrap_or("").to_string();
            if !value.is_empty() {
                record.insert(format!("alias_meta_{field}"), self.networks(&value));
            }
        }
    }
}

fn seq_of(fields: &[(String, NodeValue)], key: &str) -> f64 {
    fields
        .iter()
        .find(|(name, _)| name == key)
        .and_then(|(_, value)| match value {
            NodeValue::Leaf(text) => text.trim().parse().ok(),
            _ => None,
        })
        .unwrap_or(0.0)
}

fn set_seq(fields: &mut [(String, NodeValue)], key: &str, value: f64) {
    if let Some((_, NodeValue::Leaf(text))) = fields.iter_mut().find(|(name, _)| name == key) {
        *text = format_num(value);
    }
}

fn format_num(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{}", value as i64)
    } else {
        value.to_string()
    }
}

/// Maps a rule's fields to its move group (the filter's `prio_group`).
pub type GroupOf<'a> = &'a dyn Fn(&[(String, NodeValue)]) -> String;

/// `moveRuleBeforeBase` over `ctl.path`, ordered by `sort_key`; `group` limits the
/// walk to items whose `group_of` equals the target's (the filter's prio_group).
pub fn move_before(
    app: &App,
    ctl: Ctl,
    selected: &str,
    target: &str,
    sort_key: &str,
    group_of: Option<GroupOf>,
) -> Result<Value, String> {
    let _guard = app.inner.gate.lock().expect("lock");
    let dir = mvc::models_dir();
    let model = mvc::load_model(&dir, ctl.model)?;
    let mut doc = mvc::load_doc(app)?;
    let mut bound = model.bind(&doc);
    let mut items = model.array(&bound, ctl.path).cloned().map_err(|err| err.to_string())?;
    let target_index = items.iter().position(|item| item.uuid == target);
    let selected_index = items.iter().position(|item| item.uuid == selected);
    let (Some(target_index), Some(selected_index)) = (target_index, selected_index) else {
        return Err("Either source or destination is not a rule managed with this component".into());
    };
    let target_group = group_of.map(|f| f(&items[target_index].children));
    if let (Some(f), Some(group)) = (group_of, &target_group) {
        let selected_group = f(&items[selected_index].children);
        if &selected_group != group {
            let name = |g: &str| match g.chars().next() {
                Some('2') => "Floating",
                Some('3') => "Group",
                Some('4') => "Interface",
                _ => "Unknown",
            };
            return Err(format!("Cannot move '{} Rule' before '{} Rule'.", name(&selected_group), name(group)));
        }
        if selected == target {
            return Err("Cannot move to the same spot.".into());
        }
    }
    let mut order: Vec<usize> = (0..items.len())
        .filter(|index| match (group_of, &target_group) {
            (Some(f), Some(group)) => &f(&items[*index].children) == group,
            _ => true,
        })
        .collect();
    order.sort_by(|a, b| seq_of(&items[*a].children, sort_key).partial_cmp(&seq_of(&items[*b].children, sort_key)).unwrap_or(std::cmp::Ordering::Equal));
    let step = 50.0;
    let mut new_key: Option<f64> = None;
    let mut prev: Option<usize> = None;
    for index in order {
        if items[index].uuid == target {
            let prev_seq = prev.map(|p| seq_of(&items[p].children, sort_key)).unwrap_or(1.0);
            let distance = seq_of(&items[index].children, sort_key) - prev_seq;
            if distance > 2.0 {
                new_key = Some((distance / 2.0).trunc() + prev_seq);
                break;
            }
            let key = if prev.is_none() { 1.0 } else { prev_seq + step };
            new_key = Some(key);
            set_seq(&mut items[index].children, sort_key, key + step);
        } else if new_key.is_some() {
            if let Some(p) = prev {
                let prev_seq = seq_of(&items[p].children, sort_key);
                if seq_of(&items[index].children, sort_key) < prev_seq {
                    set_seq(&mut items[index].children, sort_key, prev_seq + step);
                }
            }
        }
        prev = Some(index);
    }
    if let Some(key) = new_key {
        set_seq(&mut items[selected_index].children, sort_key, key);
        model.replace_items(&mut bound, ctl.path, items).map_err(|err| err.to_string())?;
        model.write(&mut doc, &bound);
        mvc::store_doc(app, &doc)?;
    }
    Ok(json!({"status": "ok"}))
}

/// `toggleRuleLogBase`.
pub fn toggle_log(app: &App, ctl: Ctl, uuid: &str, log: &str) -> Result<Value, String> {
    let _guard = app.inner.gate.lock().expect("lock");
    let dir = mvc::models_dir();
    let model = mvc::load_model(&dir, ctl.model)?;
    let mut doc = mvc::load_doc(app)?;
    let mut bound = model.bind(&doc);
    let mut items = model.array(&bound, ctl.path).cloned().map_err(|err| err.to_string())?;
    let Some(item) = items.iter_mut().find(|item| item.uuid == uuid) else {
        return Err("Rule not found".into());
    };
    if let Some((_, NodeValue::Leaf(text))) = item.children.iter_mut().find(|(name, _)| name == "log") {
        *text = log.to_string();
    }
    model.replace_items(&mut bound, ctl.path, items).map_err(|err| err.to_string())?;
    model.write(&mut doc, &bound);
    mvc::store_doc(app, &doc)?;
    Ok(json!({"status": "ok"}))
}

/// `setCopySequence`: in copy mode, the copy goes after the last rule (max sequence + 100).
pub fn copy_sequence(app: &App, ctl: Ctl, mut result: ONode, fetchmode: Option<&str>) -> ONode {
    if fetchmode != Some("copy") || result.get(ctl.key).is_none() {
        return result;
    }
    let max = ctl
        .load(app)
        .map(|loaded| ctl.items(&loaded).iter().map(|item| seq_of(&item.children, "sequence") as i64).max().unwrap_or(0))
        .unwrap_or(0);
    if let ONode::M(pairs) = &mut result {
        if let Some((_, rule)) = pairs.iter_mut().find(|(name, _)| name == ctl.key) {
            rule.set("sequence", ONode::V(json!(max + 100)));
        }
    }
    result
}

/// PHP `UserException` as the API renders it.
pub fn user_error(message: &str, title: &str) -> Value {
    json!({"errorMessage": message, "errorTitle": title})
}
