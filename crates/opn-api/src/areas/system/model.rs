//! PHP's model presentation for the System pages: `getNodes()` (option
//! fields as `{key: {value, selected}}`), `UIModelGrid::fetch` rows (raw
//! value plus `%field` description), and `searchBase` search/sort/paging.

use std::collections::BTreeMap;

use opn_model::{ArrayItem, Document, FieldKind, FieldSpec, Model, NodeKind, NodeSchema, NodeValue};
use serde_json::{json, Map, Value};

use super::{param, param_int, param_text, value_text};
use crate::areas::Request;
use crate::App;

/// A model and the document it binds to. Models mounted as `/parent/tag+`
/// (users, groups, gateway groups, CAs, certificates) are repeated `<tag>`
/// elements directly under `parent`; the engine binds a container, so they
/// are lifted into a `<plusview>` container and put back on commit.
pub struct Loaded {
    pub model: Model,
    pub real: Document,
    pub view: Document,
    plus: Option<(Vec<String>, String)>,
}

impl Loaded {
    pub fn open(app: &App, model_rel: &str) -> Result<Self, String> {
        let mut model = crate::load_feature(model_rel)?;
        let real = crate::load_config(app)?;
        let Some(stripped) = model.mount.trim().strip_suffix('+').map(str::to_string) else {
            let view = real.clone();
            return Ok(Loaded { model, real, view, plus: None });
        };
        let mut parent: Vec<String> = stripped.split('/').filter(|part| !part.is_empty()).map(str::to_string).collect();
        let tag = parent.pop().unwrap_or_default();
        // The view keeps the rest of the config so catalogs (interfaces, gateways) still resolve.
        let mut view = real.clone();
        let holder = view.root.append_element("plusview");
        if let Some(source) = descend(&real.root, &parent) {
            for item in source.children_named(&tag) {
                let copy = holder.append_element(&tag);
                *copy = item.clone();
            }
        }
        model.mount = "//plusview".into();
        Ok(Loaded { model, real, view, plus: Some((parent, tag)) })
    }

    /// Put the (possibly changed) view back into the real document and save it.
    pub fn commit(mut self, app: &App) -> Result<(), String> {
        if let Some((parent, tag)) = &self.plus {
            let items: Vec<opn_model::Element> = self.view.root.child("plusview").map(|holder| holder.children_named(tag).cloned().collect()).unwrap_or_default();
            let mut cursor = &mut self.real.root;
            for segment in parent {
                cursor = cursor.child_mut(segment);
            }
            cursor.retain_elements(|element| element.name != *tag);
            for item in items {
                let slot = cursor.append_element(tag);
                *slot = item;
            }
            crate::store_config(app, &self.real)
        } else {
            crate::store_config(app, &self.view)
        }
    }
}

fn descend<'a>(root: &'a opn_model::Element, path: &[String]) -> Option<&'a opn_model::Element> {
    let mut cursor = root;
    for segment in path {
        cursor = cursor.child(segment)?;
    }
    Some(cursor)
}

/// Option sources a field may draw from, read once from config.xml.
#[derive(Default)]
pub struct Context {
    pub interfaces: Vec<(String, String)>,
    pub certificates: Vec<(String, String)>,
    pub authorities: Vec<(String, String)>,
    pub groups: Vec<(String, String)>,
    pub users: Vec<(String, String)>,
    pub servers: Vec<(String, String)>,
    /// `ConfigdActionsField` options (`configd actions json`, filtered); empty when not loaded.
    pub actions: Vec<(String, String)>,
}

impl Context {
    pub fn from_document(document: &Document) -> Self {
        let mut context = Context::default();
        if let Some(interfaces) = document.root.child("interfaces") {
            for interface in interfaces.element_children() {
                let descr = interface.child("descr").map(|node| node.text()).filter(|text| !text.is_empty());
                context.interfaces.push((interface.name.clone(), descr.unwrap_or_else(|| interface.name.to_uppercase())));
            }
        }
        for (tag, into) in [("cert", &mut context.certificates), ("ca", &mut context.authorities)] {
            for item in document.root.children_named(tag) {
                let refid = item.child("refid").map(|node| node.text()).unwrap_or_default();
                let descr = item.child("descr").map(|node| node.text()).unwrap_or_default();
                into.push((refid, descr));
            }
        }
        if let Some(system) = document.root.child("system") {
            for group in system.children_named("group") {
                let name = group.child("name").map(|node| node.text()).unwrap_or_default();
                let gid = group.child("gid").map(|node| node.text()).unwrap_or_default();
                context.groups.push((gid, name));
            }
            for user in system.children_named("user") {
                let name = user.child("name").map(|node| node.text()).unwrap_or_default();
                let uid = user.child("uid").map(|node| node.text()).unwrap_or_default();
                context.users.push((uid, name));
            }
            context.servers.push(("Local Database".into(), "Local Database".into()));
            for server in system.children_named("authserver") {
                let name = server.child("name").map(|node| node.text()).unwrap_or_default();
                context.servers.push((name.clone(), name));
            }
        }
        context
    }

    /// The option list PHP would offer for a field, or `None` for free text.
    pub fn options(&self, spec: &FieldSpec) -> Option<Vec<(String, String)>> {
        match spec.type_name.trim_start_matches(".\\") {
            "PrivField" => return Some(super::access::acl_privs().into_iter().map(|(id, name, _)| (id, name)).collect()),
            "MemberField" => return Some(self.users.clone()),
            "GroupMembershipField" => return Some(self.groups.clone()),
            _ => {}
        }
        match spec.kind {
            FieldKind::ConfigdAction if !self.actions.is_empty() => Some(self.actions.clone()),
            FieldKind::Option | FieldKind::Protocol | FieldKind::Country | FieldKind::ConfigdAction if !spec.options.is_empty() => Some(spec.options.clone()),
            FieldKind::Interface => Some(self.interfaces.clone()),
            FieldKind::Certificate => {
                let mut all = self.certificates.clone();
                if spec.type_name.contains("Certificate") && all.is_empty() {
                    all = self.authorities.clone();
                }
                Some(all)
            }
            FieldKind::AuthGroup => Some(self.groups.clone()),
            FieldKind::AuthenticationServer => Some(self.servers.clone()),
            _ if !spec.options.is_empty() => Some(spec.options.clone()),
            _ => None,
        }
    }

    /// `BaseField::getDescription()`: the option labels of the stored value.
    pub fn describe(&self, spec: &FieldSpec, value: &str) -> String {
        let Some(options) = self.options(spec) else {
            return value.to_string();
        };
        value
            .split(',')
            .filter(|item| !item.is_empty())
            .map(|item| options.iter().find(|(key, _)| key == item).map(|(_, label)| label.clone()).unwrap_or_else(|| item.to_string()))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// `getNodes()` for a level of the model.
pub fn php_nodes(schema: &[NodeSchema], nodes: &[(String, NodeValue)], context: &Context) -> Value {
    let mut map = Map::new();
    for (name, value) in nodes {
        let node = schema.iter().find(|node| &node.name == name);
        map.insert(name.clone(), php_value(node, value, context));
    }
    Value::Object(map)
}

fn php_value(schema: Option<&NodeSchema>, value: &NodeValue, context: &Context) -> Value {
    match (value, schema.map(|node| &node.kind)) {
        (NodeValue::Leaf(text), Some(NodeKind::Leaf(spec))) => {
            if spec.kind == FieldKind::UpdateOnly {
                return json!("");
            }
            match context.options(spec) {
                Some(options) => php_list(option_map(spec, &options, text)),
                None if spec.rules.as_list && is_set_field(spec) => set_list(spec, text),
                None => json!(text),
            }
        }
        (NodeValue::Leaf(text), _) => json!(text),
        (NodeValue::Container(children), Some(NodeKind::Container { children: inner })) => php_nodes(inner, children, context),
        (NodeValue::Container(children), _) => php_nodes(&[], children, context),
        (NodeValue::Array(items), kind) => {
            let inner: &[NodeSchema] = match kind {
                Some(NodeKind::Array { children, .. }) => children,
                _ => &[],
            };
            let mut map = Map::new();
            for item in items {
                map.insert(item.uuid.clone(), php_nodes(inner, &item.children, context));
            }
            if map.is_empty() { json!([]) } else { Value::Object(map) }
        }
    }
}

/// Fields built on `BaseSetField` (Hostname, Network, MacAddress, IPPort,
/// CSVList and their subclasses), whose `AsList` form is a value map.
fn is_set_field(spec: &FieldSpec) -> bool {
    matches!(spec.kind, FieldKind::Hostname | FieldKind::Network | FieldKind::MacAddress | FieldKind::IpPort | FieldKind::CsvList)
        || matches!(spec.type_name.trim_start_matches(".\\"), "RangeAddressField" | "DomainIPField" | "AliasReflector")
}

/// `BaseSetField::getNodeData()` with `AsList`: every entry (an empty value is
/// one empty entry) as `{value, selected: 1}`.
fn set_list(spec: &FieldSpec, stored: &str) -> Value {
    let separator = if spec.rules.separator.is_empty() { "," } else { spec.rules.separator.as_str() };
    let mut map = Map::new();
    for entry in stored.split(separator) {
        map.insert(entry.to_string(), json!({"value": entry, "selected": 1}));
    }
    php_list(Value::Object(map))
}

/// `json_encode` of a PHP array whose keys are 0, 1, ... in order is a list.
fn php_list(value: Value) -> Value {
    match value {
        Value::Object(map) if !map.is_empty() && map.keys().enumerate().all(|(index, key)| *key == index.to_string()) => {
            Value::Array(map.into_iter().map(|(_, item)| item).collect())
        }
        other => other,
    }
}

/// `UidField`/`GidField::applyDefault()`: a new item takes the first id from
/// 2000 that no sibling item uses.
fn next_free_ids(schema: &[NodeSchema], siblings: &[ArrayItem], children: &mut [(String, NodeValue)]) {
    for (name, value) in children.iter_mut() {
        let Some(NodeKind::Leaf(spec)) = schema.iter().find(|node| &node.name == name).map(|node| &node.kind) else { continue };
        if !matches!(spec.type_name.trim_start_matches(".\\"), "UidField" | "GidField") {
            continue;
        }
        let used: Vec<i64> = siblings
            .iter()
            .filter_map(|item| item.children.iter().find(|(field, _)| field == name))
            .filter_map(|(_, value)| match value {
                NodeValue::Leaf(text) => text.trim().parse().ok(),
                _ => None,
            })
            .collect();
        if let NodeValue::Leaf(text) = value {
            if text.is_empty() {
                *text = (2000..).find(|id| !used.contains(id)).unwrap_or(2000).to_string();
            }
        }
    }
}

/// `OptionField::getNodeData()`: a blank "None" entry for an optional single select.
fn option_map(spec: &FieldSpec, options: &[(String, String)], stored: &str) -> Value {
    let picked: Vec<&str> = stored.split(',').filter(|item| !item.is_empty()).collect();
    let mut map = Map::new();
    if !spec.required && !spec.multiple {
        map.insert(String::new(), json!({"value": "None", "selected": if picked.is_empty() { 1 } else { 0 }}));
    }
    for (key, label) in options {
        // An option of its own with the empty value ("Default") is the one selected when nothing is stored.
        let selected = if key.is_empty() { picked.is_empty() } else { picked.contains(&key.as_str()) };
        map.insert(key.clone(), json!({"value": label, "selected": if selected { 1 } else { 0 }}));
    }
    for item in &picked {
        if !map.contains_key(*item) {
            map.insert((*item).to_string(), json!({"value": item, "selected": 1}));
        }
    }
    Value::Object(map)
}

/// Field specs of an array item, by (flattened) field name.
fn leaf_specs<'a>(schema: &'a [NodeSchema], prefix: &str, out: &mut Vec<(String, &'a FieldSpec)>) {
    for node in schema {
        let name = if prefix.is_empty() { node.name.clone() } else { format!("{prefix}.{}", node.name) };
        match &node.kind {
            NodeKind::Leaf(spec) => out.push((name, spec)),
            NodeKind::Container { children } => leaf_specs(children, &name, out),
            NodeKind::Array { .. } => {}
        }
    }
}

/// PHP's `$filter_funct` on a built row.
pub type RowFilter<'a> = &'a dyn Fn(&Map<String, Value>) -> bool;
/// An edit applied to each built row (virtual columns).
pub type RowAdjust<'a> = &'a dyn Fn(&mut Map<String, Value>);

/// `searchBase($path)` over a model array: `UIModelGrid::fetch` rows,
/// `searchPhrase` tokens (description preferred), `sort`, `rowCount`, `current`.
/// `filter` mirrors PHP's `$filter_funct`; `adjust` edits each row after it is built.
pub fn search(
    app: &App,
    request: &Request<'_>,
    model_rel: &str,
    items: &str,
    default_sort: Option<&str>,
    filter: Option<RowFilter<'_>>,
    adjust: Option<RowAdjust<'_>>,
) -> Value {
    let loaded = match Loaded::open(app, model_rel) {
        Ok(loaded) => loaded,
        Err(message) => return json!({"rows": [], "rowCount": 0, "total": 0, "current": 1, "errorMessage": message}),
    };
    let context = Context::from_document(&loaded.real);
    let rows = rows(&loaded.model, &loaded.view, items, &context);
    let rows: Vec<Map<String, Value>> = rows
        .into_iter()
        .filter(|row| filter.is_none_or(|filter| filter(row)))
        .map(|mut row| {
            if let Some(adjust) = adjust {
                adjust(&mut row);
            }
            row
        })
        .collect();
    page(request, rows, default_sort)
}

/// Rows of a model array the way `UIModelGrid::fetch` builds them.
pub fn rows(model: &Model, document: &Document, items: &str, context: &Context) -> Vec<Map<String, Value>> {
    let bound = model.bind(document);
    let (Ok(list), Ok(schema)) = (model.array(&bound, items), model.item_schema(items)) else {
        return Vec::new();
    };
    let mut specs = Vec::new();
    leaf_specs(schema, "", &mut specs);
    list.iter()
        .map(|item| {
            let mut row = Map::new();
            row.insert("uuid".into(), json!(item.uuid));
            let mut flat = BTreeMap::new();
            flatten_leaves(&item.children, "", &mut flat);
            for (name, spec) in &specs {
                let raw = flat.get(name).cloned().unwrap_or_default();
                let raw = if spec.kind == FieldKind::UpdateOnly { String::new() } else { raw };
                let descr = context.describe(spec, &raw);
                row.insert(name.clone(), json!(raw));
                if descr != raw {
                    row.insert(format!("%{name}"), json!(descr));
                }
            }
            row
        })
        .collect()
}

/// After a row's leaves were overwritten (PHP assigns parsed values onto the
/// model nodes before `fetch`): values become strings, as node values are,
/// and each option field's `%field` description is taken again.
pub fn redescribe(model: &Model, items: &str, context: &Context, row: &mut Map<String, Value>) {
    let Ok(schema) = model.item_schema(items) else { return };
    let mut specs = Vec::new();
    leaf_specs(schema, "", &mut specs);
    for (name, spec) in specs {
        let raw = match row.get(&name) {
            Some(Value::String(text)) => text.clone(),
            Some(Value::Number(number)) => number.to_string(),
            Some(Value::Bool(flag)) => if *flag { "1".to_string() } else { String::new() },
            _ => continue,
        };
        row.insert(name.clone(), json!(raw));
        let descr = context.describe(spec, &raw);
        if descr != raw {
            row.insert(format!("%{name}"), json!(descr));
        } else {
            row.shift_remove(&format!("%{name}"));
        }
    }
}

fn flatten_leaves(nodes: &[(String, NodeValue)], prefix: &str, out: &mut BTreeMap<String, String>) {
    for (name, value) in nodes {
        let path = if prefix.is_empty() { name.clone() } else { format!("{prefix}.{name}") };
        match value {
            NodeValue::Leaf(text) => {
                out.insert(path, text.clone());
            }
            NodeValue::Container(children) => flatten_leaves(children, &path, out),
            NodeValue::Array(_) => {}
        }
    }
}

/// `UIModelGrid::fetchBindRequest` on prepared rows: search on every field
/// (description first), natural sort, paging (`rowCount` -1 is all).
pub fn page(request: &Request<'_>, rows: Vec<Map<String, Value>>, default_sort: Option<&str>) -> Value {
    let per_page = param_int(request, "rowCount", -1);
    let current = param_int(request, "current", 1).max(1);
    let tokens: Vec<String> = param_text(request, "searchPhrase").unwrap_or_default().split(' ').filter(|token| !token.is_empty()).map(str::to_lowercase).collect();
    let mut rows = rows;
    let posted = match param(request, "sort") {
        Some(Value::Object(sort)) if !sort.is_empty() => sort.into_iter().next().map(|(key, order)| (key, order.as_str() == Some("desc"))),
        _ => None,
    };
    if let Some((key, descending)) = posted.or_else(|| default_sort.map(|key| (key.to_string(), false))) {
        // ArrayField::sortedBy(): the field's description padded to 30 (right
        // aligned when numeric) plus the item key, then ksort(SORT_NATURAL |
        // SORT_FLAG_CASE). A field the items lack leaves the key alone.
        let sort_key = |row: &Map<String, Value>| {
            let mut sort_key = String::new();
            if let Some(value) = row.get(&format!("%{key}")).or_else(|| row.get(&key)) {
                let text = value_text(value);
                let numeric = !text.trim().is_empty() && text.trim().parse::<f64>().is_ok() && !text.chars().any(|c| c.is_ascii_alphabetic() && !matches!(c, 'e' | 'E'));
                sort_key = if numeric { format!("{text:>30},") } else { format!("{text:<30},") };
            }
            sort_key.push_str(&row.get("uuid").map(value_text).unwrap_or_default());
            sort_key
        };
        rows.sort_by(|left, right| {
            let order = opn_model::strnatcasecmp(&sort_key(left), &sort_key(right));
            if descending { order.reverse() } else { order }
        });
    }
    let matching: Vec<Map<String, Value>> = rows
        .into_iter()
        .filter(|row| {
            tokens.iter().all(|token| {
                row.iter().filter(|(key, _)| !key.starts_with('%')).any(|(key, value)| {
                    let shown = row.get(&format!("%{key}")).unwrap_or(value);
                    value_text(shown).to_lowercase().contains(token)
                })
            })
        })
        .collect();
    let total = matching.len();
    let shown: Vec<Value> = if per_page == -1 {
        matching.into_iter().map(Value::Object).collect()
    } else {
        matching.into_iter().skip(((current - 1) * per_page).max(0) as usize).take(per_page.max(0) as usize).map(Value::Object).collect()
    };
    json!({"rows": shown, "rowCount": shown.len(), "total": total, "current": current})
}

/// `getBase($key, $path, $uuid)`: one item (or a new one) as `getNodes()`.
pub fn get_item(app: &App, model_rel: &str, items: &str, key: &str, uuid: Option<&str>) -> Value {
    let Ok(Loaded { model, real, view: document, .. }) = Loaded::open(app, model_rel) else {
        return json!([]);
    };
    let context = Context::from_document(&real);
    let bound = model.bind(&document);
    let Ok(schema) = model.item_schema(items) else {
        return json!([]);
    };
    let children = match uuid {
        Some(uuid) => {
            let Ok(list) = model.array(&bound, items) else { return json!([]) };
            match list.iter().find(|item| item.uuid == uuid) {
                Some(item) => item.children.clone(),
                None => return json!([]),
            }
        }
        None => match model.new_item(items) {
            Ok((_, mut children)) => {
                let siblings = model.array(&bound, items).map(|list| list.as_slice()).unwrap_or(&[]);
                next_free_ids(schema, siblings, &mut children);
                children
            }
            Err(_) => return json!([]),
        },
    };
    json!({ key: php_nodes(schema, &children, &context) })
}

/// `getModel()->getNodes()` of a whole container model under `name`.
pub fn get_container(app: &App, model_rel: &str, name: &str) -> Value {
    let Ok(Loaded { model, real, view: document, .. }) = Loaded::open(app, model_rel) else {
        return json!({ name: {} });
    };
    let context = Context::from_document(&real);
    let bound = model.bind(&document);
    json!({ name: php_nodes(&model.items, &bound.nodes, &context) })
}

/// Write operations of `ApiMutableModelControllerBase` on one model array.
pub enum Op<'a> {
    Add(&'a Value),
    Set(&'a str, &'a Value),
    Del(&'a str),
    /// `toggleBase($path, $uuid, $enabled)` on the `enabled` field (or `field`).
    Toggle(&'a str, Option<&'a str>, &'a str),
}

/// Run one write under the config lock and save on success. Results are
/// PHP's: `saved` (+uuid), `failed` + `validations`, `deleted`/`not found`,
/// `Enabled`/`Disabled` + `changed`.
pub fn mutate(app: &App, model_rel: &str, items: &str, key: &str, op: Op<'_>) -> Value {
    let _guard = app.inner.gate.lock().expect("lock");
    let mut loaded = match Loaded::open(app, model_rel) {
        Ok(loaded) => loaded,
        Err(message) => return json!({"result": "failed", "errorMessage": message}),
    };
    let model = &loaded.model;
    let document = &mut loaded.view;
    let api = crate::grid::ArrayApi { items, key };
    let result = match op {
        Op::Add(body) => api.add(model, document, body),
        Op::Set(uuid, body) => api.set(model, document, uuid, body),
        Op::Del(uuids) => {
            let deleted = api.del(model, document, uuids);
            if deleted["result"] == "deleted" { deleted } else { json!({"result": "not found"}) }
        }
        Op::Toggle(uuid, enabled, field) => toggle(model, document, items, uuid, enabled, field),
    };
    let wrote = matches!(result["result"].as_str(), Some("saved" | "deleted")) || result["changed"] == true;
    if wrote {
        if let Err(message) = loaded.commit(app) {
            return json!({"result": "failed", "errorMessage": message});
        }
    }
    result
}

/// `toggleBase($path, $uuids, $enabled)`: `$uuids` may be a comma separated
/// batch (explicit 0/1 only). As in PHP, `changed` (which decides the save)
/// is the last found item's.
fn toggle(model: &Model, document: &mut Document, items: &str, uuids: &str, enabled: Option<&str>, field: &str) -> Value {
    let wanted: Vec<&str> = uuids.split(',').filter(|id| !id.is_empty()).collect();
    if wanted.len() > 1 && enabled.is_none() {
        return super::user_exception("Toggle with a list of items in only supported for explicit actions [0,1]", "Toggle");
    }
    let mut bound = model.bind(document);
    let Ok(list) = model.array(&bound, items) else {
        return json!({"result": "failed"});
    };
    let mut list = list.clone();
    let mut result = Map::new();
    result.insert("result".into(), json!("failed"));
    for uuid in wanted {
        let Some(item) = list.iter_mut().find(|item| item.uuid == uuid) else { continue };
        let Some((_, NodeValue::Leaf(text))) = item.children.iter_mut().find(|(name, _)| name == field) else { continue };
        result.insert("changed".into(), json!(true));
        match enabled {
            Some(value @ ("0" | "1")) => {
                result.insert("result".into(), json!(if value == "1" { "Enabled" } else { "Disabled" }));
                result.insert("changed".into(), json!(text.as_str() != value));
                *text = value.to_string();
            }
            Some(_) => {
                result.insert("changed".into(), json!(false));
                break;
            }
            None if text == "1" => {
                result.insert("result".into(), json!("Disabled"));
                *text = "0".into();
            }
            None => {
                result.insert("result".into(), json!("Enabled"));
                *text = "1".into();
            }
        }
    }
    if result.get("changed") == Some(&json!(true)) {
        if model.replace_items(&mut bound, items, list).is_err() {
            return json!({"result": "failed"});
        }
        model.write(document, &bound);
    }
    Value::Object(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn option_maps_mark_the_stored_value() {
        let model = Model::parse(r#"<model><mount>//OPNsense/x</mount><items><mode type="OptionField"><Required>Y</Required><OptionValues><a>Alpha</a><b>Beta</b></OptionValues></mode><free type="TextField"/><ifs type="InterfaceField"><Multiple>Y</Multiple></ifs></items></model>"#).unwrap();
        let document = Document::parse("<opnsense><interfaces><lan><descr>LAN</descr></lan><opt1/></interfaces><OPNsense><x><mode>b</mode><free>hi</free><ifs>lan,opt1</ifs></x></OPNsense></opnsense>").unwrap();
        let bound = model.bind(&document);
        let context = Context::from_document(&document);
        let nodes = php_nodes(&model.items, &bound.nodes, &context);
        assert_eq!(nodes["mode"]["b"], json!({"value": "Beta", "selected": 1}));
        assert_eq!(nodes["mode"]["a"]["selected"], 0);
        assert!(nodes["mode"].get("").is_none(), "required selects have no blank entry");
        assert_eq!(nodes["free"], "hi");
        assert_eq!(nodes["ifs"]["opt1"], json!({"value": "OPT1", "selected": 1}));
    }
}
