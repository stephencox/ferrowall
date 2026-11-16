//! `Firewall\Api\AliasController` and `Firewall\Api\AliasUtilController` (26.7).
//!
//! Aliases live in `OPNsense/Firewall/Alias.xml`; PHP's `AliasField` adds the
//! generated aliases (interface networks, `static_aliases/*.json`) after the
//! configured ones and merges `filter diag table_size` counters into every
//! load. The alias utility page reads and changes pf tables through configd.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use axum::http::header;
use axum::response::{IntoResponse, Response};
use opn_model::{Catalog, Document, Element, Model, NodeValue};
use serde_json::{json, Map, Value};

use super::filterbase;
use super::mvc::{self, natcmp, ok, reply, Ctl, Env, ItemView, ONode};
use crate::areas::Request;
use crate::App;

const MODEL: &str = "OPNsense/Firewall/Alias.xml";
const ALIAS: Ctl = Ctl { model: MODEL, path: "aliases.alias", key: "alias" };
const STATS: [&str; 10] = [
    "eval_nomatch", "eval_match", "in_block_p", "in_block_b", "in_pass_p", "in_pass_b", "out_block_p", "out_block_b", "out_pass_p",
    "out_pass_b",
];

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    if request.module != "firewall" {
        return None;
    }
    match request.controller {
        "alias" => alias(app, request).await,
        "alias_util" => alias_util(app, request).await,
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// The alias set PHP iterates: configured items, then the generated ones.

/// One alias as `AliasField` holds it.
pub struct Item {
    pub uuid: String,
    pub children: Vec<(String, NodeValue)>,
    pub generated: bool,
}

impl Item {
    pub fn field(&self, name: &str) -> String {
        self.children
            .iter()
            .find(|(key, _)| key == name)
            .and_then(|(_, value)| match value {
                NodeValue::Leaf(text) => Some(text.clone()),
                _ => None,
            })
            .unwrap_or_default()
    }

    fn set(&mut self, name: &str, value: &str) {
        if let Some((_, NodeValue::Leaf(text))) = self.children.iter_mut().find(|(key, _)| key == name) {
            *text = value.to_string();
        }
    }
}

/// Config aliases followed by the static children (`getStaticChildren()`), with
/// the live table counters merged in when `stats` is given.
pub fn items(model: &Model, doc: &Document, dir: &Path, stats: Option<&Map<String, Value>>) -> Vec<Item> {
    let bound = model.bind(doc);
    let mut out: Vec<Item> = model
        .array(&bound, ALIAS.path)
        .map(|rows| rows.iter().map(|row| Item { uuid: row.uuid.clone(), children: row.children.clone(), generated: false }).collect())
        .unwrap_or_default();
    if let Ok((_, template)) = model.new_item(ALIAS.path) {
        for (name, fields) in mvc::all_aliases(dir, doc).into_iter().filter(|(uuid, _)| !uuid.contains('-')) {
            if out.iter().any(|item| item.uuid == name) {
                continue;
            }
            let children = template
                .iter()
                .map(|(key, value)| match (fields.get(key), value) {
                    (Some(text), _) => (key.clone(), NodeValue::Leaf(text.clone())),
                    (None, NodeValue::Leaf(_)) => (key.clone(), NodeValue::Leaf(String::new())),
                    (None, other) => (key.clone(), other.clone()),
                })
                .collect();
            out.push(Item { uuid: name, children, generated: true });
        }
    }
    if let Some(stats) = stats {
        for item in &mut out {
            let name = item.field("name");
            let Some(entry) = stats.get(&name).and_then(Value::as_object) else { continue };
            item.set("current_items", &scalar(entry.get("count")));
            item.set("last_updated", &scalar(entry.get("updated")));
            for key in STATS {
                item.set(key, &scalar(entry.get(key)));
            }
        }
    }
    out
}

fn scalar(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::Bool(true)) => "1".into(),
        _ => String::new(),
    }
}

/// `filter diag table_size` → its `details` map (name → counters).
async fn table_stats(app: &App) -> Map<String, Value> {
    mvc::configd_json(app, "filter diag table_size")
        .await
        .and_then(|value| value.get("details").and_then(Value::as_object).cloned())
        .unwrap_or_default()
}

/// The item view with PHP's empty-label rule for options (`<IPv4/>` is labelled `IPv4`).
fn view(env: &Env, model: &Model) -> ItemView {
    let mut view = ItemView::new(env, model, MODEL, ALIAS.path);
    for options in view.options.values_mut() {
        for opt in options.iter_mut() {
            if opt.label.is_empty() {
                opt.label = opt.key.clone();
            }
        }
    }
    view
}

// ---------------------------------------------------------------------------
// AliasController

async fn alias(app: &App, request: &Request<'_>) -> Option<Response> {
    let body = mvc::query_and_body(request.uri, request.body);
    let post = !request.is_get;
    match request.action {
        "search_item" => ok(search_item(app, &body).await),
        "get_item" => Some(reply(get_item(app, request.arg(0)).await)),
        "add_item" if post => ok(ALIAS.add(app, request.body)),
        "set_item" if post => ok(set_item(app, request.arg(0).unwrap_or(""), request.body)),
        "del_item" if post => ok(del_item(app, request.arg(0).unwrap_or(""))),
        "toggle_item" if post => ok(ALIAS.toggle(app, request.arg(0).unwrap_or(""), request.arg(1))),
        "add_item" | "set_item" | "del_item" | "toggle_item" => ok(json!({"result": "failed"})),
        "list_categories" => ok(filterbase::list_categories(app, MODEL, Some(ALIAS.path))),
        "list_countries" => Some(reply(list_countries(&contrib_dir()))),
        "list_user_groups" => Some(reply(list_user_groups(&mvc::load_doc(app).ok()?))),
        "list_network_aliases" => Some(reply(list_network_aliases(app))),
        "get_alias_uuid" => ok(get_alias_uuid(app, request.arg(0).unwrap_or(""))),
        "get_table_size" => ok(mvc::configd_json(app, "filter diag table_size").await.unwrap_or(Value::Null)),
        "get_geo_ip" => Some(reply(get_geo_ip(app, request.is_get).await)),
        "get" => Some(reply(get_model(app, request.is_get).await)),
        "set" => ok(if post { set_model(app, request.body) } else { json!({"result": "failed"}) }),
        "reconfigure" => ok(reconfigure(app, post).await),
        "update" => ok(update(app, post, request.arg(0)).await),
        "export" => Some(export(app, &body)),
        "import" => ok(if post { import(app, request.body) } else { user_error("Unsupported request type", "") }),
        _ => None,
    }
}

fn user_error(message: &str, title: &str) -> Value {
    json!({"errorMessage": message, "errorTitle": title})
}

/// Request list parameter (`type[]`, a JSON array, or a comma string).
fn list_param(body: &Value, key: &str) -> Vec<String> {
    match body.get(key) {
        Some(Value::Array(items)) => items.iter().filter_map(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string).collect(),
        Some(Value::String(text)) if !text.is_empty() => text.split(',').map(str::to_string).collect(),
        _ => Vec::new(),
    }
}

/// `searchItemAction`: searchBase over every alias, filtered on `type`/`category`,
/// then `categories_uuid` and authgroup names added.
pub async fn search_item(app: &App, body: &Value) -> Value {
    let dir = mvc::models_dir();
    let (Ok(model), Ok(doc)) = (mvc::load_model(&dir, MODEL), mvc::load_doc(app)) else {
        return json!({"rows": [], "rowCount": 0, "total": 0, "current": 1});
    };
    let stats = table_stats(app).await;
    search_rows(&dir, &model, &doc, &stats, body)
}

pub fn search_rows(dir: &Path, model: &Model, doc: &Document, stats: &Map<String, Value>, body: &Value) -> Value {
    let env = Env::new(dir.to_path_buf(), doc);
    let view = view(&env, model);
    let items = items(model, doc, dir, Some(stats));
    let types = list_param(body, "type");
    let cats = list_param(body, "category");
    let mut categories: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut kinds: BTreeMap<String, String> = BTreeMap::new();
    let rows: Vec<Map<String, Value>> = items
        .iter()
        .map(|item| {
            let cat = item.field("categories");
            categories.insert(item.uuid.clone(), cat.split(',').filter(|c| !c.is_empty()).map(str::to_string).collect());
            kinds.insert(item.uuid.clone(), item.field("type"));
            view.row(&env, &item.uuid, &item.children)
        })
        .collect();
    let fields: Vec<String> = view.metas.iter().map(|(name, _)| name.clone()).collect();
    let filter = move |row: &Map<String, Value>| {
        let kind = row.get("type").and_then(Value::as_str).unwrap_or("");
        let row_cats: Vec<&str> = row.get("categories").and_then(Value::as_str).unwrap_or("").split(',').collect();
        (types.is_empty() || types.iter().any(|t| t == kind)) && (cats.is_empty() || cats.iter().any(|c| row_cats.contains(&c.as_str())))
    };
    let mut result = mvc::grid_fetch(rows, body, &fields, &["name"], &filter);
    let groups = list_user_groups(doc).to_value();
    if let Some(rows) = result.get_mut("rows").and_then(Value::as_array_mut) {
        for row in rows {
            let Some(obj) = row.as_object_mut() else { continue };
            let uuid = obj.get("uuid").and_then(Value::as_str).unwrap_or("").to_string();
            let uuids: Vec<Value> = categories.get(&uuid).cloned().unwrap_or_default().into_iter().map(Value::String).collect();
            obj.insert("categories_uuid".into(), Value::Array(uuids));
            if kinds.get(&uuid).map(String::as_str) == Some("authgroup") {
                let content = obj.get("content").and_then(Value::as_str).unwrap_or("").to_string();
                let names: Vec<String> = content
                    .split(',')
                    .filter_map(|gid| groups.get(gid).and_then(|g| g.get("name")).and_then(Value::as_str).map(str::to_string))
                    .collect();
                obj.insert("content".into(), Value::String(names.join(",")));
            }
        }
    }
    result
}

/// `getItemAction`: `getBase` plus every alias name in `content` (unselected) with descriptions.
pub async fn get_item(app: &App, uuid: Option<&str>) -> ONode {
    let dir = mvc::models_dir();
    let (Ok(model), Ok(doc)) = (mvc::load_model(&dir, MODEL), mvc::load_doc(app)) else {
        return ONode::V(json!([]));
    };
    let stats = table_stats(app).await;
    item_nodes(&dir, &model, &doc, &stats, uuid)
}

pub fn item_nodes(dir: &Path, model: &Model, doc: &Document, stats: &Map<String, Value>, uuid: Option<&str>) -> ONode {
    let env = Env::new(dir.to_path_buf(), doc);
    let view = view(&env, model);
    let all = items(model, doc, dir, Some(stats));
    let children = match uuid.filter(|u| !u.is_empty()) {
        Some(uuid) => match all.iter().find(|item| item.uuid == uuid) {
            Some(item) => item.children.clone(),
            None => return ONode::V(json!([])),
        },
        None => match model.new_item(ALIAS.path) {
            Ok((_, children)) => children,
            Err(_) => return ONode::V(json!([])),
        },
    };
    let mut nodes = view.nodes(&env, &children);
    let content = children
        .iter()
        .find(|(key, _)| key == "content")
        .and_then(|(_, value)| match value {
            NodeValue::Leaf(text) => Some(text.clone()),
            _ => None,
        })
        .unwrap_or_default();
    // AliasContentField::getNodeData(): every stored line, selected
    let mut entries: Vec<(String, Vec<(String, ONode)>)> =
        content.split('\n').map(|line| (line.to_string(), vec![("value".into(), ONode::s(line)), ("selected".into(), ONode::V(json!(1)))])).collect();
    entries.dedup_by(|a, b| a.0 == b.0);
    for item in &all {
        let name = item.field("name");
        let description = item.field("description");
        match entries.iter_mut().find(|(key, _)| *key == name) {
            Some((_, entry)) => entry.push(("description".into(), ONode::s(description))),
            None => entries.push((
                name.clone(),
                vec![("selected".into(), ONode::V(json!(0))), ("value".into(), ONode::s(name)), ("description".into(), ONode::s(description))],
            )),
        }
    }
    if uuid.is_none_or(str::is_empty) {
        // the new (unnamed) item is part of the iteration in PHP: "" gets its empty description
        if let Some((_, entry)) = entries.iter_mut().find(|(key, _)| key.is_empty()) {
            entry.push(("description".into(), ONode::s("")));
        }
    }
    nodes.set("content", ONode::M(entries.into_iter().map(|(key, entry)| (key, ONode::M(entry))).collect()));
    ONode::M(vec![("alias".into(), nodes)])
}

/// `getAliasUuidAction`: `iterateItems()` includes the generated aliases (`__lan_network`,
/// `bogons`, ...), whose uuid is their name.
fn get_alias_uuid(app: &App, name: &str) -> Value {
    let dir = mvc::models_dir();
    let rows = mvc::load_doc(app).map(|doc| mvc::all_aliases(&dir, &doc)).unwrap_or_default();
    match rows.into_iter().find(|(key, fields)| fields.get("name").map(String::as_str).unwrap_or(key) == name) {
        Some((uuid, _)) => json!({"uuid": uuid}),
        None => json!([]),
    }
}

// --- rename / in-use -------------------------------------------------------

/// `Alias::getAliasSource()`: legacy and MVC places that name aliases.
const SOURCES: [(&[&str], &[&str]); 35] = [
    (&["filter", "rule"], &["source", "address"]),
    (&["filter", "rule"], &["source", "network"]),
    (&["filter", "rule"], &["source", "port"]),
    (&["filter", "rule"], &["destination", "address"]),
    (&["filter", "rule"], &["destination", "network"]),
    (&["filter", "rule"], &["destination", "port"]),
    (&["filter", "scrub", "rule"], &["dst"]),
    (&["filter", "scrub", "rule"], &["src"]),
    (&["filter", "scrub", "rule"], &["dstport"]),
    (&["filter", "scrub", "rule"], &["srcport"]),
    (&["nat", "rule"], &["source", "address"]),
    (&["nat", "rule"], &["source", "network"]),
    (&["nat", "rule"], &["source", "port"]),
    (&["nat", "rule"], &["destination", "address"]),
    (&["nat", "rule"], &["destination", "network"]),
    (&["nat", "rule"], &["destination", "port"]),
    (&["nat", "rule"], &["target"]),
    (&["nat", "rule"], &["local-port"]),
    (&["nat", "outbound", "rule"], &["source", "network"]),
    (&["nat", "outbound", "rule"], &["sourceport"]),
    (&["nat", "outbound", "rule"], &["destination", "address"]),
    (&["nat", "outbound", "rule"], &["destination", "network"]),
    (&["nat", "outbound", "rule"], &["dstport"]),
    (&["nat", "outbound", "rule"], &["target"]),
    (&["OPNsense", "Firewall", "Filter", "onetoone", "rule"], &["source_net"]),
    (&["OPNsense", "Firewall", "Filter", "onetoone", "rule"], &["destination_net"]),
    (&["OPNsense", "Firewall", "Filter", "rules", "rule"], &["source_net"]),
    (&["OPNsense", "Firewall", "Filter", "rules", "rule"], &["source_port"]),
    (&["OPNsense", "Firewall", "Filter", "rules", "rule"], &["destination_net"]),
    (&["OPNsense", "Firewall", "Filter", "rules", "rule"], &["destination_port"]),
    (&["OPNsense", "Firewall", "Filter", "snatrules", "rule"], &["source_net"]),
    (&["OPNsense", "Firewall", "Filter", "snatrules", "rule"], &["source_port"]),
    (&["OPNsense", "Firewall", "Filter", "snatrules", "rule"], &["destination_net"]),
    (&["OPNsense", "Firewall", "Filter", "snatrules", "rule"], &["destination_port"]),
    (&["OPNsense", "Firewall", "Filter", "snatrules", "rule"], &["target"]),
];

fn walk<'a>(root: &'a Element, path: &[&str]) -> Option<&'a Element> {
    path.iter().try_fold(root, |node, step| node.child(step))
}

fn walk_mut<'a>(root: &'a mut Element, path: &[&str]) -> Option<&'a mut Element> {
    let mut node = root;
    for step in path {
        node = node.child_where_mut(step, |_| true)?;
    }
    Some(node)
}

fn nth_mut<'a>(section: &'a mut Element, name: &str, index: usize) -> Option<&'a mut Element> {
    let mut seen = 0;
    section.child_where_mut(name, |_| {
        let hit = seen == index;
        seen += 1;
        hit
    })
}

/// `Alias::whereUsed`: legacy/MVC references plus aliases nesting `name`.
pub fn where_used(doc: &Document, all: &[Item], name: &str) -> Vec<(String, String)> {
    let mut used = Vec::new();
    for (section, field) in SOURCES {
        let (parent, leaf) = section.split_at(section.len() - 1);
        let Some(container) = walk(&doc.root, parent) else { continue };
        for (index, rule) in container.children_named(leaf[0]).enumerate() {
            let text = walk(rule, field).map(Element::text).unwrap_or_default();
            if text.split(',').any(|item| item == name) {
                let reference = format!("{}.{index}/{}", section.join("."), field.join("."));
                used.push((reference, rule.child("descr").map(Element::text).unwrap_or_default()));
            }
        }
    }
    for item in all.iter().filter(|item| !item.generated) {
        if matches!(item.field("type").as_str(), "geoip" | "urltable") {
            continue;
        }
        if item.field("content").split('\n').any(|entry| entry == name) {
            let descr = item.field("description");
            let shown = if descr.is_empty() { item.field("name") } else { descr };
            used.push((format!("aliases.alias.{}", item.uuid), shown));
        }
    }
    used
}

/// `Alias::refactor` on the stored config (legacy places and nested alias content).
fn refactor(doc: &mut Document, old: &str, new: &str) {
    for (section, field) in SOURCES {
        let (parent, leaf) = section.split_at(section.len() - 1);
        let count = walk(&doc.root, parent).map(|c| c.children_named(leaf[0]).count()).unwrap_or(0);
        for index in 0..count {
            let Some(container) = walk_mut(&mut doc.root, parent) else { break };
            let Some(rule) = nth_mut(container, leaf[0], index) else { continue };
            let Some(node) = walk_mut(rule, field) else { continue };
            let mut parts: Vec<String> = Vec::new();
            for part in node.text().split(',') {
                if !parts.iter().any(|p| p == part) {
                    parts.push(part.to_string());
                }
            }
            if let Some(slot) = parts.iter_mut().find(|p| *p == old) {
                *slot = new.to_string();
                node.set_text(&parts.join(","));
            }
        }
    }
    let Some(aliases) = walk_mut(&mut doc.root, &["OPNsense", "Firewall", "Alias", "aliases"]) else { return };
    let count = aliases.children_named("alias").count();
    for index in 0..count {
        let Some(alias) = nth_mut(aliases, "alias", index) else { continue };
        if alias.child("type").map(Element::text).as_deref() == Some("geoip") {
            continue;
        }
        let Some(content) = alias.child_where_mut("content", |_| true) else { continue };
        let mut parts: Vec<String> = Vec::new();
        for part in content.text().split('\n') {
            if !parts.iter().any(|p| p == part) {
                parts.push(part.to_string());
            }
        }
        if let Some(slot) = parts.iter_mut().find(|p| *p == old) {
            *slot = new.to_string();
            content.set_text(&parts.join("\n"));
        }
    }
}

fn set_item(app: &App, uuid: &str, body: Option<&Value>) -> Value {
    let new_name = body.and_then(|b| b.get("alias")).and_then(|a| a.get("name")).and_then(Value::as_str).unwrap_or("").to_string();
    let dir = mvc::models_dir();
    let old_name = mvc::load_doc(app)
        .ok()
        .and_then(|doc| mvc::model_rows(&dir, &doc, MODEL, ALIAS.path).into_iter().find(|(id, _)| id == uuid))
        .and_then(|(_, fields)| fields.get("name").cloned());
    let result = ALIAS.set(app, uuid, body);
    if result.get("result").and_then(Value::as_str) == Some("saved") {
        if let Some(old) = old_name.filter(|old| !new_name.is_empty() && *old != new_name) {
            let _guard = app.inner.gate.lock().expect("lock");
            if let Ok(mut doc) = mvc::load_doc(app) {
                refactor(&mut doc, &old, &new_name);
                let _ = mvc::store_doc(app, &doc);
            }
        }
    }
    result
}

fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn del_item(app: &App, uuids: &str) -> Value {
    let dir = mvc::models_dir();
    if let (Ok(model), Ok(doc)) = (mvc::load_model(&dir, MODEL), mvc::load_doc(app)) {
        let all = items(&model, &doc, &dir, None);
        for uuid in uuids.split(',').filter(|u| !u.is_empty()) {
            let Some(item) = all.iter().find(|item| item.uuid == uuid && !item.generated) else { continue };
            let name = item.field("name");
            let uses = where_used(&doc, &all, &name);
            if !uses.is_empty() {
                let listed: String = uses.iter().map(|(key, value)| escape_html(&format!("\n[{key}] {value}"))).collect();
                return user_error(&format!("Cannot delete alias {name}. Currently in use by {listed}"), "Alias in use");
            }
        }
    }
    ALIAS.del(app, uuids)
}

// --- lists ----------------------------------------------------------------

fn contrib_dir() -> PathBuf {
    PathBuf::from("/usr/local/opnsense/contrib")
}

/// `listCountriesAction` from `iana/tzdata-iso3166.tab` and `iana/tzdata-zone.tab`.
pub fn list_countries(contrib: &Path) -> ONode {
    let mut rows: Vec<(String, String, Option<String>)> = vec![("EU".into(), "Unclassified".into(), Some("Europe".into()))];
    let iso = std::fs::read_to_string(contrib.join("iana/tzdata-iso3166.tab")).unwrap_or_default();
    for line in iso.lines().map(str::trim) {
        if line.len() > 3 && !line.starts_with('#') {
            let (code, name) = line.split_at(2);
            let code = code.to_string();
            let entry = (code.clone(), name.trim().to_string(), None);
            match rows.iter_mut().find(|row| row.0 == code) {
                Some(row) => *row = entry,
                None => rows.push(entry),
            }
        }
    }
    let zones = std::fs::read_to_string(contrib.join("iana/tzdata-zone.tab")).unwrap_or_default();
    for line in zones.lines() {
        if line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.first().map(|c| c.len()) != Some(2) || parts.len() < 3 || !parts[2].contains('/') {
            continue;
        }
        if let Some(row) = rows.iter_mut().find(|row| row.0 == parts[0]) {
            if row.2.is_none() {
                row.2 = parts[2].split('/').next().map(str::to_string);
            }
        }
    }
    ONode::M(
        rows.into_iter()
            .map(|(code, name, region)| {
                (code, ONode::M(vec![("name".into(), ONode::s(name)), ("region".into(), ONode::V(region.map(Value::String).unwrap_or(Value::Null)))]))
            })
            .collect(),
    )
}

/// `listUserGroupsAction`: `system/group` keyed by gid (ksort), without `all`.
pub fn list_user_groups(doc: &Document) -> ONode {
    let mut groups: Vec<(String, String)> = doc
        .root
        .child("system")
        .map(|system| {
            system
                .children_named("group")
                .map(|group| (group.child("gid").map(Element::text).unwrap_or_default(), group.child("name").map(Element::text).unwrap_or_default()))
                .filter(|(_, name)| name != "all")
                .collect()
        })
        .unwrap_or_default();
    groups.sort_by(|a, b| php_key_cmp(&a.0, &b.0));
    groups.dedup_by(|a, b| a.0 == b.0);
    if groups.is_empty() {
        return ONode::V(json!([]));
    }
    ONode::M(groups.into_iter().map(|(gid, name)| (gid.clone(), ONode::M(vec![("name".into(), ONode::s(name)), ("gid".into(), ONode::s(gid))]))).collect())
}

/// PHP `ksort` default ordering: numeric keys numerically, otherwise byte order.
fn php_key_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    match (a.parse::<i64>(), b.parse::<i64>()) {
        (Ok(x), Ok(y)) => x.cmp(&y),
        _ => a.cmp(b),
    }
}

/// `listNetworkAliasesAction`: every alias except external and port types, by name.
fn list_network_aliases(app: &App) -> ONode {
    let dir = mvc::models_dir();
    let (Ok(model), Ok(doc)) = (mvc::load_model(&dir, MODEL), mvc::load_doc(app)) else {
        return ONode::V(json!([]));
    };
    network_aliases(&dir, &model, &doc)
}

pub fn network_aliases(dir: &Path, model: &Model, doc: &Document) -> ONode {
    let mut out: Vec<(String, String)> = items(model, doc, dir, None)
        .iter()
        .filter(|item| !matches!(item.field("type").as_str(), "external" | "port"))
        .map(|item| (item.field("name"), item.field("description")))
        .collect();
    out.sort_by(|a, b| php_key_cmp(&a.0, &b.0));
    out.dedup_by(|a, b| a.0 == b.0);
    if out.is_empty() {
        return ONode::V(json!([]));
    }
    ONode::M(out.into_iter().map(|(name, descr)| (name.clone(), ONode::M(vec![("name".into(), ONode::s(name)), ("description".into(), ONode::s(descr))]))).collect())
}

// --- GeoIP settings ----------------------------------------------------------

fn geoip_url(doc: &Document) -> String {
    walk(&doc.root, &["OPNsense", "Firewall", "Alias", "geoip", "url"]).map(Element::text).unwrap_or_default()
}

/// `getGeoIPAction` (GET only).
async fn get_geo_ip(app: &App, is_get: bool) -> ONode {
    if !is_get {
        return ONode::V(json!([]));
    }
    let Ok(doc) = mvc::load_doc(app) else { return ONode::V(json!([])) };
    let stats = mvc::configd_json(app, "filter geoip stats").await.unwrap_or_else(|| json!({}));
    let dir = mvc::models_dir();
    let usages = mvc::load_model(&dir, MODEL).map(|model| items(&model, &doc, &dir, None).iter().filter(|i| i.field("type") == "geoip").count()).unwrap_or(0);
    geo_ip_nodes(&doc, usages, &stats)
}

pub fn geo_ip_nodes(doc: &Document, usages: usize, stats: &Value) -> ONode {
    let mut geoip = ONode::M(vec![("url".into(), ONode::s(geoip_url(doc))), ("usages".into(), ONode::V(json!(usages)))]);
    let mirror = walk(&doc.root, &["system", "firmware", "mirror"]).map(Element::text).unwrap_or_default();
    if !mirror.is_empty() {
        geoip.set("subscription", ONode::V(Value::Bool(mirror.contains("opnsense-update.deciso.com"))));
    }
    geoip.set("address_count", ONode::V(json!(0)));
    if let Some(map) = stats.as_object() {
        for (key, value) in map {
            geoip.set(key, ONode::V(value.clone()));
        }
    }
    ONode::M(vec![("alias".into(), ONode::M(vec![("geoip".into(), geoip)]))])
}

/// `getAction`: the whole model's nodes (geoip and every alias).
async fn get_model(app: &App, is_get: bool) -> ONode {
    if !is_get {
        return ONode::V(json!([]));
    }
    let dir = mvc::models_dir();
    let (Ok(model), Ok(doc)) = (mvc::load_model(&dir, MODEL), mvc::load_doc(app)) else {
        return ONode::V(json!([]));
    };
    let stats = table_stats(app).await;
    let env = Env::new(dir.clone(), &doc);
    let view = view(&env, &model);
    let aliases: Vec<(String, ONode)> = items(&model, &doc, &dir, Some(&stats))
        .into_iter()
        .map(|item| {
            let mut node = view.nodes(&env, &item.children);
            // AliasContentField::getNodeData(): every line (an empty content is one
            // empty line) as {value, selected: 1}, keyed once per line like a PHP array.
            let mut entries: Vec<(String, ONode)> = Vec::new();
            for line in item.field("content").split('\n') {
                if !entries.iter().any(|(key, _)| key == line) {
                    entries.push((line.to_string(), ONode::M(vec![("value".into(), ONode::s(line)), ("selected".into(), ONode::V(json!(1)))])));
                }
            }
            node.set("content", ONode::M(entries));
            (item.uuid.clone(), node)
        })
        .collect();
    ONode::M(vec![(
        "alias".into(),
        ONode::M(vec![
            ("geoip".into(), ONode::M(vec![("url".into(), ONode::s(geoip_url(&doc)))])),
            ("aliases".into(), ONode::M(vec![("alias".into(), ONode::M(aliases))])),
        ]),
    )])
}

/// `setAction` as the GeoIP tab uses it: `{"alias": {"geoip": {"url": ...}}}`.
fn set_model(app: &App, body: Option<&Value>) -> Value {
    let Some(posted) = body.and_then(|b| b.get("alias")).and_then(Value::as_object) else {
        return json!({"result": "failed"});
    };
    let _guard = app.inner.gate.lock().expect("lock");
    let dir = mvc::models_dir();
    let (Ok(model), Ok(mut doc)) = (mvc::load_model(&dir, MODEL), mvc::load_doc(app)) else {
        return json!({"result": "failed"});
    };
    let mut bound = model.bind(&doc);
    if let Err(message) = Model::apply_map(&model.items, &mut bound.nodes, posted) {
        return json!({"result": "failed", "errorMessage": message});
    }
    let mut validations = Map::new();
    let catalog = Catalog::from_document(&doc);
    for issue in model.validate_with(&bound, &catalog) {
        // only the posted top-level sections, as PHP validates changed fields
        let top = issue.reference.split('.').next().unwrap_or("");
        if posted.contains_key(top) && top != "aliases" {
            validations.insert(format!("alias.{}", issue.reference), Value::String(issue.message));
        }
    }
    if !validations.is_empty() {
        return json!({"result": "failed", "validations": validations});
    }
    model.write(&mut doc, &bound);
    if let Err(message) = mvc::store_doc(app, &doc) {
        return json!({"result": "failed", "errorMessage": message});
    }
    json!({"result": "saved"})
}

// --- actions -----------------------------------------------------------------

async fn reconfigure(app: &App, post: bool) -> Value {
    if !post {
        return json!({"status": "failed"});
    }
    mvc::configd(app, "filter reload skip_alias").await;
    mvc::configd(app, "template reload OPNsense/Filter").await;
    let refreshed = mvc::configd_json(app, "filter refresh_aliases").await.unwrap_or(Value::Null);
    let messages: Vec<String> =
        refreshed.get("messages").and_then(Value::as_array).map(|m| m.iter().map(|v| v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string())).collect()).unwrap_or_default();
    if !messages.is_empty() {
        return user_error(&messages.join("\n"), "Alias");
    }
    // configdRun("cron restart", true): detached, the reply is not awaited by PHP
    mvc::configd(app, "&cron restart").await;
    json!({"status": "ok"})
}

async fn update(app: &App, post: bool, action: Option<&str>) -> Value {
    match action {
        Some(action @ ("geoip" | "bogons")) if post => {
            mvc::configdp(app, "filter update", &[action]).await;
            json!({"status": "ok", "message": "Update completed"})
        }
        _ => json!({"status": "failed", "message": "Error updating action"}),
    }
}

fn raw(children: &[(String, NodeValue)]) -> Value {
    Value::Object(
        children
            .iter()
            .map(|(key, value)| {
                let value = match value {
                    NodeValue::Leaf(text) => Value::String(text.clone()),
                    NodeValue::Container(inner) => raw(inner),
                    NodeValue::Array(_) => json!({}),
                };
                (key.clone(), value)
            })
            .collect(),
    )
}

/// `exportAction`: raw nodes (all, or the posted `ids`), pretty-printed for download.
fn export(app: &App, body: &Value) -> Response {
    let dir = mvc::models_dir();
    let (Ok(model), Ok(doc)) = (mvc::load_model(&dir, MODEL), mvc::load_doc(app)) else {
        return axum::Json(json!({"result": "failed"})).into_response();
    };
    let payload = export_payload(&dir, &model, &doc, &list_param(body, "ids"));
    let text = serde_json::to_string_pretty(&payload).unwrap_or_default();
    ([(header::CONTENT_TYPE, "application/json; charset=UTF-8")], text).into_response()
}

pub fn export_payload(dir: &Path, model: &Model, doc: &Document, ids: &[String]) -> Value {
    let all = items(model, doc, dir, None);
    let mut aliases = Map::new();
    for item in all.iter().filter(|item| ids.is_empty() || ids.contains(&item.uuid)) {
        aliases.insert(item.uuid.clone(), raw(&item.children));
    }
    if ids.is_empty() {
        json!({"geoip": {"url": geoip_url(doc)}, "aliases": {"alias": aliases}})
    } else {
        json!({"aliases": {"alias": aliases}})
    }
}

/// `importAction`: add or update aliases by name, all or nothing.
fn import(app: &App, body: Option<&Value>) -> Value {
    let mut result = json!({"existing": 0, "new": 0, "status": "failed"});
    let Some(source) = body.and_then(|b| b.get("data")).and_then(|d| d.get("aliases")).and_then(|a| a.get("alias")).and_then(Value::as_object) else {
        return result;
    };
    let _guard = app.inner.gate.lock().expect("lock");
    let dir = mvc::models_dir();
    let (Ok(model), Ok(mut doc)) = (mvc::load_model(&dir, MODEL), mvc::load_doc(app)) else {
        return result;
    };
    let Ok(schema) = model.item_schema(ALIAS.path).map(<[_]>::to_vec) else { return result };
    let mut bound = model.bind(&doc);
    let mut rows = model.array(&bound, ALIAS.path).cloned().unwrap_or_default();
    let mut mapping: Vec<(String, String)> = Vec::new();
    let (mut existing, mut added) = (0, 0);
    for (source_uuid, content) in source {
        let Some(map) = content.as_object() else { continue };
        let name = map.get("name").and_then(Value::as_str).unwrap_or("");
        if name.is_empty() || map.get("type").and_then(Value::as_str) == Some("internal") {
            continue;
        }
        let strings: Map<String, Value> = map
            .iter()
            .filter(|(_, v)| !v.is_object() && !v.is_array())
            .map(|(k, v)| (k.clone(), Value::String(v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string()))))
            .collect();
        let index = rows.iter().position(|row| mvc::leaves(&row.children, "").get("name").map(String::as_str) == Some(name));
        let index = match index {
            Some(index) => {
                existing += 1;
                index
            }
            None => {
                let Ok((uuid, children)) = model.new_item(ALIAS.path) else { continue };
                rows.push(opn_model::ArrayItem { uuid, children });
                added += 1;
                rows.len() - 1
            }
        };
        if let Err(message) = Model::apply_map(&schema, &mut rows[index].children, &strings) {
            result["validations"] = json!({ format!("{source_uuid}.name"): message });
            return result;
        }
        mapping.push((rows[index].uuid.clone(), source_uuid.clone()));
    }
    result["existing"] = json!(existing);
    result["new"] = json!(added);
    if model.replace_items(&mut bound, ALIAS.path, rows).is_err() {
        return result;
    }
    let catalog = Catalog::from_document(&doc);
    let mut validations = Map::new();
    for issue in model.validate_with(&bound, &catalog) {
        let parts: Vec<&str> = issue.reference.split('.').collect();
        if parts.len() < 2 {
            continue;
        }
        let (uuid, field) = (parts[parts.len() - 2], parts[parts.len() - 1]);
        if let Some((_, source_uuid)) = mapping.iter().find(|(target, _)| target == uuid) {
            validations.insert(format!("{source_uuid}.{field}"), Value::String(issue.message));
        }
    }
    if !validations.is_empty() {
        result["validations"] = Value::Object(validations);
        return result;
    }
    model.write(&mut doc, &bound);
    if mvc::store_doc(app, &doc).is_ok() {
        result["status"] = json!("ok");
    }
    result
}

// ---------------------------------------------------------------------------
// AliasUtilController

fn not_an_address(text: &str) -> bool {
    text.chars().any(|ch| !(ch.is_ascii_digit() || ('a'..='f').contains(&ch) || matches!(ch, ':' | '.' | '/' | '_')))
}

async fn alias_util(app: &App, request: &Request<'_>) -> Option<Response> {
    let body = mvc::query_and_body(request.uri, request.body);
    let post = !request.is_get;
    let name = request.arg(0).unwrap_or("");
    let address = body.get("address").and_then(Value::as_str).map(str::to_string);
    match request.action {
        "aliases" => {
            // json_decode() of the reply; null when configd does not answer JSON
            let Some(Value::Array(list)) = mvc::configd_json(app, "filter list tables").await else {
                return ok(Value::Null);
            };
            let mut tables: Vec<Value> = list;
            tables.sort_by(|a, b| natcmp(a.as_str().unwrap_or(""), b.as_str().unwrap_or("")));
            ok(Value::Array(tables))
        }
        "list" => {
            let reply = mvc::configdp(app, "filter list table", &[name]).await;
            let data: Value = serde_json::from_str(reply.trim()).unwrap_or(Value::Null);
            let records: Vec<Map<String, Value>> =
                data.get("items").and_then(Value::as_array).map(|items| items.iter().filter_map(|i| i.as_object().cloned()).collect()).unwrap_or_default();
            ok(mvc::recordset_search(records, &body, None, &mut |_| true, None))
        }
        "flush" => {
            if !post {
                return ok(json!({"status": "failed"}));
            }
            mvc::configdp(app, "filter delete table", &[name, "ALL"]).await;
            ok(json!({"status": "done"}))
        }
        "delete" => {
            let (true, Some(address)) = (post, address) else { return ok(json!({"status": "failed"})) };
            if table_edit(app, name, &address, false) {
                mvc::configd(app, "template reload OPNsense/Filter").await;
            }
            mvc::configdp(app, "filter delete table", &[name, &address]).await;
            ok(json!({"status": "done"}))
        }
        "add" => {
            let (true, Some(address)) = (post, address) else { return ok(json!({"status": "failed"})) };
            if not_an_address(&address) {
                return ok(json!({"status": "not_an_address"}));
            }
            let dir = mvc::models_dir();
            let known = match (mvc::load_model(&dir, MODEL), mvc::load_doc(app)) {
                (Ok(model), Ok(doc)) => items(&model, &doc, &dir, None).iter().any(|item| item.field("name") == name),
                _ => false,
            };
            if !known {
                return ok(json!({"status": "failed", "status_msg": format!("nonexistent alias {name}")}));
            }
            let stored = table_address(app, name, &address);
            if table_edit(app, name, &address, true) {
                mvc::configd(app, "template reload OPNsense/Filter").await;
            }
            mvc::configdp(app, "filter add table", &[name, &stored]).await;
            ok(json!({"status": "done"}))
        }
        "find_references" => {
            let Some(ip) = body.get("ip").and_then(Value::as_str).filter(|_| post) else {
                return ok(json!({"status": "IP parameter not specified!"}));
            };
            if not_an_address(ip) {
                return ok(json!({"status": "Not an IP address!"}));
            }
            let reply = mvc::configdp(app, "filter find_table_references", &[ip]).await;
            ok(serde_json::from_str(reply.trim()).unwrap_or(Value::Null))
        }
        _ => None,
    }
}

/// The address as `addAction` stores and loads it (a network alias gets a mask).
fn table_address(app: &App, name: &str, address: &str) -> String {
    let dir = mvc::models_dir();
    let kind = mvc::load_doc(app)
        .ok()
        .and_then(|doc| mvc::model_rows(&dir, &doc, MODEL, ALIAS.path).into_iter().find(|(_, f)| f.get("name").map(String::as_str) == Some(name)))
        .and_then(|(_, f)| f.get("type").cloned())
        .unwrap_or_default();
    if kind == "network" && !address.contains('/') {
        format!("{address}/{}", if address.contains(':') { 128 } else { 32 })
    } else {
        address.to_string()
    }
}

/// Keep a host/network alias's stored content in step with a table add/delete.
/// Returns true when config.xml was written.
fn table_edit(app: &App, name: &str, address: &str, add: bool) -> bool {
    let _guard = app.inner.gate.lock().expect("lock");
    let Ok(mut doc) = mvc::load_doc(app) else { return false };
    let Some(aliases) = walk_mut(&mut doc.root, &["OPNsense", "Firewall", "Alias", "aliases"]) else { return false };
    let Some(alias) = aliases.child_where_mut("alias", |a| a.child("name").map(Element::text).as_deref() == Some(name)) else { return false };
    let kind = alias.child("type").map(Element::text).unwrap_or_default();
    if kind != "host" && kind != "network" {
        return false;
    }
    let content = alias.child_mut("content");
    let mut lines: Vec<String> = if content.text().is_empty() { Vec::new() } else { content.text().split('\n').map(str::to_string).collect() };
    let changed = if add {
        let mut entry = address.to_string();
        if !entry.contains('/') && kind == "network" {
            entry = format!("{entry}/{}", if entry.contains(':') { 128 } else { 32 });
        }
        // PHP tests `!array_search(...)`: an entry at index 0 counts as missing
        if lines.iter().position(|line| *line == entry).unwrap_or(0) == 0 {
            lines.push(entry);
            true
        } else {
            false
        }
    } else {
        let masked = if address.contains('/') { address.to_string() } else { format!("{address}/{}", if address.contains(':') { 128 } else { 32 }) };
        let before = lines.len();
        for candidate in [masked, address.to_string()] {
            if let Some(index) = lines.iter().position(|line| *line == candidate) {
                lines.remove(index);
            }
        }
        lines.len() != before
    };
    if changed {
        content.set_text(&lines.join("\n"));
        return mvc::store_doc(app, &doc).is_ok();
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{fake_configd, send};

    const TABLE_SIZE: &str = include_str!("../../../testdata/firewall/alias/table_size.json");
    const LIST_TABLE: &str = include_str!("../../../testdata/firewall/alias/list_table_bogons.json");

    fn app_with(socket: PathBuf) -> (App, PathBuf) {
        mvc::use_test_models();
        let dir = std::env::temp_dir().join(format!("opn-fw-alias-{}", crate::tests::uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.xml");
        std::fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/firewall/config.xml"), &config).unwrap();
        let model = Model::parse("<model><mount>//OPNsense/cron</mount><items/></model>").unwrap();
        (App::with_socket(config, model, socket), dir)
    }

    fn reply(event: &str) -> &'static str {
        if event.starts_with("filter diag table_size") {
            TABLE_SIZE
        } else if event.starts_with("filter list tables") {
            r#"["sshlockout","bogons","__lan_network","virusprot","bogonsv6"]"#
        } else if event.starts_with("filter list table") {
            LIST_TABLE
        } else if event.starts_with("filter refresh_aliases") {
            r#"{"status": "ok"}"#
        } else {
            "OK"
        }
    }

    #[tokio::test]
    async fn search_lists_generated_aliases_with_live_counters() {
        let (socket, seen, thread) = fake_configd(reply, 1);
        let (app, dir) = app_with(socket);
        let found = send(&app, "POST", "/api/firewall/alias/search_item", r#"{"current":1,"rowCount":50,"sort":{}}"#).await;
        let names: Vec<&str> = found["rows"].as_array().unwrap().iter().map(|r| r["name"].as_str().unwrap()).collect();
        assert_eq!(names, vec!["bogons", "bogonsv6", "sshlockout", "virusprot", "__lan_network", "__lo0_network"], "{found}");
        let bogons = &found["rows"][0];
        assert_eq!(bogons["uuid"], "bogons");
        assert_eq!(bogons["%type"], "External (advanced)");
        assert_eq!(bogons["description"], "bogon networks (internal)");
        assert_eq!(bogons["categories_uuid"], json!([]));
        assert_eq!(found["rows"][4]["%type"], "Internal (automatic)");
        assert_eq!(found["rows"][4]["description"], "lan net");
        assert_eq!(found["rows"][2]["current_items"], "0", "{found}");
        thread.join().unwrap();
        assert!(seen.lock().unwrap()[0].starts_with("filter diag table_size"));
        let typed = send(&app, "POST", "/api/firewall/alias/search_item", r#"{"type":["internal"]}"#).await;
        assert_eq!(typed["total"], 2, "{typed}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn add_rename_and_delete_follow_php() {
        let (app, dir) = app_with(PathBuf::from("/nonexistent/configd.socket"));
        let added = send(&app, "POST", "/api/firewall/alias/add_item", r#"{"alias":{"enabled":"1","name":"agent_firewall_test","type":"host","content":"192.0.2.1\n192.0.2.2","description":"agent-firewall-test"}}"#).await;
        assert_eq!(added["result"], "saved", "{added}");
        let uuid = added["uuid"].as_str().unwrap().to_string();
        let nested = send(&app, "POST", "/api/firewall/alias/add_item", r#"{"alias":{"enabled":"1","name":"agent_nest","type":"host","content":"agent_firewall_test"}}"#).await;
        assert_eq!(nested["result"], "saved", "{nested}");
        let nested_uuid = nested["uuid"].as_str().unwrap().to_string();

        let got = send(&app, "GET", &format!("/api/firewall/alias/get_item/{uuid}"), "").await;
        assert_eq!(got["alias"]["content"]["192.0.2.1"]["selected"], 1, "{got}");
        assert_eq!(got["alias"]["content"]["bogons"]["selected"], 0);
        assert_eq!(got["alias"]["content"]["bogons"]["description"], "bogon networks (internal)");
        assert_eq!(got["alias"]["type"]["host"]["selected"], 1);
        assert_eq!(got["alias"]["proto"]["IPv4"]["value"], "IPv4");

        let refused = send(&app, "POST", &format!("/api/firewall/alias/del_item/{uuid}"), "{}").await;
        assert_eq!(refused["errorTitle"], "Alias in use", "{refused}");
        assert!(refused["errorMessage"].as_str().unwrap().contains(&format!("[aliases.alias.{nested_uuid}] agent_nest")));

        let renamed = send(&app, "POST", &format!("/api/firewall/alias/set_item/{uuid}"), r#"{"alias":{"name":"agent_renamed"}}"#).await;
        assert_eq!(renamed["result"], "saved", "{renamed}");
        let nest = send(&app, "GET", &format!("/api/firewall/alias/get_item/{nested_uuid}"), "").await;
        assert_eq!(nest["alias"]["content"]["agent_renamed"]["selected"], 1, "{nest}");

        let uuid_of = send(&app, "GET", "/api/firewall/alias/get_alias_uuid/agent_renamed", "").await;
        assert_eq!(uuid_of["uuid"], uuid.as_str());
        let missing = send(&app, "GET", "/api/firewall/alias/get_alias_uuid/nope", "").await;
        assert_eq!(missing, json!([]));
        // Generated aliases answer with their name as uuid (the stock GUI: {"uuid":"bogons"}).
        assert_eq!(send(&app, "GET", "/api/firewall/alias/get_alias_uuid/bogons", "").await, json!({"uuid": "bogons"}));
        assert_eq!(send(&app, "GET", "/api/firewall/alias/get_alias_uuid/__lan_network", "").await, json!({"uuid": "__lan_network"}));

        // PHP checks each uuid before deleting any: the nested alias still holds the other one
        let refused = send(&app, "POST", &format!("/api/firewall/alias/del_item/{uuid},{nested_uuid}"), "{}").await;
        assert_eq!(refused["errorTitle"], "Alias in use", "{refused}");
        let gone = send(&app, "POST", &format!("/api/firewall/alias/del_item/{nested_uuid}"), "{}").await;
        assert_eq!(gone["result"], "deleted", "{gone}");
        let gone = send(&app, "POST", &format!("/api/firewall/alias/del_item/{uuid}"), "{}").await;
        assert_eq!(gone["result"], "deleted", "{gone}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn lists_and_geoip_have_php_shapes() {
        let (app, dir) = app_with(PathBuf::from("/nonexistent/configd.socket"));
        let nets = send(&app, "GET", "/api/firewall/alias/list_network_aliases", "").await;
        assert_eq!(nets["__lan_network"], json!({"name": "__lan_network", "description": "lan net"}), "{nets}");
        assert!(nets.get("bogons").is_none());
        let geo = send(&app, "GET", "/api/firewall/alias/get_geo_ip", "").await;
        assert_eq!(geo["alias"]["geoip"]["url"], "");
        assert_eq!(geo["alias"]["geoip"]["usages"], 0);
        assert_eq!(geo["alias"]["geoip"]["address_count"], 0);
        let bad = send(&app, "POST", "/api/firewall/alias/set", r#"{"alias":{"geoip":{"url":"not a url"}}}"#).await;
        assert_eq!(bad["result"], "failed", "{bad}");
        assert!(bad["validations"]["alias.geoip.url"].is_string(), "{bad}");
        let good = send(&app, "POST", "/api/firewall/alias/set", r#"{"alias":{"geoip":{"url":"https://example.com/geo.zip"}}}"#).await;
        assert_eq!(good["result"], "saved", "{good}");
        let geo = send(&app, "GET", "/api/firewall/alias/get_geo_ip", "").await;
        assert_eq!(geo["alias"]["geoip"]["url"], "https://example.com/geo.zip");
        let failed = send(&app, "POST", "/api/firewall/alias/update/other", "{}").await;
        assert_eq!(failed["status"], "failed");
        let countries = list_countries(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/testdata/firewall/alias/contrib"))).to_value();
        assert_eq!(countries["EU"], json!({"name": "Unclassified", "region": "Europe"}));
        assert_eq!(countries["NL"]["region"], "Europe", "{}", countries["NL"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn alias_util_reads_tables_through_configd() {
        let (socket, seen, thread) = fake_configd(reply, 4);
        let (app, dir) = app_with(socket);
        let tables = send(&app, "GET", "/api/firewall/alias_util/aliases", "").await;
        assert_eq!(tables, json!(["bogons", "bogonsv6", "sshlockout", "virusprot", "__lan_network"]));
        let listed = send(&app, "POST", "/api/firewall/alias_util/list/bogons", r#"{"current":1,"rowCount":2}"#).await;
        assert_eq!(listed["rowCount"], 2, "{listed}");
        assert!(listed["total"].as_u64().unwrap() >= 2);
        let refused = send(&app, "POST", "/api/firewall/alias_util/add/bogons", r#"{"address":"x;rm"}"#).await;
        assert_eq!(refused["status"], "not_an_address");
        let unknown = send(&app, "POST", "/api/firewall/alias_util/add/nope", r#"{"address":"192.0.2.1"}"#).await;
        assert_eq!(unknown["status"], "failed");
        let flushed = send(&app, "POST", "/api/firewall/alias_util/flush/agent_firewall_test", "{}").await;
        assert_eq!(flushed["status"], "done");
        let get_flush = send(&app, "GET", "/api/firewall/alias_util/flush/agent_firewall_test", "").await;
        assert_eq!(get_flush["status"], "failed");
        let bad_ip = send(&app, "POST", "/api/firewall/alias_util/find_references", r#"{"ip":"zz"}"#).await;
        assert_eq!(bad_ip["status"], "Not an IP address!");
        let refs = send(&app, "POST", "/api/firewall/alias_util/find_references", r#"{"ip":"192.0.2.1"}"#).await;
        let _ = refs;
        thread.join().unwrap();
        let events = seen.lock().unwrap().clone();
        assert!(events.iter().any(|e| e == "filter delete table 'agent_firewall_test' 'ALL'"), "{events:?}");
        assert!(events.iter().any(|e| e == "filter list table 'bogons'"), "{events:?}");
        let _ = std::fs::remove_dir_all(dir);
    }
}
