//! A small emulation of OPNsense's `ApiMutableModelControllerBase` for the
//! firewall area: `getNodes()` with option lists (keeping PHP's key order),
//! `UIModelGrid::fetch` rows with `%field` descriptions, `searchRecordsetBase`,
//! and the add/set/del/toggle wrappers. The model engine (`opn_model`) holds
//! the values and validates them; this module only shapes what PHP returns.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use axum::response::{IntoResponse, Response};
use axum::Json;
use opn_model::{ArrayItem, Document, Element, Model, NodeKind, NodeSchema, NodeValue};
use serde::ser::{Serialize, SerializeMap, Serializer};
use serde_json::{json, Map, Value};

use crate::App;

// ---------------------------------------------------------------------------
// Ordered JSON: PHP arrays keep insertion order, serde_json's Map sorts.

#[derive(Debug, Clone)]
pub enum ONode {
    V(Value),
    M(Vec<(String, ONode)>),
}

impl Serialize for ONode {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            ONode::V(value) => value.serialize(serializer),
            ONode::M(pairs) => {
                let mut map = serializer.serialize_map(Some(pairs.len()))?;
                for (key, value) in pairs {
                    map.serialize_entry(key, value)?;
                }
                map.end()
            }
        }
    }
}

impl ONode {
    pub fn s(text: impl Into<String>) -> Self {
        ONode::V(Value::String(text.into()))
    }

    pub fn to_value(&self) -> Value {
        match self {
            ONode::V(value) => value.clone(),
            ONode::M(pairs) => Value::Object(pairs.iter().map(|(key, value)| (key.clone(), value.to_value())).collect()),
        }
    }

    pub fn get(&self, key: &str) -> Option<&ONode> {
        match self {
            ONode::M(pairs) => pairs.iter().find(|(name, _)| name == key).map(|(_, value)| value),
            ONode::V(_) => None,
        }
    }

    pub fn set(&mut self, key: &str, value: ONode) {
        if let ONode::M(pairs) = self {
            if let Some(slot) = pairs.iter_mut().find(|(name, _)| name == key) {
                slot.1 = value;
            } else {
                pairs.push((key.to_string(), value));
            }
        }
    }
}

pub fn reply(node: ONode) -> Response {
    Json(node).into_response()
}

pub fn ok(value: Value) -> Option<Response> {
    Some(Json(value).into_response())
}

// ---------------------------------------------------------------------------
// Paths, config, configd

thread_local! {
    static MODELS_OVERRIDE: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// The model XML tree (`OPNSENSE_MODELS`); tests point this thread at `testdata/firewall/models`.
pub fn models_dir() -> PathBuf {
    MODELS_OVERRIDE.with(|cell| cell.borrow().clone()).unwrap_or_else(crate::models_root)
}

#[cfg(test)]
pub fn use_test_models() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/firewall/models");
    MODELS_OVERRIDE.with(|cell| *cell.borrow_mut() = Some(dir));
}

pub fn load_model(dir: &Path, relative: &str) -> Result<Model, String> {
    Model::load_file(dir.join(relative)).map_err(|err| err.to_string())
}

pub fn load_doc(app: &App) -> Result<Document, String> {
    crate::load_config(app)
}

pub fn store_doc(app: &App, document: &Document) -> Result<(), String> {
    crate::store_config(app, document)
}

pub async fn configd(app: &App, event: &str) -> String {
    crate::configd::run(&app.inner.configd_socket, event).await.unwrap_or_default()
}

/// `configdpRun`: each parameter is passed single-quoted, as `Backend::configdpRun` does.
pub async fn configdp(app: &App, action: &str, params: &[&str]) -> String {
    let mut event = action.to_string();
    for param in params {
        event.push_str(&format!(" '{}'", param.replace('\'', "")));
    }
    configd(app, &event).await
}

pub async fn configd_json(app: &App, event: &str) -> Option<Value> {
    serde_json::from_str(configd(app, event).await.trim()).ok()
}

// ---------------------------------------------------------------------------
// Field metadata read straight from the model XML.

#[derive(Debug, Clone, Default)]
pub struct Opt {
    pub key: String,
    pub label: String,
    pub group: Option<String>,
}

/// One `<Model>` source of a ModelRelationField: (source, items, display, filters).
pub type Relation = (String, String, String, Vec<(String, String)>);

#[derive(Debug, Clone, Default)]
pub struct FieldMeta {
    pub type_name: String,
    pub required: bool,
    pub multiple: bool,
    pub blank_desc: Option<String>,
    pub options: Vec<Opt>,
    pub relations: Vec<Relation>,
    pub populate_act: String,
    pub filters: Vec<(String, String)>,
    pub allow_dynamic: String,
    pub sorted: bool,
    /// `<AsList>Y</AsList>` (BaseSetField): getNodes() renders each value as a selected option.
    pub as_list: bool,
}

fn child_text(element: &Element, name: &str) -> Option<String> {
    element.element_children().find(|child| child.name == name).map(|child| child.text().trim().to_string())
}

fn is_yes(value: Option<String>) -> bool {
    value.is_some_and(|text| text.trim().eq_ignore_ascii_case("y"))
}

fn option_values(element: &Element, group: Option<&str>, out: &mut Vec<Opt>) {
    for child in element.element_children() {
        if child.has_element_child() {
            option_values(child, Some(&child.name), out);
            continue;
        }
        let key = child.attr("value").map(str::to_string).unwrap_or_else(|| child.name.clone());
        // OptionField: an empty label shows the key itself
        let text = child.text().trim().to_string();
        let label = if text.is_empty() { key.clone() } else { text };
        out.push(Opt { key, label, group: group.map(str::to_string) });
    }
}

fn field_meta(element: &Element) -> FieldMeta {
    let mut meta = FieldMeta {
        type_name: element.attr("type").unwrap_or("").to_string(),
        required: is_yes(child_text(element, "Required")),
        multiple: is_yes(child_text(element, "Multiple")),
        blank_desc: child_text(element, "BlankDesc"),
        populate_act: child_text(element, "ConfigdPopulateAct").unwrap_or_default(),
        allow_dynamic: child_text(element, "AllowDynamic").unwrap_or_default(),
        sorted: is_yes(child_text(element, "Sorted")),
        as_list: is_yes(child_text(element, "AsList")),
        ..FieldMeta::default()
    };
    for child in element.element_children() {
        match child.name.as_str() {
            "OptionValues" | "AddOptions" => option_values(child, None, &mut meta.options),
            "Filters" => {
                for filter in child.element_children() {
                    meta.filters.push((filter.name.clone(), filter.text().trim().to_string()));
                }
            }
            "Model" => {
                for source in child.element_children() {
                    let filters = source
                        .element_children()
                        .find(|node| node.name == "filters")
                        .map(|node| node.element_children().map(|f| (f.name.clone(), f.text().trim().to_string())).collect())
                        .unwrap_or_default();
                    meta.relations.push((
                        child_text(source, "source").unwrap_or_default(),
                        child_text(source, "items").unwrap_or_default(),
                        child_text(source, "display").unwrap_or_default(),
                        filters,
                    ));
                }
            }
            _ => {}
        }
    }
    meta
}

/// Field metadata for the item template at `path` (e.g. `rules.rule`) in a model file.
pub fn item_meta(dir: &Path, relative: &str, path: &str) -> Vec<(String, FieldMeta)> {
    let Ok(document) = Document::load_file(dir.join(relative)) else {
        return Vec::new();
    };
    let Some(mut element) = document.root.element_children().find(|node| node.name == "items") else {
        return Vec::new();
    };
    for step in path.split('.').filter(|step| !step.is_empty()) {
        match element.element_children().find(|node| node.name == step) {
            Some(next) => element = next,
            None => return Vec::new(),
        }
    }
    element.element_children().map(|child| (child.name.clone(), field_meta(child))).collect()
}

/// Matches the handful of PHP filter regexes used by firewall and shaper models.
pub fn php_filter_matches(pattern: &str, value: &str) -> bool {
    let body = pattern.trim().trim_start_matches('/');
    let body = body.rsplit_once('/').map(|(inner, _)| inner).unwrap_or(body);
    if body == "(.){1,255}" {
        return !value.is_empty() && value.chars().count() <= 255;
    }
    if let Some(rest) = body.strip_prefix("^(?!") {
        if let Some((negated, _)) = rest.split_once(").*") {
            let negated = negated.trim_start_matches('(').trim_end_matches(')');
            return match negated.strip_suffix('$') {
                Some(exact) => value != exact,
                None => !value.starts_with(negated),
            };
        }
    }
    true
}

// ---------------------------------------------------------------------------
// Dynamic option sources

pub struct Env<'a> {
    pub dir: PathBuf,
    pub doc: &'a Document,
    /// configd populate actions, prefetched (action -> parsed json).
    pub configd: BTreeMap<String, Value>,
}

impl<'a> Env<'a> {
    pub fn new(dir: PathBuf, doc: &'a Document) -> Self {
        Self { dir, doc, configd: BTreeMap::new() }
    }

    /// Run the `ConfigdPopulateAct` calls a model item needs, once.
    pub async fn prefetch(&mut self, app: &App, metas: &[(String, FieldMeta)]) {
        for (_, meta) in metas {
            if !meta.populate_act.is_empty() && !self.configd.contains_key(&meta.populate_act) {
                let value = configd_json(app, &meta.populate_act).await.unwrap_or_else(|| json!({}));
                self.configd.insert(meta.populate_act.clone(), value);
            }
        }
    }
}

/// `(key, descr)` for every `<interfaces>` child, in config order.
pub fn interfaces(doc: &Document) -> Vec<(String, Element)> {
    doc.root
        .child("interfaces")
        .map(|node| node.element_children().map(|child| (child.name.clone(), child.clone())).collect())
        .unwrap_or_default()
}

pub fn if_descr(key: &str, node: &Element) -> String {
    let descr = node.child("descr").map(|d| d.text()).unwrap_or_default();
    if descr.trim().is_empty() {
        key.to_uppercase()
    } else {
        descr
    }
}

fn natcase_key(text: &str) -> Vec<(u8, u128, String)> {
    // natural, case-insensitive ordering key (digits compare numerically)
    let mut out = Vec::new();
    let mut digits = String::new();
    let mut letters = String::new();
    for ch in text.chars() {
        if ch.is_ascii_digit() {
            if !letters.is_empty() {
                out.push((1, 0, std::mem::take(&mut letters).to_uppercase()));
            }
            digits.push(ch);
        } else {
            if !digits.is_empty() {
                out.push((0, digits.parse().unwrap_or(u128::MAX), String::new()));
                digits.clear();
            }
            letters.push(ch);
        }
    }
    if !digits.is_empty() {
        out.push((0, digits.parse().unwrap_or(u128::MAX), String::new()));
    }
    if !letters.is_empty() {
        out.push((1, 0, letters.to_uppercase()));
    }
    out
}

pub fn natcmp(left: &str, right: &str) -> std::cmp::Ordering {
    natcase_key(left).cmp(&natcase_key(right))
}

pub fn natcasesort(options: &mut [Opt]) {
    options.sort_by(|a, b| natcmp(&a.label, &b.label));
}

/// Items of another model's array, as `(uuid, leaf map)`.
pub fn model_rows(dir: &Path, doc: &Document, relative: &str, items: &str) -> Vec<(String, BTreeMap<String, String>)> {
    let Ok(model) = load_model(dir, relative) else {
        return Vec::new();
    };
    let bound = model.bind(doc);
    let Ok(rows) = model.array(&bound, items) else {
        return Vec::new();
    };
    rows.iter().map(|item| (item.uuid.clone(), leaves(&item.children, "").into_iter().collect())).collect()
}

/// The leaf values in model order (PHP iterates nodes in the order they are defined).
pub fn leaves(nodes: &[(String, NodeValue)], prefix: &str) -> indexmap::IndexMap<String, String> {
    let mut out = indexmap::IndexMap::new();
    for (name, value) in nodes {
        let key = if prefix.is_empty() { name.clone() } else { format!("{prefix}.{name}") };
        match value {
            NodeValue::Leaf(text) => {
                out.insert(key, text.clone());
            }
            NodeValue::Container(children) => out.extend(leaves(children, &key)),
            NodeValue::Array(_) => {}
        }
    }
    out
}

/// Every alias PHP knows: dynamic (captive portal, interface nets), static
/// (`static_aliases/*.json`), then the configured ones. Keyed by uuid, which
/// is the name for the generated ones.
pub fn all_aliases(dir: &Path, doc: &Document) -> Vec<(String, BTreeMap<String, String>)> {
    let mut out: Vec<(String, BTreeMap<String, String>)> = Vec::new();
    let mut push = |name: String, fields: BTreeMap<String, String>| {
        if let Some(slot) = out.iter_mut().find(|(key, _)| *key == name) {
            slot.1 = fields;
        } else {
            out.push((name, fields));
        }
    };
    for (key, node) in interfaces(doc) {
        let descr = node.child("descr").map(|d| d.text()).filter(|d| !d.trim().is_empty()).unwrap_or_else(|| key.clone());
        let name = format!("__{key}_network");
        let fields: BTreeMap<String, String> = [
            ("enabled", "1".to_string()),
            ("name", name.clone()),
            ("type", "internal".to_string()),
            ("description", format!("{descr} net")),
            ("content", String::new()),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();
        push(name, fields);
    }
    let static_dir = dir.join("OPNsense/Firewall/static_aliases");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&static_dir)
        .map(|entries| entries.filter_map(|entry| entry.ok().map(|e| e.path())).collect())
        .unwrap_or_default();
    files.sort();
    for file in files.iter().filter(|path| path.extension().and_then(|e| e.to_str()) == Some("json")) {
        let Ok(text) = std::fs::read_to_string(file) else { continue };
        let Ok(Value::Object(map)) = serde_json::from_str::<Value>(&text) else { continue };
        for (name, content) in map {
            let fields = content
                .as_object()
                .map(|obj| obj.iter().map(|(k, v)| (k.clone(), v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string()))).collect())
                .unwrap_or_default();
            push(name, fields);
        }
    }
    let mut generated = out;
    for row in model_rows(dir, doc, "OPNsense/Firewall/Alias.xml", "aliases.alias") {
        generated.push(row);
    }
    generated
}

fn relation_options(env: &Env, meta: &FieldMeta) -> Vec<Opt> {
    let mut options = Vec::new();
    for (source, items, display, filters) in &meta.relations {
        let relative = format!("{}.xml", source.replace('.', "/"));
        let rows = if source == "OPNsense.Firewall.Alias" && items == "aliases.alias" {
            all_aliases(&env.dir, env.doc)
        } else {
            model_rows(&env.dir, env.doc, &relative, items)
        };
        for (uuid, fields) in rows {
            let matched = filters.iter().all(|(field, pattern)| {
                php_filter_matches(pattern, fields.get(field).map(String::as_str).unwrap_or(""))
            });
            if matched {
                let label = display
                    .split(',')
                    .map(|part| fields.get(part.trim()).cloned().unwrap_or_default())
                    .collect::<Vec<_>>()
                    .join(" - ");
                options.push(Opt { key: uuid, label, group: None });
            }
        }
    }
    if !meta.sorted {
        natcasesort(&mut options);
    }
    options
}

fn interface_options(env: &Env, meta: &FieldMeta, firewall_variant: bool) -> Vec<Opt> {
    let mut options = Vec::new();
    for (key, node) in interfaces(env.doc) {
        if firewall_variant {
            if node.child("type").map(|t| t.text()) == Some("group".into()) {
                continue;
            }
        } else {
            let dynamic = node.child("internal_dynamic").is_some_and(|d| !d.text().trim().is_empty());
            let allow = meta.allow_dynamic.trim().to_uppercase();
            if dynamic && allow != "Y" && allow != "1" && allow != "2" {
                continue;
            }
            let matched = meta.filters.iter().all(|(field, pattern)| {
                let value = if field == "if" && node.child("if").is_none() {
                    "0".to_string()
                } else {
                    node.child(field).map(|v| v.text()).unwrap_or_else(|| "0".to_string())
                };
                php_filter_matches(pattern, &value)
            });
            if !matched {
                continue;
            }
        }
        options.push(Opt { key: key.clone(), label: if_descr(&key, &node), group: None });
    }
    natcasesort(&mut options);
    options
}

fn tos_options() -> Vec<Opt> {
    let mut out: Vec<(String, String)> = vec![
        ("".into(), "Any".into()),
        ("lowdelay".into(), "lowdelay".into()),
        ("critical".into(), "critical".into()),
        ("inetcontrol".into(), "inetcontrol".into()),
        ("netcontrol".into(), "netcontrol".into()),
        ("throughput".into(), "throughput".into()),
        ("reliability".into(), "reliability".into()),
        ("ef".into(), "EF".into()),
    ];
    for val in [11, 12, 13, 21, 22, 23, 31, 32, 33, 41, 42, 43] {
        out.push((format!("af{val}"), format!("AF{val}")));
    }
    for val in 0..8 {
        out.push((format!("cs{val}"), format!("CS{val}")));
    }
    for val in 0..256 {
        out.push((format!("0x{val:x}"), format!("0x{val:02X}")));
    }
    out.into_iter().map(|(key, label)| Opt { key, label, group: None }).collect()
}

fn schedule_options(doc: &Document) -> Vec<Opt> {
    doc.root
        .child("schedules")
        .map(|node| {
            node.children_named("schedule")
                .filter_map(|schedule| schedule.child("name").map(|n| n.text()))
                .filter(|name| !name.is_empty())
                .map(|name| Opt { key: name.clone(), label: name, group: None })
                .collect()
        })
        .unwrap_or_default()
}

/// The option list PHP builds for a list field, or `None` for a plain field.
pub fn options_for(env: &Env, meta: &FieldMeta, spec_options: &[(String, String)]) -> Option<Vec<Opt>> {
    let options = match meta.type_name.as_str() {
        "OptionField" => meta.options.clone(),
        "ProtocolField" if etc_protocols().is_some() => protocol_list(&etc_protocols().unwrap_or_default(), &meta.options),
        "ProtocolField" => {
            let mut options: Vec<Opt> = spec_options.iter().map(|(k, v)| Opt { key: k.clone(), label: v.clone(), group: None }).collect();
            for extra in &meta.options {
                if !options.iter().any(|opt| opt.key == extra.key) {
                    options.push(extra.clone());
                }
            }
            options
        }
        "InterfaceField" => interface_options(env, meta, false),
        ".\\InterfaceField" => interface_options(env, meta, true),
        "ModelRelationField" => relation_options(env, meta),
        "JsonKeyValueStoreField" => {
            let data = env.configd.get(&meta.populate_act).cloned().unwrap_or_else(|| json!({}));
            let mut options: Vec<Opt> = data
                .as_object()
                .map(|map| map.iter().map(|(k, v)| Opt { key: k.clone(), label: v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string()), group: None }).collect())
                .unwrap_or_default();
            if !meta.sorted {
                natcasesort(&mut options);
            }
            options
        }
        ".\\TosField" => tos_options(),
        ".\\ScheduleField" => schedule_options(env.doc),
        "CountryField" | "AuthGroupField" | "CertificateField" | "ConfigdActionsField" | "VirtualIPField" => {
            spec_options.iter().map(|(k, v)| Opt { key: k.clone(), label: v.clone(), group: None }).collect()
        }
        _ => return None,
    };
    Some(options)
}

/// The firewall's `/etc/protocols` (unit tests use the engine's built-in list instead).
fn etc_protocols() -> Option<String> {
    if cfg!(test) {
        return None;
    }
    std::fs::read_to_string("/etc/protocols").ok()
}

/// `ProtocolField` options from `/etc/protocols`, as PHP builds them: `any`, then the
/// common protocols in a fixed order, then the rest in natural order (IPv6 extension
/// headers left out), plus the model's `AddOptions`.
pub fn protocol_list(etc_protocols: &str, extra: &[Opt]) -> Vec<Opt> {
    let ipv6_ext = ["IPV6-ROUTE", "IPV6-FRAG", "IPV6-OPTS", "IPV6-NONXT", "MOBILITY-HEADER"];
    let prio_set = ["TCP", "UDP", "TCP/UDP", "ICMP", "ESP", "AH", "GRE", "IGMP", "PIM", "OSPF"];
    let mut list: Vec<Opt> = Vec::new();
    for line in etc_protocols.lines().filter(|line| !line.starts_with('#')) {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() >= 4 && parts[1].parse::<i64>().unwrap_or(0) > 0 {
            let protocol = parts[0].to_uppercase();
            if !ipv6_ext.contains(&protocol.as_str()) && !list.iter().any(|opt| opt.key == protocol) {
                list.push(Opt { key: protocol.clone(), label: protocol, group: None });
            }
        }
    }
    for opt in extra {
        if !list.iter().any(|item| item.key == opt.key) {
            list.push(opt.clone());
        }
    }
    natcasesort(&mut list);
    let mut ordered = vec![Opt { key: "any".into(), label: "any".into(), group: None }];
    for prio in prio_set {
        if let Some(index) = list.iter().position(|opt| opt.key == prio) {
            ordered.push(list.remove(index));
        }
    }
    ordered.extend(list.into_iter().filter(|opt| opt.key != "any"));
    ordered
}

/// `NetworkAliasField` keeps a string value but describes it (`LAN net`).
pub fn network_alias_descr(env: &Env, value: &str) -> String {
    let mut map: Vec<(String, String)> = vec![("any".into(), "any".into()), ("(self)".into(), "This Firewall".into())];
    for (key, node) in interfaces(env.doc) {
        let descr = if_descr(&key, &node);
        map.push((key.clone(), format!("{descr} net")));
        if node.child("virtual").is_none() {
            map.push((format!("{key}ip"), format!("{descr} address")));
        }
    }
    value
        .split(',')
        .map(|item| map.iter().find(|(k, _)| k == item).map(|(_, v)| v.clone()).unwrap_or_else(|| item.to_string()))
        .collect::<Vec<_>>()
        .join(", ")
}

fn spec_options_of(schema: &[NodeSchema], name: &str) -> Vec<(String, String)> {
    schema
        .iter()
        .find(|node| node.name == name)
        .and_then(|node| match &node.kind {
            NodeKind::Leaf(spec) => Some(spec.options.clone()),
            _ => None,
        })
        .unwrap_or_default()
}

/// `BaseListField::getNodeOptions()`.
pub fn option_dict(meta: &FieldMeta, options: &[Opt], value: &str) -> ONode {
    if options.is_empty() && (meta.required || meta.multiple) {
        // an empty PHP array serialises as []
        return ONode::V(json!([]));
    }
    let selected: Vec<&str> = value.split(',').collect();
    let mut pairs = Vec::new();
    if !meta.required && !meta.multiple {
        let blank = meta.blank_desc.clone().unwrap_or_else(|| "None".into());
        pairs.push((String::new(), ONode::M(vec![("value".into(), ONode::s(blank)), ("selected".into(), ONode::V(json!(i32::from(value.is_empty()))))])));
    }
    for opt in options {
        let mut entry = vec![("value".to_string(), ONode::s(opt.label.clone()))];
        if let Some(group) = &opt.group {
            entry.push(("optgroup".into(), ONode::s(group.clone())));
        }
        entry.push(("selected".into(), ONode::V(json!(i32::from(selected.contains(&opt.key.as_str()))))));
        if let Some(slot) = pairs.iter_mut().find(|(key, _)| *key == opt.key) {
            slot.1 = ONode::M(entry);
        } else {
            pairs.push((opt.key.clone(), ONode::M(entry)));
        }
    }
    ONode::M(pairs)
}

/// `BaseListField::getDescription()`.
pub fn option_descr(options: &[Opt], value: &str) -> String {
    if value.is_empty() {
        return String::new();
    }
    value
        .split(',')
        .map(|item| options.iter().find(|opt| opt.key == item).map(|opt| opt.label.clone()).unwrap_or_else(|| item.to_string()))
        .collect::<Vec<_>>()
        .join(", ")
}

/// A resolved view of one model item template: schema, PHP metadata and options.
pub struct ItemView {
    pub metas: Vec<(String, FieldMeta)>,
    pub options: BTreeMap<String, Vec<Opt>>,
}

impl ItemView {
    pub fn new(env: &Env, model: &Model, relative: &str, path: &str) -> Self {
        let schema = model.item_schema(path).map(<[NodeSchema]>::to_vec).unwrap_or_default();
        let metas = item_meta(&env.dir, relative, path);
        let mut options = BTreeMap::new();
        for (name, meta) in &metas {
            if let Some(list) = options_for(env, meta, &spec_options_of(&schema, name)) {
                options.insert(name.clone(), list);
            }
        }
        Self { metas, options }
    }

    pub fn meta(&self, name: &str) -> Option<&FieldMeta> {
        self.metas.iter().find(|(key, _)| key == name).map(|(_, meta)| meta)
    }

    /// `getNodes()` for one item.
    pub fn nodes(&self, env: &Env, children: &[(String, NodeValue)]) -> ONode {
        let mut pairs = Vec::new();
        for (name, value) in children {
            let NodeValue::Leaf(text) = value else {
                if let NodeValue::Container(inner) = value {
                    pairs.push((name.clone(), ONode::V(Value::Object(leaves(inner, "").into_iter().map(|(k, v)| (k, Value::String(v))).collect()))));
                }
                continue;
            };
            let meta = self.meta(name).cloned().unwrap_or_default();
            if meta.type_name == "UpdateOnlyTextField" {
                pairs.push((name.clone(), ONode::s("")));
                continue;
            }
            if let Some(options) = self.options.get(name) {
                pairs.push((name.clone(), option_dict(&meta, options, text)));
                continue;
            }
            if meta.as_list {
                // BaseSetField::getNodeData() as list (explode keeps an empty entry)
                let entries = text.split(',').map(|item| (item.to_string(), ONode::M(vec![("value".into(), ONode::s(item)), ("selected".into(), ONode::V(json!(1)))]))).collect();
                pairs.push((name.clone(), ONode::M(entries)));
                continue;
            }
            pairs.push((name.clone(), ONode::s(text.clone())));
            if meta.type_name == "NetworkAliasField" {
                let descr = network_alias_descr(env, text);
                if &descr != text {
                    pairs.push((format!("%{name}"), ONode::s(descr)));
                }
            }
        }
        ONode::M(pairs)
    }

    /// One `UIModelGrid::fetch` row (values plus `%field` descriptions).
    pub fn row(&self, env: &Env, uuid: &str, children: &[(String, NodeValue)]) -> Map<String, Value> {
        let mut row = Map::new();
        row.insert("uuid".into(), Value::String(uuid.to_string()));
        for (name, text) in leaves(children, "") {
            let meta = self.meta(&name).cloned().unwrap_or_default();
            let shown = if meta.type_name == "UpdateOnlyTextField" { String::new() } else { text.clone() };
            row.insert(name.clone(), Value::String(shown.clone()));
            let descr = if let Some(options) = self.options.get(&name) {
                option_descr(options, &text)
            } else if meta.type_name == "NetworkAliasField" {
                network_alias_descr(env, &text)
            } else {
                shown.clone()
            };
            if descr != shown {
                row.insert(format!("%{name}"), Value::String(descr));
            }
        }
        row
    }
}

// ---------------------------------------------------------------------------
// Search

fn request_int(request: &Value, key: &str, default: i64) -> i64 {
    match request.get(key) {
        Some(Value::Number(number)) => number.as_i64().unwrap_or(default),
        Some(Value::String(text)) => text.trim().parse().unwrap_or(default),
        _ => default,
    }
}

pub fn request_str(request: &Value, key: &str) -> String {
    match request.get(key) {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::Array(items)) => items.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(","),
        _ => String::new(),
    }
}

/// The sort the bootgrid sent (`sort: {field: "asc"}`), if any.
pub fn request_sort(request: &Value) -> Option<(String, bool)> {
    let sort = request.get("sort")?.as_object()?;
    let (key, dir) = sort.iter().next()?;
    Some((key.clone(), dir.as_str() == Some("desc")))
}

fn cell_text(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

/// `UIModelGrid::fetch`: rows already built (`ItemView::row`), searched on
/// `fields` (descriptions preferred), sorted and paged.
pub fn grid_fetch(
    mut rows: Vec<Map<String, Value>>,
    request: &Value,
    fields: &[String],
    default_sort: &[&str],
    filter: &(dyn Fn(&Map<String, Value>) -> bool + Sync),
) -> Value {
    let per_page = request_int(request, "rowCount", -1);
    let current = request_int(request, "current", 1).max(1);
    let (sort_keys, descending): (Vec<String>, bool) = match request_sort(request) {
        Some((key, desc)) => (vec![key], desc),
        None => (default_sort.iter().map(|k| k.to_string()).collect(), false),
    };
    if !sort_keys.is_empty() {
        rows.sort_by(|a, b| {
            for key in &sort_keys {
                let ordering = natcmp(&cell_text(a.get(key)), &cell_text(b.get(key)));
                if ordering != std::cmp::Ordering::Equal {
                    return ordering;
                }
            }
            std::cmp::Ordering::Equal
        });
        if descending {
            rows.reverse();
        }
    }
    let tokens: Vec<String> = request_str(request, "searchPhrase").split(' ').filter(|t| !t.is_empty()).map(str::to_lowercase).collect();
    let mut fields: Vec<String> = fields.to_vec();
    if tokens.iter().any(|token| looks_like_uuid(token)) && !fields.iter().any(|f| f == "uuid") {
        fields.push("uuid".into());
    }
    let mut out = Vec::new();
    let mut index: i64 = 0;
    for row in rows {
        if !filter(&row) {
            continue;
        }
        let found = tokens.iter().all(|token| {
            fields.iter().any(|field| {
                let item = row.get(&format!("%{field}")).or_else(|| row.get(field));
                let text = cell_text(item).to_lowercase();
                !text.is_empty() && text.contains(token.as_str())
            })
        });
        if !found {
            continue;
        }
        if per_page == -1 || ((out.len() as i64) < per_page && index >= per_page * (current - 1)) {
            out.push(Value::Object(row));
        }
        index += 1;
    }
    let count = out.len();
    json!({"rows": out, "rowCount": count, "total": index, "current": current})
}

pub fn looks_like_uuid(value: &str) -> bool {
    let parts: Vec<&str> = value.split('-').collect();
    parts.len() == 5
        && [8, 4, 4, 4, 12].iter().zip(&parts).all(|(len, part)| part.len() == *len)
        && value.chars().all(|ch| ch == '-' || ch.is_ascii_hexdigit())
}

/// `ApiControllerBase::searchRecordsetBase`. Each clause is a list of
/// alternatives (OR); clauses AND together. Arrays are flattened for matching.
pub fn recordset_search(
    mut records: Vec<Map<String, Value>>,
    request: &Value,
    default_sort: Option<&str>,
    filter: &mut dyn FnMut(&mut Map<String, Value>) -> bool,
    clauses: Option<Vec<Vec<String>>>,
) -> Value {
    let total_records = records.len() as i64;
    let mut per_page = request_int(request, "rowCount", 9999);
    if per_page == -1 {
        per_page = total_records;
    }
    let current = request_int(request, "current", 1);
    let offset = ((current - 1) * per_page).max(0) as usize;
    let clauses = clauses.unwrap_or_else(|| {
        request_str(request, "searchPhrase").split_whitespace().map(|t| vec![t.to_string()]).collect()
    });
    let clauses: Vec<Vec<String>> = clauses.into_iter().filter(|c| c.iter().any(|t| !t.is_empty())).collect();
    let (sort_key, descending) = match request_sort(request) {
        Some((key, desc)) => (Some(key), desc),
        None => (default_sort.map(str::to_string), false),
    };
    if let Some(key) = sort_key {
        records.sort_by(|a, b| natcmp(&cell_text(a.get(&key)), &cell_text(b.get(&key))));
        if descending {
            records.reverse();
        }
    }
    let mut kept = Vec::new();
    for mut record in records {
        if !filter(&mut record) {
            continue;
        }
        let matches = clauses.iter().all(|alternatives| {
            record.values().any(|value| {
                let text = flat_text(value).to_lowercase();
                alternatives.iter().any(|alt| text.contains(&alt.to_lowercase()))
            })
        });
        if matches {
            kept.push(Value::Object(record));
        }
    }
    let total = kept.len();
    let page: Vec<Value> = kept.into_iter().skip(offset).take(per_page.max(0) as usize).collect();
    json!({"total": total, "rowCount": page.len(), "current": current, "rows": page})
}

fn flat_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Array(items) => items.iter().map(flat_text).collect::<Vec<_>>().join(" "),
        Value::Object(map) => map.values().map(flat_text).collect::<Vec<_>>().join(" "),
        Value::Bool(true) => "1".into(),
        Value::Bool(false) | Value::Null => String::new(),
        Value::Number(number) => number.to_string(),
    }
}

// ---------------------------------------------------------------------------
// The mutable model controller

/// One firewall-area model controller: a model file and its item path.
#[derive(Clone, Copy)]
pub struct Ctl<'a> {
    pub model: &'a str,
    pub path: &'a str,
    pub key: &'a str,
}

pub struct Loaded {
    pub model: Model,
    pub doc: Document,
    pub dir: PathBuf,
}

impl<'a> Ctl<'a> {
    pub fn load(self, app: &App) -> Result<Loaded, String> {
        let dir = models_dir();
        Ok(Loaded { model: load_model(&dir, self.model)?, doc: load_doc(app)?, dir })
    }

    pub fn items(self, loaded: &Loaded) -> Vec<ArrayItem> {
        let bound = loaded.model.bind(&loaded.doc);
        loaded.model.array(&bound, self.path).cloned().unwrap_or_default()
    }

    /// `searchBase` over the model rows.
    pub async fn search(self, app: &App, request: &Value, default_sort: &[&str], filter: &(dyn Fn(&Map<String, Value>) -> bool + Sync)) -> Value {
        self.search_with(app, request, default_sort, filter, &[]).await
    }

    /// `searchBase` with an ArrayField's static children (`getStaticChildren()`), which come first.
    pub async fn search_with(
        self,
        app: &App,
        request: &Value,
        default_sort: &[&str],
        filter: &(dyn Fn(&Map<String, Value>) -> bool + Sync),
        statics: &[(String, Vec<(String, String)>)],
    ) -> Value {
        let loaded = match self.load(app) {
            Ok(loaded) => loaded,
            Err(message) => return json!({"rows": [], "rowCount": 0, "total": 0, "current": 1, "errorMessage": message}),
        };
        let mut env = Env::new(loaded.dir.clone(), &loaded.doc);
        let view = ItemView::new(&env, &loaded.model, self.model, self.path);
        env.prefetch(app, &view.metas).await;
        let view = ItemView::new(&env, &loaded.model, self.model, self.path);
        let mut rows: Vec<Map<String, Value>> = Vec::new();
        if !statics.is_empty() {
            if let Ok((_, template)) = loaded.model.new_item(self.path) {
                for (uuid, fields) in statics {
                    let children: Vec<(String, NodeValue)> = template
                        .iter()
                        .map(|(name, value)| {
                            let preset = fields.iter().find(|(key, _)| key == name).map(|(_, v)| v.clone());
                            match (preset, value) {
                                (Some(text), _) => (name.clone(), NodeValue::Leaf(text)),
                                (None, NodeValue::Leaf(_)) => (name.clone(), NodeValue::Leaf(String::new())),
                                (None, other) => (name.clone(), other.clone()),
                            }
                        })
                        .collect();
                    rows.push(view.row(&env, uuid, &children));
                }
            }
        }
        rows.extend(self.items(&loaded).iter().map(|item| view.row(&env, &item.uuid, &item.children)));
        let fields: Vec<String> = view.metas.iter().map(|(name, _)| name.clone()).collect();
        grid_fetch(rows, request, &fields, default_sort, filter)
    }

    /// `getBase`: an item's nodes, or a fresh item's defaults.
    pub async fn get(self, app: &App, uuid: Option<&str>) -> ONode {
        let loaded = match self.load(app) {
            Ok(loaded) => loaded,
            Err(_) => return ONode::M(Vec::new()),
        };
        let mut env = Env::new(loaded.dir.clone(), &loaded.doc);
        let metas = item_meta(&env.dir, self.model, self.path);
        env.prefetch(app, &metas).await;
        let view = ItemView::new(&env, &loaded.model, self.model, self.path);
        let children = match uuid.filter(|u| !u.is_empty()) {
            Some(uuid) => match self.items(&loaded).into_iter().find(|item| item.uuid == uuid) {
                Some(item) => item.children,
                None => return ONode::M(Vec::new()),
            },
            None => match loaded.model.new_item(self.path) {
                Ok((_, children)) => children,
                Err(_) => return ONode::M(Vec::new()),
            },
        };
        ONode::M(vec![(self.key.to_string(), view.nodes(&env, &children))])
    }

    fn write(self, app: &App, op: impl FnOnce(&Model, &mut Document) -> Value) -> Value {
        let _guard = app.inner.gate.lock().expect("lock");
        let dir = models_dir();
        let model = match load_model(&dir, self.model) {
            Ok(model) => model,
            Err(message) => return json!({"result": "failed", "errorMessage": message}),
        };
        let mut doc = match load_doc(app) {
            Ok(doc) => doc,
            Err(message) => return json!({"result": "failed", "errorMessage": message}),
        };
        let result = op(&model, &mut doc);
        let wrote = matches!(result.get("result").and_then(Value::as_str), Some("saved" | "deleted" | "Enabled" | "Disabled"))
            || result.get("changed") == Some(&Value::Bool(true));
        if wrote {
            if let Err(message) = store_doc(app, &doc) {
                return json!({"result": "failed", "errorMessage": message});
            }
        }
        result
    }

    fn api(self) -> crate::grid::ArrayApi<'a> {
        crate::grid::ArrayApi { items: self.path, key: self.key }
    }

    pub fn add(self, app: &App, body: Option<&Value>) -> Value {
        let body = body.cloned().unwrap_or_else(|| json!({}));
        if body.get(self.key).is_none() {
            return json!({"result": "failed"});
        }
        self.write(app, |model, doc| self.api().add(model, doc, &body))
    }

    pub fn set(self, app: &App, uuid: &str, body: Option<&Value>) -> Value {
        let body = body.cloned().unwrap_or_else(|| json!({}));
        if body.get(self.key).is_none() {
            return json!({"result": "failed"});
        }
        let exists = self.load(app).map(|loaded| self.items(&loaded).iter().any(|item| item.uuid == uuid)).unwrap_or(false);
        if !exists {
            return json!({"result": "failed"});
        }
        let mut result = self.write(app, |model, doc| self.api().set(model, doc, uuid, &body));
        if let Some(obj) = result.as_object_mut() {
            obj.shift_remove("uuid");
        }
        result
    }

    pub fn del(self, app: &App, uuids: &str) -> Value {
        let result = self.write(app, |model, doc| self.api().del(model, doc, uuids));
        if result.get("errorMessage").and_then(Value::as_str) == Some("not found") {
            return json!({"result": "not found"});
        }
        result
    }

    /// `toggleBase`, with PHP's `Enabled`/`Disabled` result and `changed` flag.
    pub fn toggle(self, app: &App, uuids: &str, enabled: Option<&str>) -> Value {
        let list: Vec<String> = uuids.split(',').filter(|id| !id.is_empty()).map(str::to_string).collect();
        if list.len() > 1 && enabled.is_none() {
            return json!({"errorMessage": "Toggle with a list of items in only supported for explicit actions [0,1]", "errorTitle": "Toggle"});
        }
        let field = self.toggle_field();
        self.write(app, |model, doc| {
            let mut bound = model.bind(doc);
            let Ok(mut items) = model.array(&bound, self.path).cloned() else {
                return json!({"result": "failed"});
            };
            let mut result = Map::new();
            result.insert("result".into(), json!("failed"));
            let mut changed = false;
            for uuid in &list {
                let Some(item) = items.iter_mut().find(|item| &item.uuid == uuid) else { continue };
                let Some(slot) = item.children.iter_mut().find(|(name, _)| name == field) else { continue };
                let NodeValue::Leaf(text) = &mut slot.1 else { continue };
                changed = true;
                match enabled {
                    Some(value @ ("0" | "1")) => {
                        result.insert("result".into(), json!(if value == "1" { "Enabled" } else { "Disabled" }));
                        changed = text != value;
                        *text = value.to_string();
                    }
                    Some(_) => {
                        changed = false;
                        break;
                    }
                    None => {
                        let next = if text == "1" { "0" } else { "1" };
                        result.insert("result".into(), json!(if next == "1" { "Enabled" } else { "Disabled" }));
                        *text = next.to_string();
                    }
                }
            }
            if !list.is_empty() && items.iter().any(|item| list.contains(&item.uuid)) {
                result.insert("changed".into(), Value::Bool(changed));
            }
            if changed {
                if model.replace_items(&mut bound, self.path, items).is_err() {
                    return json!({"result": "failed"});
                }
                model.write(doc, &bound);
            }
            Value::Object(result)
        })
    }

    fn toggle_field(self) -> &'static str {
        "enabled"
    }
}

/// `checkAndThrowValueInUse($token, contains=true, only_mvc=true)`: config items
/// (with a uuid, under a versioned model root) whose text mentions `token`.
pub fn value_in_use(doc: &Document, token: &str) -> Vec<String> {
    fn walk<'a>(element: &'a Element, chain: &mut Vec<&'a Element>, token: &str, out: &mut Vec<String>) {
        let own_text: String = if element.has_element_child() { String::new() } else { element.text() };
        if !own_text.is_empty() && own_text.contains(token) && chain.len() >= 2 {
            let referring = chain[chain.len() - 2];
            if let Some(uuid) = referring.attr("uuid") {
                let mut path = vec![referring.name.clone()];
                let mut root_found = false;
                for ancestor in chain[..chain.len() - 2].iter().rev() {
                    path.push(ancestor.name.clone());
                    if ancestor.attr("version").is_some() {
                        root_found = true;
                        break;
                    }
                }
                if root_found {
                    path.reverse();
                    let descr = ["description", "descr", "name"]
                        .iter()
                        .find_map(|key| referring.child(key).map(|n| n.text()).filter(|t| !t.is_empty()))
                        .unwrap_or_default();
                    out.push(format!("{} - {} {{{}.{}}}", path[0], descr, path.join("."), uuid));
                }
            }
        }
        for child in element.element_children() {
            chain.push(child);
            walk(child, chain, token, out);
            chain.pop();
        }
    }
    let mut out = Vec::new();
    let mut chain = vec![&doc.root];
    walk(&doc.root, &mut chain, token, &mut out);
    out
}

/// PHP `fputcsv($stream, $fields, ';', '"', '\\')` for one line.
fn csv_line(fields: &[String]) -> String {
    fields
        .iter()
        .map(|field| {
            if field.chars().any(|c| matches!(c, ';' | '"' | '\\' | '\n' | '\r' | '\t' | ' ')) {
                format!("\"{}\"", field.replace('"', "\"\""))
            } else {
                field.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(";")
        + "\n"
}

/// `exportCsv`: header from the first record, `;` separated, as text/csv.
pub fn export_csv(records: &[Vec<(String, String)>]) -> Response {
    let mut out = String::new();
    if let Some(first) = records.first() {
        out.push_str(&csv_line(&first.iter().map(|(k, _)| k.clone()).collect::<Vec<_>>()));
    }
    for record in records {
        out.push_str(&csv_line(&record.iter().map(|(_, v)| v.clone()).collect::<Vec<_>>()));
    }
    (
        [
            (axum::http::header::CONTENT_TYPE, "text/csv"),
            (axum::http::header::HeaderName::from_static("content-transfer-encoding"), "binary"),
            (axum::http::header::PRAGMA, "no-cache"),
            (axum::http::header::EXPIRES, "0"),
        ],
        out,
    )
        .into_response()
}

/// Parse CSV the way `importCsv` does: separator is whichever of `,`/`;` appears first.
pub fn parse_csv(payload: &str) -> (Vec<String>, Vec<Vec<(String, String)>>) {
    let comma = payload.find(',').unwrap_or(usize::MAX);
    let semi = payload.find(';').unwrap_or(usize::MAX);
    let sep = if comma < semi { ',' } else { ';' };
    let mut lines: Vec<Vec<String>> = Vec::new();
    let mut field = String::new();
    let mut row: Vec<String> = Vec::new();
    let mut quoted = false;
    let mut chars = payload.chars().peekable();
    while let Some(ch) = chars.next() {
        if quoted {
            match ch {
                '"' if chars.peek() == Some(&'"') => {
                    field.push('"');
                    chars.next();
                }
                '"' => quoted = false,
                _ => field.push(ch),
            }
        } else if ch == '"' {
            quoted = true;
        } else if ch == sep {
            row.push(std::mem::take(&mut field));
        } else if ch == '\n' || ch == '\r' {
            if ch == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            row.push(std::mem::take(&mut field));
            if !(row.len() == 1 && row[0].is_empty()) {
                lines.push(std::mem::take(&mut row));
            }
            row.clear();
        } else {
            field.push(ch);
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        lines.push(row);
    }
    let mut iter = lines.into_iter();
    let heading = iter.next().unwrap_or_default();
    let records = iter
        .map(|line| line.into_iter().enumerate().filter_map(|(i, v)| heading.get(i).map(|h| (h.clone(), v))).collect())
        .collect();
    (heading, records)
}

impl Ctl<'_> {
    /// `asRecordSet(false, $exclude)`: configured items only, leaf values as stored.
    pub fn record_set(self, app: &App, exclude: &[&str]) -> Vec<Vec<(String, String)>> {
        let Ok(loaded) = self.load(app) else { return Vec::new() };
        self.items(&loaded)
            .iter()
            .map(|item| {
                item.children
                    .iter()
                    .filter(|(name, _)| !exclude.contains(&name.as_str()))
                    .map(|(name, value)| (name.clone(), match value { NodeValue::Leaf(text) => text.clone(), _ => String::new() }))
                    .collect()
            })
            .collect()
    }

    /// `importCsv($path, $payload, $keyfields)`: update items matching the key fields,
    /// add the rest; invalid records are reported and skipped.
    pub fn import_csv(self, app: &App, payload: &str, keyfields: &[&str]) -> Value {
        let (heading, records) = parse_csv(payload);
        let mut validations = Vec::new();
        let mut inserted = 0;
        let mut updated = 0;
        let mut uuids = Map::new();
        for (index, record) in records.iter().enumerate() {
            let key: Vec<String> = keyfields.iter().map(|k| record.iter().find(|(h, _)| h == k).map(|(_, v)| v.clone()).unwrap_or_default()).collect();
            let existing = self.load(app).ok().and_then(|loaded| {
                let matches: Vec<String> = self
                    .items(&loaded)
                    .iter()
                    .filter(|item| {
                        let fields = leaves(&item.children, "");
                        !keyfields.is_empty() && keyfields.iter().zip(&key).all(|(k, v)| fields.get(*k) == Some(v))
                    })
                    .map(|item| item.uuid.clone())
                    .collect();
                if matches.len() > 1 { Some(String::new()) } else { matches.into_iter().next() }
            });
            if existing.as_deref() == Some("") {
                validations.push(json!({"sequence": index, "message": "Duplicate key entry found"}));
                continue;
            }
            let fields: Map<String, Value> = record.iter().filter(|(h, _)| !h.starts_with('@')).map(|(h, v)| (h.clone(), Value::String(v.clone()))).collect();
            let body = json!({ self.key: fields });
            let result = match &existing {
                Some(uuid) => self.set(app, uuid, Some(&body)),
                None => self.add(app, Some(&body)),
            };
            if result.get("result").and_then(Value::as_str) == Some("saved") {
                if existing.is_some() { updated += 1 } else { inserted += 1 }
                let uuid = existing.clone().or_else(|| result.get("uuid").and_then(Value::as_str).map(str::to_string)).unwrap_or_default();
                uuids.insert(uuid, json!(index));
            } else if let Some(map) = result.get("validations").and_then(Value::as_object) {
                for (field, message) in map {
                    let message = match message { Value::Array(list) => list.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" "), other => other.as_str().unwrap_or("").to_string() };
                    validations.push(json!({"sequence": index, "message": message, "field": field.rsplit('.').next().unwrap_or(field)}));
                }
            }
        }
        json!({"validations": validations, "inserted": inserted, "updated": updated, "uuids": uuids, "fieldnames": heading})
    }
}

/// The query string merged into a JSON object, as `$this->request->get()` sees GET params.
pub fn query_and_body(uri: &axum::http::Uri, body: Option<&Value>) -> Value {
    let mut map = body.and_then(Value::as_object).cloned().unwrap_or_default();
    if let Some(query) = uri.query() {
        for pair in query.split('&') {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            let key = percent_decode(key);
            let value = percent_decode(value);
            if let Some(inner) = key.strip_suffix("[]") {
                let entry = map.entry(inner.to_string()).or_insert_with(|| Value::Array(Vec::new()));
                if let Value::Array(items) = entry {
                    items.push(Value::String(value));
                }
            } else if !map.contains_key(&key) {
                map.insert(key, Value::String(value));
            }
        }
    }
    Value::Object(map)
}

pub fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => out.push(b' '),
            b'%' if index + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok());
                match hex {
                    Some(byte) => {
                        out.push(byte);
                        index += 2;
                    }
                    None => out.push(b'%'),
                }
            }
            other => out.push(other),
        }
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn php_filters_cover_the_firewall_models() {
        assert!(php_filter_matches("/^(?!lo0$).*/", "lan"));
        assert!(!php_filter_matches("/^(?!lo0$).*/", "lo0"));
        assert!(php_filter_matches("/^(?!0).*$/", "1"));
        assert!(!php_filter_matches("/^(?!0).*$/", "0"));
        assert!(!php_filter_matches("/^(?!(port)).*$/", "port"));
        assert!(php_filter_matches("/^(?!(port)).*$/", "host"));
        assert!(!php_filter_matches("/(.){1,255}/", ""));
    }

    #[test]
    fn natural_sort_is_case_insensitive_and_numeric() {
        let mut list = vec!["opt10", "LAN", "opt2", "lan2", "__lan_network", "bogons"];
        list.sort_by(|a, b| natcmp(a, b));
        assert_eq!(list, vec!["bogons", "LAN", "lan2", "opt2", "opt10", "__lan_network"]);
    }

    #[test]
    fn ordered_json_keeps_php_key_order() {
        let node = ONode::M(vec![("pass".into(), ONode::s("Pass")), ("block".into(), ONode::s("Block"))]);
        assert_eq!(serde_json::to_string(&node).unwrap(), r#"{"pass":"Pass","block":"Block"}"#);
    }

    #[test]
    fn query_params_merge_into_the_body() {
        let uri: axum::http::Uri = "/x?interface=lan&category%5B%5D=a&category%5B%5D=b&show_all=1".parse().unwrap();
        let merged = query_and_body(&uri, Some(&json!({"current": 1})));
        assert_eq!(merged["interface"], "lan");
        assert_eq!(merged["category"], json!(["a", "b"]));
        assert_eq!(merged["current"], 1);
    }

    pub(crate) fn test_app() -> (App, PathBuf) {
        use_test_models();
        let dir = std::env::temp_dir().join(format!("opn-fw-{}", crate::tests::uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.xml");
        std::fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/firewall/config.xml"), &config).unwrap();
        (crate::tests::app_on(&config), dir)
    }

    #[tokio::test]
    async fn get_nodes_renders_php_option_dicts() {
        let (app, dir) = test_app();
        let ctl = Ctl { model: "OPNsense/Firewall/Filter.xml", path: "rules.rule", key: "rule" };
        let got = ctl.get(&app, Some("1931f6bb-5120-4237-b5bf-6ca0611f558b")).await;
        let text = serde_json::to_string(&got).unwrap();
        assert!(text.contains(r#""action":{"pass":{"value":"Pass","selected":1},"block":{"value":"Block","selected":0},"reject":{"value":"Reject","selected":0}}"#), "{text}");
        assert!(text.contains(r#""interface":{"lan":{"value":"LAN","selected":1}"#), "{text}");
        assert!(text.contains(r#""source_net":"lan","%source_net":"LAN net""#), "{text}");
        assert!(text.contains(r#""state-policy":{"":{"value":"default","selected":1}"#), "{text}");
        assert!(text.contains(r#""icmptype":{"echoreq":{"value":"Echo Request","optgroup":"Common","selected":0}"#), "{text}");
        let rows = ctl.search(&app, &json!({"current": 1, "rowCount": 50}), &["sequence"], &|_| true).await;
        assert_eq!(rows["total"], 2, "{rows}");
        assert_eq!(rows["rows"][0]["%action"], "Pass");
        assert_eq!(rows["rows"][0]["%interface"], "LAN");
        assert_eq!(rows["rows"][0]["%statetype"], "keep state");
        let _ = std::fs::remove_dir_all(dir);
    }
}
