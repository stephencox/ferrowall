//! `ApiMutableModelControllerBase::setAction` for a whole model (26.7):
//!
//! ```php
//! $result = ['result' => 'failed'];
//! if ($this->request->isPost()) {
//!     Config::getInstance()->lock();
//!     $mdl = $this->getModel();
//!     $mdl->setNodes($this->request->getPost(static::$internalModelName));
//!     $result = $this->validate();
//!     if (empty($result['result'])) {
//!         $this->setActionHook();
//!         return $this->save(false, true);
//!     }
//! }
//! return $result;
//! ```
//!
//! `BaseField::setNodes` updates the posted keys (array items by uuid, new
//! keys become new items with defaults), ignores unknown and `null` keys and
//! throws on a container given a scalar or a leaf given a list (PHP's
//! "Unexpected error" 500). `validate()` checks the changed fields only:
//! `isFieldChanged()` is true for a leaf whose value differs from the loaded
//! one, for a leaf absent from config.xml (its initial value is `false`) and
//! for every leaf of a new item (`setChanged()`). `save()` serializes the
//! model (`version`, `persisted_at`, `description` on the root node) and
//! saves the config; a volatile (`:memory:`) model is not saved at all.

use std::collections::{HashMap, HashSet};

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use opn_model::{php_version, root_attributes, ArrayItem, Bound, Document, Element, Model, NodeKind, NodeSchema, NodeValue};
use serde_json::{json, Map, Value};

use crate::App;

/// A (field reference, message) pair, the reference relative to the model root.
pub type Issue = (String, String);

/// The model state a set works on, handed to the model's validators.
pub struct Ctx<'a> {
    pub model_rel: &'a str,
    pub model: &'a Model,
    pub document: &'a Document,
    /// The model after `setNodes`.
    pub after: &'a Bound,
    pub changed: &'a HashSet<String>,
}

impl Ctx<'_> {
    /// `isFieldChanged()` of a leaf (by reference) or of a container/item
    /// (any leaf below it changed).
    pub fn is_changed(&self, reference: &str) -> bool {
        let below = format!("{reference}.");
        self.changed.contains(reference) || self.changed.iter().any(|item| item.starts_with(&below))
    }

    /// The validation messages of `issues` for changed fields only, as
    /// `performValidation(false)` collects them.
    pub fn keep_changed(&self, issues: Vec<Issue>) -> Vec<Issue> {
        issues.into_iter().filter(|(reference, _)| self.changed.contains(reference)).collect()
    }
}

/// What a set returns before it is encoded.
pub enum Outcome {
    Reply(Value),
    /// A PHP exception escaping the controller: HTTP 500.
    Error,
}

impl Outcome {
    pub fn into_response(self) -> Response {
        match self {
            Outcome::Reply(value) => Json(value).into_response(),
            Outcome::Error => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"errorMessage": "Unexpected error, check log for details"}))).into_response(),
        }
    }
}

/// Array items the model offers that are not stored (`getStaticChildren()`):
/// their keys are no stored item, so posting one adds a new item.
pub type Statics = HashMap<String, Vec<String>>;

/// A model's own `serializeToConfig()` into the document; `false` skips the save.
pub type Serializer<'a> = &'a (dyn Fn(&Ctx<'_>, &mut Document) -> bool + Sync);
/// The in-memory model a constructor builds from config.xml.
pub type Preparer<'a> = &'a (dyn Fn(&Model, &Document) -> Bound + Sync);

/// One whole-model set. `validate` returns the field and model validation
/// messages (references relative to the model root) for the changed fields;
/// `serialize` replaces the default serialization for models that override
/// `serializeToConfig()` (return `false` to skip the save).
pub struct Set<'a> {
    pub model_rel: &'a str,
    pub name: &'a str,
    pub statics: Statics,
    pub validate: &'a (dyn Fn(&Ctx<'_>) -> Vec<Issue> + Sync),
    pub serialize: Option<Serializer<'a>>,
    /// The loaded model for in-memory models filled by their constructor;
    /// every leaf of such a model is changed (`add()` marks it so).
    pub prepare: Option<Preparer<'a>>,
}

impl<'a> Set<'a> {
    /// A stored model with the engine's field validation.
    pub fn plain(model_rel: &'a str, name: &'a str) -> Self {
        Set { model_rel, name, statics: Statics::new(), validate: &field_issues, serialize: None, prepare: None }
    }
}

/// The default field validation of a model: the engine's messages (with
/// relation catalogs loaded) for the changed fields.
pub fn field_issues(ctx: &Ctx<'_>) -> Vec<Issue> {
    let mut catalog = opn_model::Catalog::from_document(ctx.document);
    catalog.load_relations(&crate::models_root(), ctx.document);
    let issues = ctx.model.validate_with(ctx.after, &catalog).into_iter().map(|issue| (issue.reference, issue.message)).collect();
    php_field_order(ctx.model_rel, ctx.model, ctx.after, ctx.keep_changed(issues))
}

pub fn run(app: &App, is_get: bool, body: Option<&Value>, set: &Set<'_>) -> Outcome {
    if is_get {
        return Outcome::Reply(json!({"result": "failed"}));
    }
    let _guard = app.inner.gate.lock().expect("lock");
    let (model, mut document) = match (crate::load_feature(set.model_rel), crate::load_config(app)) {
        (Ok(model), Ok(document)) => (model, document),
        _ => return Outcome::Error,
    };
    let before = match set.prepare {
        Some(prepare) => prepare(&model, &document),
        None => model.bind(&document),
    };
    let mut after = before.clone();
    let posted = body.and_then(|body| body.get(set.name));
    if let Some(posted) = posted {
        if set_nodes(&model, &model.items, &mut after.nodes, posted, "", &set.statics).is_err() {
            return Outcome::Error;
        }
    }
    model.fill_auto_numbers(&mut after);
    let mounted = find_mount(&document.root, &model.mount);
    let changed = match set.prepare {
        Some(_) => changed_leaves(&model.items, None, &[], &after.nodes),
        None => changed_leaves(&model.items, mounted, &before.nodes, &after.nodes),
    };
    let ctx = Ctx { model_rel: set.model_rel, model: &model, document: &document, after: &after, changed: &changed };
    let issues = (set.validate)(&ctx);
    if !issues.is_empty() {
        return Outcome::Reply(json!({"result": "failed", "validations": group(set.name, issues)}));
    }
    let persist = match set.serialize {
        Some(serialize) => {
            let mut target = document.clone();
            let persist = serialize(&ctx, &mut target);
            document = target;
            persist
        }
        None if model.mount.trim() == ":memory:" => false,
        None => {
            serialize(&model, &mut document, &after);
            true
        }
    };
    if persist && crate::store_config(app, &document).is_err() {
        return Outcome::Error;
    }
    Outcome::Reply(json!({"result": "saved"}))
}

/// `BaseModel::serializeToConfig()` of a stored model into `document`.
pub fn serialize(model: &Model, document: &mut Document, bound: &Bound) {
    let version = php_version(find_mount(&document.root, &model.mount));
    model.write(document, bound);
    if let Some(root) = find_mount_mut(&mut document.root, &model.mount) {
        root_attributes(root, version.as_deref(), &model.description);
    }
}

/// `validate()`: messages grouped per `<name>.<reference>` in the order they
/// were raised. A second message for a field turns the entry into a list,
/// even when it repeats the first (`in_array` only stops the copy).
pub fn group(name: &str, issues: Vec<Issue>) -> Map<String, Value> {
    let mut grouped: indexmap::IndexMap<String, (Vec<String>, usize)> = indexmap::IndexMap::new();
    for (reference, message) in issues {
        let key = if reference.is_empty() { name.to_string() } else { format!("{name}.{reference}") };
        let (list, count) = grouped.entry(key).or_default();
        *count += 1;
        if !list.contains(&message) {
            list.push(message);
        }
    }
    grouped
        .into_iter()
        .map(|(key, (mut list, count))| {
            let value = if count == 1 { Value::String(list.remove(0)) } else { json!(list) };
            (key, value)
        })
        .collect()
}

/// The engine's field messages as PHP raises them:
/// - `Validation::add()` keys validators by field in the order a field first
///   gets one, and a `<reference>` constraint registers the referenced
///   sibling (with its constraint) before the field itself;
/// - `IntegerField` runs `MinMaxValidator` and `IntegerValidator` with the
///   same message, so a non-integer is reported twice;
/// - a referenced constraint runs twice on its own field;
/// - a single-select `BaseListField` reports `Option [] not in list.`.
pub fn php_field_order(model_rel: &str, model: &Model, bound: &Bound, issues: Vec<Issue>) -> Vec<Issue> {
    let raw = opn_model::Document::load_file(crate::models_root().join(model_rel)).ok();
    let mut ranks: HashMap<String, usize> = HashMap::new();
    let mut moved: Vec<(String, String, String)> = Vec::new();
    if let Some(items) = raw.as_ref().and_then(|raw| raw.root.child("items")) {
        register(items, "", &mut ranks, &mut moved);
    }
    let mut issues: Vec<Issue> = issues
        .into_iter()
        .map(|(reference, message)| {
            // a referenced constraint reports on the field that owns it
            let path = schema_path(&model.items, &reference);
            match moved.iter().find(|(from, _, text)| *from == path && *text == message) {
                Some((_, to, _)) => {
                    let sibling = to.rsplit('.').next().unwrap_or(to);
                    let head = reference.rsplit_once('.').map(|(head, _)| format!("{head}.")).unwrap_or_default();
                    (format!("{head}{sibling}"), message)
                }
                None => (reference, message),
            }
        })
        .map(|(reference, message)| {
            let single = leaf_spec(&model.items, &reference).is_some_and(|spec| !spec.multiple && is_list(spec));
            if single && message.starts_with("Option [") && message.ends_with("] not in list.") {
                (reference, "Option [] not in list.".to_string())
            } else {
                (reference, message)
            }
        })
        .collect();
    let mut extra = Vec::new();
    for (index, (reference, message)) in issues.iter().enumerate() {
        let count = issues.iter().filter(|(other, text)| other == reference && text == message).count();
        if count != 1 || issues[..index].iter().any(|(other, text)| other == reference && text == message) {
            continue;
        }
        let schema_path = schema_path(&model.items, reference);
        let integer = leaf_spec(&model.items, reference).is_some_and(|spec| matches!(spec.kind, opn_model::FieldKind::Integer | opn_model::FieldKind::AutoNumber))
            && leaf_value(&bound.nodes, reference).is_some_and(|text| !text.is_empty() && text.trim().parse::<i64>().is_err())
            && message != "A value is required.";
        let referenced = moved.iter().any(|(_, path, text)| *path == schema_path && text == message);
        if integer || referenced {
            extra.push((index, (reference.clone(), message.clone())));
        }
    }
    for (index, issue) in extra.into_iter().rev() {
        issues.insert(index + 1, issue);
    }
    // stable: items keep their flat-node order, fields their registration order
    let mut prefixes: Vec<String> = Vec::new();
    for (reference, _) in &issues {
        let prefix = reference.rsplit_once('.').map(|(head, _)| head.to_string()).unwrap_or_default();
        if !prefixes.contains(&prefix) {
            prefixes.push(prefix);
        }
    }
    issues.sort_by_key(|(reference, _)| {
        let prefix = reference.rsplit_once('.').map(|(head, _)| head.to_string()).unwrap_or_default();
        let rank = ranks.get(&schema_path(&model.items, reference)).copied().unwrap_or(usize::MAX);
        (prefixes.iter().position(|known| *known == prefix).unwrap_or(usize::MAX), rank)
    });
    issues
}

/// Rank the leaves of a model XML level in `Validation::add()` order and note
/// the (referencing field, owning field, message) of referenced constraints.
fn register(level: &Element, prefix: &str, ranks: &mut HashMap<String, usize>, moved: &mut Vec<(String, String, String)>) {
    let rank = |path: String, ranks: &mut HashMap<String, usize>| {
        let next = ranks.len();
        ranks.entry(path).or_insert(next);
    };
    for field in level.element_children() {
        let path = if prefix.is_empty() { field.name.clone() } else { format!("{prefix}.{}", field.name) };
        let kind = field.attr("type").unwrap_or("");
        if kind.is_empty() || kind.ends_with("ArrayField") || kind.ends_with("TunableField") || kind.ends_with("GroupField") {
            register(field, &path, ranks, moved);
            continue;
        }
        for constraint in field.child("Constraints").map(|list| list.element_children().collect::<Vec<_>>()).unwrap_or_default() {
            match constraint.child("reference").map(|node| node.text()) {
                Some(target) => {
                    let (sibling, check) = target.split_once('.').unwrap_or((target.as_str(), ""));
                    let sibling_path = if prefix.is_empty() { sibling.to_string() } else { format!("{prefix}.{sibling}") };
                    let message = level
                        .child(sibling)
                        .and_then(|node| node.child("Constraints"))
                        .and_then(|list| list.child(check))
                        .and_then(|node| node.child("ValidationMessage"))
                        .map(|node| node.text());
                    if let Some(message) = message {
                        moved.push((path.clone(), sibling_path.clone(), message));
                    }
                    rank(sibling_path, ranks);
                }
                None => rank(path.clone(), ranks),
            }
        }
        rank(path, ranks);
    }
}

/// The model path of a reference (array uuids dropped).
fn schema_path(schema: &[NodeSchema], reference: &str) -> String {
    let mut out = Vec::new();
    let mut level = schema;
    let mut parts = reference.split('.');
    while let Some(part) = parts.next() {
        let Some(node) = level.iter().find(|node| node.name == part) else { break };
        out.push(part);
        match &node.kind {
            NodeKind::Container { children } => level = children,
            NodeKind::Array { children, .. } => {
                parts.next();
                level = children;
            }
            NodeKind::Leaf(_) => break,
        }
    }
    out.join(".")
}

fn leaf_spec<'a>(schema: &'a [NodeSchema], reference: &str) -> Option<&'a opn_model::FieldSpec> {
    let mut level = schema;
    let mut parts = reference.split('.');
    while let Some(part) = parts.next() {
        let node = level.iter().find(|node| node.name == part)?;
        match &node.kind {
            NodeKind::Container { children } => level = children,
            NodeKind::Array { children, .. } => {
                parts.next();
                level = children;
            }
            NodeKind::Leaf(spec) => return parts.next().is_none().then_some(&**spec),
        }
    }
    None
}

fn leaf_value(nodes: &[(String, NodeValue)], reference: &str) -> Option<String> {
    let mut level = nodes;
    let mut parts = reference.split('.');
    while let Some(part) = parts.next() {
        let (_, value) = level.iter().find(|(name, _)| name == part)?;
        match value {
            NodeValue::Leaf(text) => return parts.next().is_none().then(|| text.clone()),
            NodeValue::Container(inner) => level = inner,
            NodeValue::Array(items) => {
                let uuid = parts.next()?;
                level = &items.iter().find(|item| item.uuid == uuid)?.children;
            }
        }
    }
    None
}

/// Fields built on `BaseListField` (option lists).
fn is_list(spec: &opn_model::FieldSpec) -> bool {
    use opn_model::FieldKind as K;
    matches!(spec.kind, K::Option | K::Interface | K::Certificate | K::AuthGroup | K::AuthenticationServer | K::ConfigdAction | K::Protocol | K::Country | K::JsonStore | K::ModelRelation | K::NetworkAlias | K::VirtualIp)
        || !spec.options.is_empty()
}

/// `(string)$value` of a posted scalar.
fn php_string(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Bool(true) => "1".into(),
        Value::Bool(false) | Value::Null => String::new(),
        Value::Number(number) => match number.as_f64() {
            Some(float) if !number.is_i64() && !number.is_u64() && float.fract() == 0.0 && float.abs() < 1e15 => format!("{}", float as i64),
            _ => number.to_string(),
        },
        other => other.to_string(),
    }
}

/// A PHP array's entries: a JSON object by key, a list by index.
fn php_entries(value: &Value) -> Option<Vec<(String, &Value)>> {
    match value {
        Value::Object(map) => Some(map.iter().map(|(key, value)| (key.clone(), value)).collect()),
        Value::Array(list) => Some(list.iter().enumerate().map(|(index, value)| (index.to_string(), value)).collect()),
        _ => None,
    }
}

/// `BaseField::setNodes($data)` on one level of the model. A level given a
/// scalar is left alone (`isset($data[$key])` on a string is false).
pub fn set_nodes(model: &Model, schema: &[NodeSchema], nodes: &mut [(String, NodeValue)], data: &Value, prefix: &str, statics: &Statics) -> Result<(), String> {
    let Some(entries) = php_entries(data) else { return Ok(()) };
    for node in schema {
        let Some((_, value)) = entries.iter().find(|(key, value)| key == &node.name && !value.is_null()) else { continue };
        let Some((_, slot)) = nodes.iter_mut().find(|(name, _)| name == &node.name) else { continue };
        let reference = if prefix.is_empty() { node.name.clone() } else { format!("{prefix}.{}", node.name) };
        match (&node.kind, slot) {
            (NodeKind::Leaf(_), slot) => {
                if php_entries(value).is_some() {
                    return Err(format!("Invalid input type for {}: expected a single value", node.name));
                }
                set_leaf(node, slot, &php_string(value))?;
            }
            (NodeKind::Container { children }, NodeValue::Container(inner)) => {
                if php_entries(value).is_none() {
                    return Err(format!("Invalid input type for {}: expected a list", node.name));
                }
                set_nodes(model, children, inner, value, &reference, statics)?;
            }
            (NodeKind::Array { children, .. }, NodeValue::Array(items)) => {
                let Some(posted) = php_entries(value) else {
                    return Err(format!("Invalid input type for {}: expected a list", node.name));
                };
                set_array(model, &reference, children, items, &posted, statics)?;
            }
            _ => {}
        }
    }
    Ok(())
}

/// `ArrayField` under `setNodes`: stored items by uuid, then a new item
/// (defaults + `setNodes`) for every other key, statics included.
fn set_array(model: &Model, path: &str, schema: &[NodeSchema], items: &mut Vec<ArrayItem>, posted: &[(String, &Value)], statics: &Statics) -> Result<(), String> {
    let static_keys = statics.get(path).map(Vec::as_slice).unwrap_or(&[]);
    for item in items.iter_mut() {
        if let Some((_, value)) = posted.iter().find(|(key, value)| *key == item.uuid && !value.is_null()) {
            if php_entries(value).is_none() {
                return Err(format!("Invalid input type for {}: expected a list", item.uuid));
            }
            set_nodes(model, schema, &mut item.children, value, "", statics)?;
        }
    }
    for (key, value) in posted {
        if items.iter().any(|item| &item.uuid == key) {
            continue;
        }
        if static_keys.contains(key) && php_entries(value).is_none() && !value.is_null() {
            // the static node itself is updated first (and throws on a scalar)
            return Err(format!("Invalid input type for {key}: expected a list"));
        }
        let (uuid, children) = model.new_item(path).map_err(|err| err.to_string())?;
        let mut item = ArrayItem { uuid, children };
        set_nodes(model, schema, &mut item.children, value, "", statics)?;
        items.push(item);
    }
    Ok(())
}

/// `setValue()` through the engine (change case and field normalisation).
fn set_leaf(node: &NodeSchema, slot: &mut NodeValue, text: &str) -> Result<(), String> {
    let mut posted = Map::new();
    posted.insert(node.name.clone(), Value::String(text.to_string()));
    let mut level = [(node.name.clone(), slot.clone())];
    Model::apply_map(std::slice::from_ref(node), &mut level, &posted)?;
    let [(_, value)] = level;
    *slot = value;
    Ok(())
}

/// References of the leaves `isFieldChanged()` reports after `setNodes`.
pub fn changed_leaves(schema: &[NodeSchema], mounted: Option<&Element>, before: &[(String, NodeValue)], after: &[(String, NodeValue)]) -> HashSet<String> {
    let mut out = HashSet::new();
    walk_changed(schema, mounted, Some(before), after, "", &mut out);
    out
}

fn walk_changed(schema: &[NodeSchema], element: Option<&Element>, before: Option<&[(String, NodeValue)]>, after: &[(String, NodeValue)], prefix: &str, out: &mut HashSet<String>) {
    for node in schema {
        let reference = if prefix.is_empty() { node.name.clone() } else { format!("{prefix}.{}", node.name) };
        let Some((_, now)) = after.iter().find(|(name, _)| name == &node.name) else { continue };
        let was = before.and_then(|nodes| nodes.iter().find(|(name, _)| name == &node.name)).map(|(_, value)| value);
        let child = element.and_then(|element| element.child(&node.name));
        match (&node.kind, now) {
            (NodeKind::Leaf(_), NodeValue::Leaf(text)) => {
                let initial = match (child, was) {
                    (Some(_), Some(NodeValue::Leaf(old))) => Some(old),
                    _ => None,
                };
                if initial != Some(text) {
                    out.insert(reference);
                }
            }
            (NodeKind::Container { children }, NodeValue::Container(inner)) => {
                let was = match was {
                    Some(NodeValue::Container(old)) => Some(old.as_slice()),
                    _ => None,
                };
                walk_changed(children, child, was, inner, &reference, out);
            }
            (NodeKind::Array { children, .. }, NodeValue::Array(items)) => {
                let stored: Vec<&Element> = element.map(|element| element.children_named(&node.name).filter(|item| item.has_element_child()).collect()).unwrap_or_default();
                let old_items: &[ArrayItem] = match was {
                    Some(NodeValue::Array(old)) => old,
                    _ => &[],
                };
                for item in items {
                    let item_ref = format!("{reference}.{}", item.uuid);
                    match old_items.iter().position(|old| old.uuid == item.uuid) {
                        Some(index) => {
                            let source = stored.iter().copied().find(|element| element.attr("uuid") == Some(item.uuid.as_str())).or_else(|| stored.get(index).copied());
                            walk_changed(children, source, Some(&old_items[index].children), &item.children, &item_ref, out);
                        }
                        // a new item: every leaf is changed
                        None => walk_changed(children, None, None, &item.children, &item_ref, out),
                    }
                }
            }
            _ => {}
        }
    }
}

/// The model root as `BaseModel` finds it: `//a/b` searches `a` anywhere,
/// then direct children; `/a/b` starts at the document root.
pub fn find_mount<'a>(root: &'a Element, mount: &str) -> Option<&'a Element> {
    let segments = segments(mount)?;
    let mut cursor = if mount.trim().starts_with("//") { find_deep(root, &segments[0])? } else { root.child(&segments[0])? };
    for segment in &segments[1..] {
        cursor = cursor.child(segment)?;
    }
    Some(cursor)
}

fn find_mount_mut<'a>(root: &'a mut Element, mount: &str) -> Option<&'a mut Element> {
    let segments = segments(mount)?;
    let mut names = if mount.trim().starts_with("//") { deep_names(root, &segments[0])? } else { vec![root.child(&segments[0])?.name.clone()] };
    names.extend(segments[1..].iter().cloned());
    let mut cursor = root;
    for name in &names {
        cursor.child(name)?;
        cursor = cursor.child_mut(name);
    }
    Some(cursor)
}

fn segments(mount: &str) -> Option<Vec<String>> {
    let trimmed = mount.trim().trim_end_matches('+');
    if trimmed == ":memory:" {
        return None;
    }
    let list: Vec<String> = trimmed.split('/').filter(|part| !part.is_empty()).map(str::to_string).collect();
    (!list.is_empty()).then_some(list)
}

fn find_deep<'a>(element: &'a Element, name: &str) -> Option<&'a Element> {
    if let Some(child) = element.child(name) {
        return Some(child);
    }
    element.element_children().find_map(|child| find_deep(child, name))
}

/// The element names from `element` down to the first `name`, searched the
/// way `find_deep` does (direct children first, then depth first).
fn deep_names(element: &Element, name: &str) -> Option<Vec<String>> {
    if element.child(name).is_some() {
        return Some(vec![name.to_string()]);
    }
    for child in element.element_children() {
        if let Some(mut rest) = deep_names(child, name) {
            rest.insert(0, child.name.clone());
            return Some(rest);
        }
    }
    None
}

/// The controllers whose `setAction` is the plain inherited one on a model
/// the system engine validates: `(module, controller, model, internalModelName)`.
/// DHCRelay and Radvd answer in `services` (their `performValidation`), the
/// interface device models and assignments in `interfaces`.
const PLAIN: &[(&str, &str, &str, &str)] = &[
    ("auth", "priv", "OPNsense/Auth/Priv.xml", "priv"),
    ("captiveportal", "settings", "OPNsense/CaptivePortal/CaptivePortal.xml", "zone"),
    ("captiveportal", "template", "OPNsense/CaptivePortal/CaptivePortal.xml", "template"),
    ("core", "tunables", "OPNsense/Core/Tunables.xml", "sysctl"),
    ("diagnostics", "lvtemplate", "OPNsense/Diagnostics/Lvtemplate.xml", "lvtemplate"),
    ("firewall", "category", "OPNsense/Firewall/Category.xml", "category"),
    ("firewall", "d_nat", "OPNsense/Firewall/DNat.xml", "DNat"),
    ("firewall", "filter", "OPNsense/Firewall/Filter.xml", "filter"),
    ("firewall", "npt", "OPNsense/Firewall/Filter.xml", "filter"),
    ("firewall", "one_to_one", "OPNsense/Firewall/Filter.xml", "filter"),
    ("firewall", "group", "OPNsense/Firewall/Group.xml", "group"),
    ("ipsec", "connections", "OPNsense/IPsec/Swanctl.xml", "swanctl"),
    ("ipsec", "key_pairs", "OPNsense/IPsec/IPsec.xml", "ipsec"),
    ("ipsec", "pre_shared_keys", "OPNsense/IPsec/IPsec.xml", "ipsec"),
    ("routes", "routes", "OPNsense/Routes/Route.xml", "route"),
    ("routing", "settings", "OPNsense/Routing/Gateways.xml", "gateways"),
    ("trafficshaper", "settings", "OPNsense/TrafficShaper/TrafficShaper.xml", "ts"),
    ("wireguard", "client", "OPNsense/Wireguard/Client.xml", "client"),
    ("wireguard", "server", "OPNsense/Wireguard/Server.xml", "server"),
];

/// `GroupField::getStaticChildren()`.
pub const STATIC_GROUPS: [&str; 3] = ["openvpn", "enc0", "wireguard"];

pub async fn answer(app: &App, request: &super::Request<'_>) -> Option<Response> {
    if request.action != "set" {
        return None;
    }
    let (_, _, model_rel, name) = PLAIN.iter().find(|(module, controller, _, _)| *module == request.module && *controller == request.controller)?;
    let mut set = Set::plain(model_rel, name);
    let group_checks = |ctx: &Ctx<'_>| group_issues(ctx);
    // Filter/DNat: field messages, then the model's performValidation() for changed rules.
    let firewall_checks = |ctx: &Ctx<'_>| {
        let mut issues = field_issues(ctx);
        issues.extend(super::firewall::model_issues(ctx.model_rel, ctx.model, ctx.document, ctx.after, &|reference| ctx.is_changed(reference)));
        issues
    };
    match request.controller {
        "group" => {
            set.statics.insert("ifgroupentry".into(), STATIC_GROUPS.iter().map(|key| key.to_string()).collect());
            set.validate = &group_checks;
        }
        "tunables" => {
            set.statics.insert("item".into(), super::system::tunable_static_keys(app).await);
        }
        "d_nat" | "filter" | "npt" | "one_to_one" if request.module == "firewall" => {
            set.validate = &firewall_checks;
        }
        _ => {}
    }
    Some(run(app, request.is_get, request.body, &set).into_response())
}

/// Firewall groups: the field messages, with `UniqueConstraint` on `ifname`
/// also counting the static groups (`iterateItems()` yields them).
fn group_issues(ctx: &Ctx<'_>) -> Vec<Issue> {
    let mut issues = field_issues(ctx);
    let Ok(items) = ctx.model.array(ctx.after, "ifgroupentry") else { return issues };
    // Group.xml: ifname check001 (UniqueConstraint)
    let message = "Group name already exists.".to_string();
    let mut extra = Vec::new();
    for item in items {
        let reference = format!("ifgroupentry.{}.ifname", item.uuid);
        let name = crate::leaf(&item.children, "ifname");
        if ctx.changed.contains(&reference) && STATIC_GROUPS.contains(&name) && !issues.iter().any(|(field, text)| field == &reference && text == &message) {
            extra.push((reference, message.clone()));
        }
    }
    // the constraint runs before the field's own validators
    for (reference, text) in extra.into_iter().rev() {
        let at = issues.iter().position(|(field, _)| field == &reference).unwrap_or_else(|| {
            let item = reference.rsplit_once('.').map(|(head, _)| format!("{head}.")).unwrap_or_default();
            issues.iter().position(|(field, _)| field.starts_with(&item)).unwrap_or(issues.len())
        });
        issues.insert(at, (reference, text));
    }
    issues
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{send, uuid_nonce};

    /// The guest's 26.7 config sections these tests touch.
    const CONFIG: &str = r#"<?xml version="1.0"?>
<opnsense>
  <system><hostname>fw</hostname><user><name>root</name><uid>0</uid></user><group><name>admins</name><gid>1999</gid></group></system>
  <interfaces><lan><enable>1</enable><if>vtnet0</if><ipaddr>10.0.2.15</ipaddr><subnet>24</subnet></lan><lo0><descr>Loopback</descr><if>lo0</if><virtual>1</virtual></lo0></interfaces>
  <OPNsense>
    <Firewall>
      <Category version="1.0.0" persisted_at="1794739771.33" description="Firewall categories">
        <categories/>
      </Category>
    </Firewall>
  </OPNsense>
  <ifgroups version="1.0.0" persisted_at="1794727854.96" description="Firewall interface groups"/>
  <revision><username>root@10.0.2.2</username><description>seed</description><time>1</time></revision>
</opnsense>
"#;

    fn app() -> (App, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("opn-whole-{}", uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.xml");
        std::fs::write(&path, CONFIG).unwrap();
        (crate::tests::app_on(&path), dir)
    }

    fn stored(dir: &std::path::Path) -> String {
        std::fs::read_to_string(dir.join("config.xml")).unwrap()
    }

    fn section(text: &str, open: &str, close: &str) -> String {
        let start = text.find(open).unwrap_or(0);
        let end = text[start..].find(close).map(|end| start + end + close.len()).unwrap_or(text.len());
        text[start..end].to_string()
    }

    async fn post_status(app: &App, uri: &str, body: &str) -> (axum::http::StatusCode, Value) {
        use tower::ServiceExt;
        let request = axum::http::Request::builder().method("POST").uri(uri).header("content-type", "application/json").body(axum::body::Body::from(body.to_string())).unwrap();
        let response = app.clone().router().oneshot(request).await.unwrap();
        let status = response.status();
        (status, crate::tests::body_json(response).await)
    }

    #[tokio::test]
    async fn category_set_follows_set_nodes_validate_and_save() {
        let (app, dir) = app();
        // GET: ['result' => 'failed']
        assert_eq!(send(&app, "GET", "/api/firewall/category/set", "").await, json!({"result": "failed"}));
        // the missing key validates nothing and saves (new revision, new persisted_at)
        assert_eq!(send(&app, "POST", "/api/firewall/category/set", "{}").await, json!({"result": "saved"}));
        let text = stored(&dir);
        assert!(text.contains("/api/firewall/category/set made changes"), "{text}");
        assert!(!text.contains("persisted_at=\"1794739771.33\""), "{text}");
        assert!(text.contains("<Category version=\"1.0.0\" persisted_at=\""), "{text}");
        // a container given a scalar is PHP's uncaught exception
        let (status, body) = post_status(&app, "/api/firewall/category/set", r#"{"category":{"categories":"x"}}"#).await;
        assert_eq!(status, 500);
        assert_eq!(body, json!({"errorMessage": "Unexpected error, check log for details"}));
        // a new key is a new item, validated in full (uuid is generated)
        let bad = send(&app, "POST", "/api/firewall/category/set", r#"{"category":{"categories":{"category":{"k":{"color":"zzz"}}}}}"#).await;
        assert_eq!(bad["result"], "failed", "{bad}");
        let keys: Vec<&String> = bad["validations"].as_object().unwrap().keys().collect();
        assert_eq!(keys.len(), 2, "{bad}");
        assert!(keys[0].starts_with("category.categories.category.") && keys[0].ends_with(".name"), "{bad}");
        assert!(keys[1].ends_with(".color"), "{bad}");
        assert_eq!(bad["validations"][keys[1]], "A valid color code consists of 6 hex digits.");
        // a valid new item is stored
        let added = send(&app, "POST", "/api/firewall/category/set", r#"{"category":{"categories":{"category":{"k":{"name":"agent-w2-test","color":"ff0000","auto":"0"}}}}}"#).await;
        assert_eq!(added, json!({"result": "saved"}));
        let got = send(&app, "GET", "/api/firewall/category/get", "").await;
        let items = got["category"]["categories"]["category"].as_object().unwrap().clone();
        let uuid = items.keys().next().unwrap().clone();
        assert_eq!(items[&uuid]["name"], "agent-w2-test");
        // get -> set with the same values leaves the section as it was (apart from persisted_at)
        let before = section(&stored(&dir), "<categories>", "</categories>");
        let body = json!({"category": {"categories": {"category": {&uuid: {"name": "agent-w2-test", "auto": "0", "color": "ff0000"}}}}});
        assert_eq!(send(&app, "POST", "/api/firewall/category/set", &body.to_string()).await, json!({"result": "saved"}));
        assert_eq!(section(&stored(&dir), "<categories>", "</categories>"), before);
        // an existing item is validated on the changed field only, keyed by its uuid
        let body = json!({"category": {"categories": {"category": {&uuid: {"color": "zz"}}}}});
        let failed = send(&app, "POST", "/api/firewall/category/set", &body.to_string()).await;
        assert_eq!(failed, json!({"result": "failed", "validations": {format!("category.categories.category.{uuid}.color"): "A valid color code consists of 6 hex digits."}}));
        // null and unknown keys are ignored
        let body = json!({"category": {"bogus": "1", "categories": {"category": {&uuid: {"name": null}}}}});
        assert_eq!(send(&app, "POST", "/api/firewall/category/set", &body.to_string()).await, json!({"result": "saved"}));
        assert!(stored(&dir).contains("<name>agent-w2-test</name>"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn group_statics_become_new_items_and_clash() {
        let (app, dir) = app();
        let body = r#"{"group":{"ifgroupentry":{"enc0":{"ifname":"enc0","members":"","nogroup":"","sequence":"10","descr":"IPsec encapsulation"}}}}"#;
        let failed = send(&app, "POST", "/api/firewall/group/set", body).await;
        assert_eq!(failed["result"], "failed", "{failed}");
        let validations = failed["validations"].as_object().unwrap();
        let (ifname, messages) = validations.iter().next().unwrap();
        assert!(ifname.ends_with(".ifname"), "{failed}");
        assert_eq!(messages[0], "Group name already exists.", "{failed}");
        assert_eq!(messages[1], "The group name shall not start or end with a digit.", "{failed}");
        assert!(!stored(&dir).contains("<ifgroupentry"), "nothing saved");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn priv_is_volatile_and_never_saved() {
        let (app, dir) = app();
        let before = stored(&dir);
        assert_eq!(send(&app, "POST", "/api/auth/priv/set", r#"{"priv":{"users":"","groups":""}}"#).await, json!({"result": "saved"}));
        assert_eq!(stored(&dir), before, "a :memory: model is not serialized");
        let failed = send(&app, "POST", "/api/auth/priv/set", r#"{"priv":{"users":"nope"}}"#).await;
        assert_eq!(failed, json!({"result": "failed", "validations": {"priv.users": "Option [nope] not in list."}}));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn grouping_turns_a_repeated_message_into_a_list() {
        let grouped = group("vlan", vec![("vlan.a.tag".into(), "Invalid integer value.".into()), ("vlan.a.tag".into(), "Invalid integer value.".into()), ("vlan.a.if".into(), "A value is required.".into())]);
        assert_eq!(Value::Object(grouped), json!({"vlan.vlan.a.tag": ["Invalid integer value."], "vlan.vlan.a.if": "A value is required."}));
    }

    #[test]
    fn field_order_follows_validator_registration() {
        // Vlan.xml: `if` references tag.check001, so `tag` registers first and the
        // shared UniqueConstraint reports (twice) on `tag`.
        let model_rel = "OPNsense/Interfaces/Vlan.xml";
        let model = crate::load_feature(model_rel).unwrap();
        let document = Document::parse("<opnsense><vlans><vlan uuid=\"a\"><if/><tag>x</tag><vlanif/></vlan></vlans></opnsense>").unwrap();
        let bound = model.bind(&document);
        let issues = vec![
            ("vlan.a.if".to_string(), "A value is required.".to_string()),
            ("vlan.a.if".to_string(), "Tag for this device must be unique.".to_string()),
            ("vlan.a.tag".to_string(), "Invalid integer value.".to_string()),
            ("vlan.a.vlanif".to_string(), "A value is required.".to_string()),
        ];
        let ordered = php_field_order(model_rel, &model, &bound, issues);
        let keys: Vec<&str> = ordered.iter().map(|(reference, _)| reference.as_str()).collect();
        assert_eq!(keys, ["vlan.a.tag", "vlan.a.tag", "vlan.a.tag", "vlan.a.tag", "vlan.a.if", "vlan.a.vlanif"], "{ordered:?}");
        let grouped = group("vlan", ordered);
        assert_eq!(grouped["vlan.vlan.a.tag"], json!(["Tag for this device must be unique.", "Invalid integer value."]));
    }

    #[test]
    fn set_nodes_rejects_wrong_shapes_like_php() {
        let model = crate::load_feature("OPNsense/Firewall/Category.xml").unwrap();
        let document = Document::parse("<opnsense/>").unwrap();
        let mut bound = model.bind(&document);
        let statics = Statics::new();
        assert!(set_nodes(&model, &model.items, &mut bound.nodes, &json!({"categories": {"category": {"n": {"name": ["a"]}}}}), "", &statics).is_err());
        assert!(set_nodes(&model, &model.items, &mut bound.nodes, &json!({"categories": {"category": "x"}}), "", &statics).is_err());
        // a scalar root and null values change nothing
        let fresh = model.bind(&document);
        let mut copy = fresh.clone();
        set_nodes(&model, &model.items, &mut copy.nodes, &json!("x"), "", &statics).unwrap();
        set_nodes(&model, &model.items, &mut copy.nodes, &json!({"categories": null}), "", &statics).unwrap();
        assert_eq!(copy, fresh);
        // numbers and booleans as PHP casts them
        set_nodes(&model, &model.items, &mut copy.nodes, &json!({"categories": {"category": {"n": {"name": 1.0, "auto": true}}}}), "", &statics).unwrap();
        let items = model.array(&copy, "categories.category").unwrap();
        assert_eq!(crate::leaf(&items[0].children, "name"), "1");
        assert_eq!(crate::leaf(&items[0].children, "auto"), "1");
        // every leaf of a new item counts as changed
        let changed = changed_leaves(&model.items, None, &fresh.nodes, &copy.nodes);
        assert!(changed.contains(&format!("categories.category.{}.color", items[0].uuid)), "{changed:?}");
    }
}
