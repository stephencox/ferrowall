//! `ApiMutableModelControllerBase` and `UIModelGrid` as the interfaces
//! controllers use them: `getNodes` with option lists (`{key: {value,
//! selected}}`), `searchBase` with `%field` descriptions, and add/set/del
//! with per-item validations keyed `<post_field>.<field>`.
//!
//! Field values, defaults, masks and constraints come from `opn_model`. The
//! option lists of dynamic list fields (interfaces, devices) are computed by
//! the caller and passed in as [`Options`].

use std::collections::HashMap;
use std::path::PathBuf;

use opn_model::{ArrayItem, Bound, Catalog, Document, FieldKind, FieldSpec, Model, NodeKind, NodeSchema, NodeValue};
use serde_json::{json, Map, Value};

use super::super::Request;
use super::php::{self, J};

/// Field name → ordered `(key, label)` options; a label may be an object
/// (`{"value": ..., "optgroup": ...}`) which is passed through, as PHP does.
pub type Options = HashMap<String, Vec<(String, J)>>;

pub struct Mvc {
    pub model: Model,
    blank: HashMap<String, String>,
}

/// Where the 26.7 model XML lives: the guest's tree in production, the copy
/// under `testdata/interfaces/models` in unit tests.
pub fn models_dir() -> PathBuf {
    if cfg!(test) {
        return PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/interfaces/models");
    }
    crate::models_root()
}

pub fn load(relative: &str) -> Result<Mvc, String> {
    let path = models_dir().join(relative);
    let text = std::fs::read_to_string(&path).map_err(|err| format!("{}: {err}", path.display()))?;
    let model = Model::parse(&text).map_err(|err| err.to_string())?;
    let mut blank = HashMap::new();
    if let Ok(document) = Document::parse(&text) {
        collect_blank(&document.root, &mut blank);
    }
    Ok(Mvc { model, blank })
}

fn collect_blank(element: &opn_model::Element, out: &mut HashMap<String, String>) {
    for child in element.element_children() {
        if let Some(desc) = child.child("BlankDesc") {
            out.insert(child.name.clone(), desc.text());
        }
        collect_blank(child, out);
    }
}

/// How `getNodeData` renders a leaf.
enum Shape<'a> {
    List(Vec<(String, J)>, bool),
    Set(&'a str),
    Text,
}

const STATIC_LISTS: [&str; 3] = ["OptionField", "ProtocolField", "CountryField"];
const SET_FIELDS: [&str; 5] = ["NetworkField", "HostnameField", "MacAddressField", "CSVListField", "IPPortField"];

fn base_type(spec: &FieldSpec) -> &str {
    spec.type_name.rsplit('\\').next().unwrap_or(&spec.type_name)
}

fn shape<'a>(name: &str, spec: &'a FieldSpec, options: &Options) -> Shape<'a> {
    if let Some(list) = options.get(name) {
        return Shape::List(list.clone(), spec.multiple);
    }
    let base = base_type(spec);
    if STATIC_LISTS.contains(&base) {
        let list = spec.options.iter().map(|(key, label)| (key.clone(), J::str(label.clone()))).collect();
        return Shape::List(list, spec.multiple);
    }
    if SET_FIELDS.contains(&base) && spec.rules.as_list {
        return Shape::Set(spec.rules.separator.as_str());
    }
    Shape::Text
}

impl Mvc {
    fn blank_desc(&self, name: &str) -> String {
        self.blank.get(name).cloned().unwrap_or_else(|| "None".into())
    }

    /// `BaseField::getNodes` for one item (or the model root).
    pub fn nodes(&self, schema: &[NodeSchema], values: &[(String, NodeValue)], options: &Options) -> J {
        let mut out: Vec<(String, J)> = Vec::new();
        for node in schema {
            let Some((_, value)) = values.iter().find(|(name, _)| name == &node.name) else {
                continue;
            };
            match (&node.kind, value) {
                (NodeKind::Container { children }, NodeValue::Container(inner)) => {
                    out.push((node.name.clone(), self.nodes(children, inner, options)));
                }
                (NodeKind::Array { children, .. }, NodeValue::Array(items)) => {
                    let map = items.iter().map(|item| (item.uuid.clone(), self.nodes(children, &item.children, options))).collect();
                    out.push((node.name.clone(), php::php_array(map)));
                }
                (NodeKind::Leaf(spec), NodeValue::Leaf(text)) => {
                    out.push((node.name.clone(), self.leaf_data(&node.name, spec, text, options)));
                }
                _ => {}
            }
        }
        J::Obj(out)
    }

    fn leaf_data(&self, name: &str, spec: &FieldSpec, text: &str, options: &Options) -> J {
        if spec.kind == FieldKind::UpdateOnly {
            return J::str("");
        }
        match shape(name, spec, options) {
            Shape::List(list, multiple) => {
                let selected: Vec<&str> = text.split(',').collect();
                let mut pairs = Vec::new();
                if !spec.required && !multiple {
                    pairs.push((String::new(), J::obj(vec![("value", J::str(self.blank_desc(name))), ("selected", J::from(i64::from(text.is_empty())))])));
                }
                for (key, label) in list {
                    let mut entry = match label {
                        J::Obj(map) if map.iter().any(|(name, _)| name == "value") => J::Obj(map),
                        other => J::obj(vec![("value", other)]),
                    };
                    entry.set("selected", J::from(i64::from(selected.contains(&key.as_str()))));
                    pairs.push((key, entry));
                }
                php::php_array(pairs)
            }
            Shape::Set(separator) => {
                let pairs = text
                    .split(separator)
                    .map(|entry| (entry.to_string(), J::obj(vec![("value", J::str(entry)), ("selected", J::from(1))])))
                    .collect();
                php::php_array(pairs)
            }
            Shape::Text => J::str(text),
        }
    }

    /// `getDescription()`: option labels for list fields, the value otherwise.
    pub fn description(&self, name: &str, spec: &FieldSpec, text: &str, options: &Options) -> String {
        match shape(name, spec, options) {
            Shape::List(list, _) => text
                .split(',')
                .filter(|item| !item.is_empty())
                .map(|item| {
                    list.iter()
                        .find(|(key, _)| key == item)
                        .map(|(_, label)| match label {
                            J::Obj(_) => label.get("value").map(J::text).unwrap_or_default(),
                            other => other.text(),
                        })
                        .unwrap_or_else(|| item.to_string())
                })
                .collect::<Vec<_>>()
                .join(", "),
            _ => text.to_string(),
        }
    }

    /// One grid row: `uuid`, every flat leaf, and `%leaf` where the description differs.
    pub fn row(&self, schema: &[NodeSchema], item: &ArrayItem, options: &Options) -> Map<String, Value> {
        let mut row = Map::new();
        row.insert("uuid".into(), Value::String(item.uuid.clone()));
        self.flat_row(schema, &item.children, "", options, &mut row);
        row
    }

    fn flat_row(&self, schema: &[NodeSchema], values: &[(String, NodeValue)], prefix: &str, options: &Options, row: &mut Map<String, Value>) {
        for node in schema {
            let Some((_, value)) = values.iter().find(|(name, _)| name == &node.name) else {
                continue;
            };
            let path = if prefix.is_empty() { node.name.clone() } else { format!("{prefix}.{}", node.name) };
            match (&node.kind, value) {
                (NodeKind::Container { children }, NodeValue::Container(inner)) => {
                    self.flat_row(children, inner, &path, options, row);
                }
                (NodeKind::Leaf(spec), NodeValue::Leaf(text)) => {
                    let shown = if spec.kind == FieldKind::UpdateOnly { String::new() } else { text.clone() };
                    let descr = self.description(&node.name, spec, &shown, options);
                    row.insert(path.clone(), Value::String(shown.clone()));
                    if descr != shown {
                        row.insert(format!("%{path}"), Value::String(descr));
                    }
                }
                _ => {}
            }
        }
    }

    /// `UIModelGrid::fetchBindRequest` over the rows of one array.
    pub fn search(
        &self,
        rows: Vec<Map<String, Value>>,
        request: &Request<'_>,
        fields: Option<&[&str]>,
        default_sort: Option<&str>,
    ) -> Value {
        let per_page = int(request, "rowCount", -1);
        let current = int(request, "current", 1);
        let (sort_by, descending) = match php::sort_param(request) {
            Some((key, desc)) => (Some(key), desc),
            None => (default_sort.map(str::to_string), false),
        };
        let mut rows = rows;
        if let Some(key) = sort_by {
            rows.sort_by(|left, right| {
                let order = php::strnatcasecmp(&sort_value(left, &key), &sort_value(right, &key));
                if descending {
                    order.reverse()
                } else {
                    order
                }
            });
        }
        let phrase = php::param_str(request, "searchPhrase").unwrap_or_default();
        let tokens: Vec<String> = phrase.split(' ').filter(|token| !token.is_empty()).map(str::to_lowercase).collect();
        let mut field_list: Vec<String> = match fields {
            Some(list) => list.iter().map(|field| field.to_string()).collect(),
            None => rows
                .first()
                .map(|row| row.keys().filter(|key| !key.starts_with('%') && key.as_str() != "uuid").cloned().collect())
                .unwrap_or_default(),
        };
        // `Type::containsUUID($search_tokens)`: only then is the uuid searched (exact ids).
        if tokens.iter().any(|token| is_uuid(token)) {
            field_list.push("uuid".to_string());
        }
        let mut out = Vec::new();
        let mut index: i64 = 0;
        for row in rows {
            let found = tokens.iter().all(|token| {
                field_list.iter().any(|field| {
                    let value = row.get(&format!("%{field}")).or_else(|| row.get(field)).map(php::scalar).unwrap_or_default();
                    !value.is_empty() && value.to_lowercase().contains(token.as_str())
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
        json!({"rows": out, "rowCount": out.len(), "total": index, "current": current})
    }

    /// Validations for one array item, keyed `<prefix>.<field>`; list fields with
    /// computed options are checked against those options.
    pub fn item_validations(
        &self,
        document: &Document,
        bound: &Bound,
        items: &str,
        uuid: &str,
        prefix: &str,
        options: &Options,
    ) -> Vec<(String, String)> {
        let mut out = Vec::new();
        let catalog = Catalog::from_document(document);
        let reference = format!("{items}.{uuid}");
        for issue in self.model.validate_with(bound, &catalog) {
            let Some(field) = issue.reference.strip_prefix(&reference) else {
                continue;
            };
            let field = field.trim_start_matches('.');
            if issue.reference != reference && !issue.reference.starts_with(&format!("{reference}.")) {
                continue;
            }
            if options.contains_key(field) && issue.message.contains("not in list") {
                continue;
            }
            let message = single_option_message(&self.model.items, field, issue.message);
            if integer_fails_twice(&self.model.items, field, bound, &issue.reference) {
                out.push((format!("{prefix}.{field}"), message.clone()));
            }
            out.push((format!("{prefix}.{field}"), message));
        }
        if let (Ok(schema), Ok(rows)) = (self.model.item_schema(items), self.model.array(bound, items)) {
            if let Some(item) = rows.iter().find(|item| item.uuid == uuid) {
                out.extend(list_checks(schema, &item.children, prefix, options));
            }
        }
        out
    }

    /// Validations for a container model (`setAction`), keyed `<prefix>.<path>`.
    pub fn model_validations(&self, document: &Document, bound: &Bound, prefix: &str, options: &Options) -> Vec<(String, String)> {
        let catalog = Catalog::from_document(document);
        let mut out = Vec::new();
        for issue in self.model.validate_with(bound, &catalog) {
            let leaf = issue.reference.rsplit('.').next().unwrap_or("");
            if options.contains_key(leaf) && issue.message.contains("not in list") {
                continue;
            }
            let message = single_option_message(&self.model.items, &issue.reference, issue.message);
            if integer_fails_twice(&self.model.items, &issue.reference, bound, &issue.reference) {
                out.push((format!("{prefix}.{}", issue.reference), message.clone()));
            }
            out.push((format!("{prefix}.{}", issue.reference), message));
        }
        out.extend(container_list_checks(&self.model.items, &bound.nodes, prefix, options));
        out
    }
}

/// `BaseListField` reports a bad single value as "Option [] not in list."
/// (`sprintf` with no content); only multi-selects name the item.
fn single_option_message(schema: &[NodeSchema], reference: &str, message: String) -> String {
    if !(message.starts_with("Option [") && message.ends_with("] not in list.")) {
        return message;
    }
    let leaf = reference.rsplit('.').next().unwrap_or(reference);
    let multiple = find_spec(schema, leaf).is_some_and(|spec| spec.multiple);
    if multiple {
        message
    } else {
        "Option [] not in list.".to_string()
    }
}

/// `IntegerField` runs MinMaxValidator and IntegerValidator with the same
/// message: a value that is not an integer fails both.
fn integer_fails_twice(schema: &[NodeSchema], field: &str, bound: &Bound, reference: &str) -> bool {
    let leaf = field.rsplit('.').next().unwrap_or(field);
    let Some(spec) = find_spec(schema, leaf) else {
        return false;
    };
    if spec.kind != FieldKind::Integer || (spec.minimum.is_none() && spec.maximum.is_none()) {
        return false;
    }
    match value_at(&bound.nodes, reference) {
        Some(text) => !text.is_empty() && text.trim().parse::<i64>().is_err(),
        None => false,
    }
}

/// The leaf text at a dotted reference (`settings.packetsize`, `vlan.<uuid>.tag`).
fn value_at(nodes: &[(String, NodeValue)], reference: &str) -> Option<String> {
    let mut parts = reference.split('.');
    let mut current = nodes;
    let mut part = parts.next()?;
    loop {
        let (_, value) = current.iter().find(|(name, _)| name == part)?;
        match value {
            NodeValue::Leaf(text) => return parts.next().is_none().then(|| text.clone()),
            NodeValue::Container(children) => current = children,
            NodeValue::Array(items) => {
                let uuid = parts.next()?;
                current = &items.iter().find(|item| item.uuid == uuid)?.children;
            }
        }
        part = parts.next()?;
    }
}

fn find_spec<'a>(schema: &'a [NodeSchema], name: &str) -> Option<&'a FieldSpec> {
    for node in schema {
        match &node.kind {
            NodeKind::Leaf(spec) if node.name == name => return Some(spec),
            NodeKind::Container { children } | NodeKind::Array { children, .. } => {
                if let Some(found) = find_spec(children, name) {
                    return Some(found);
                }
            }
            _ => {}
        }
    }
    None
}

fn container_list_checks(schema: &[NodeSchema], values: &[(String, NodeValue)], prefix: &str, options: &Options) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for node in schema {
        let Some((_, value)) = values.iter().find(|(name, _)| name == &node.name) else {
            continue;
        };
        if let (NodeKind::Container { children }, NodeValue::Container(inner)) = (&node.kind, value) {
            out.extend(container_list_checks(children, inner, &format!("{prefix}.{}", node.name), options));
        }
    }
    out.extend(list_checks(schema, values, prefix, options));
    out
}

/// `BaseListField` membership for the computed option lists.
fn list_checks(schema: &[NodeSchema], values: &[(String, NodeValue)], prefix: &str, options: &Options) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for node in schema {
        let NodeKind::Leaf(spec) = &node.kind else {
            continue;
        };
        let Some(list) = options.get(&node.name) else {
            continue;
        };
        let Some((_, NodeValue::Leaf(text))) = values.iter().find(|(name, _)| name == &node.name) else {
            continue;
        };
        if text.is_empty() {
            continue;
        }
        let known = |item: &str| list.iter().any(|(key, _)| key == item);
        let message = |item: &str| match &spec.message {
            Some(custom) if custom.matches("%s").count() == 1 => custom.replace("%s", item),
            Some(custom) => custom.clone(),
            None => format!("Option [{item}] not in list."),
        };
        if spec.multiple {
            for item in text.split(',') {
                if !known(item) {
                    out.push((format!("{prefix}.{}", node.name), message(item)));
                }
            }
        } else if !known(text) {
            out.push((format!("{prefix}.{}", node.name), message("")));
        }
    }
    out
}

fn int(request: &Request<'_>, name: &str, default: i64) -> i64 {
    match php::param(request, name) {
        Some(Value::Number(number)) => number.as_i64().unwrap_or(default),
        Some(Value::String(text)) => text.trim().parse().unwrap_or(default),
        _ => default,
    }
}

fn sort_value(row: &Map<String, Value>, key: &str) -> String {
    row.get(key).map(php::scalar).unwrap_or_default()
}

/// Group `(field, message)` pairs the way `validate()` does: one message is a
/// string, several are a list (duplicates dropped).
pub fn group(messages: Vec<(String, String)>) -> Map<String, Value> {
    // ApiMutableModelControllerBase::validate(): the first message is a string;
    // any further message for the field (even the same text) turns it into a list.
    let mut out = Map::new();
    for (field, message) in messages {
        match out.get_mut(&field) {
            None => {
                out.insert(field, Value::String(message));
            }
            Some(slot) => {
                if let Value::String(first) = slot.clone() {
                    *slot = Value::Array(vec![Value::String(first)]);
                }
                if let Value::Array(items) = slot {
                    if !items.iter().any(|item| item.as_str() == Some(message.as_str())) {
                        items.push(Value::String(message));
                    }
                }
            }
        }
    }
    out
}

/// Apply a posted map (`setNodes`) onto item children; non-scalar values for a
/// leaf are refused as PHP's "expected a single value".
pub fn set_nodes(schema: &[NodeSchema], children: &mut [(String, NodeValue)], posted: &Map<String, Value>) -> Result<(), String> {
    let mut flat = Map::new();
    for (key, value) in posted {
        let Some(node) = schema.iter().find(|node| &node.name == key) else {
            continue;
        };
        match (&node.kind, value) {
            (NodeKind::Leaf(_), Value::Array(_) | Value::Object(_)) => {
                return Err(format!("Invalid input type for {key}: expected a single value"));
            }
            (NodeKind::Leaf(_), other) => {
                flat.insert(key.clone(), Value::String(php::scalar(other)));
            }
            (_, other) => {
                flat.insert(key.clone(), other.clone());
            }
        }
    }
    Model::apply_map(schema, children, &flat)
}

pub fn leaf<'a>(children: &'a [(String, NodeValue)], name: &str) -> &'a str {
    match children.iter().find(|(key, _)| key == name) {
        Some((_, NodeValue::Leaf(text))) => text,
        _ => "",
    }
}

pub fn set_leaf(children: &mut [(String, NodeValue)], name: &str, value: &str) {
    if let Some((_, NodeValue::Leaf(text))) = children.iter_mut().find(|(key, _)| key == name) {
        *text = value.to_string();
    }
}

/// One `ArrayField` of a model plus the controller's names for it, e.g.
/// path `bridged` posted as `bridge`.
pub struct Grid<'a> {
    pub mvc: &'a Mvc,
    pub path: &'a str,
    pub key: &'a str,
}

impl Grid<'_> {
    pub fn schema(&self) -> &[NodeSchema] {
        self.mvc.model.item_schema(self.path).unwrap_or(&[])
    }

    pub fn items(&self, bound: &Bound) -> Vec<ArrayItem> {
        self.mvc.model.array(bound, self.path).cloned().unwrap_or_default()
    }

    pub fn rows(&self, bound: &Bound, options: &Options) -> Vec<Map<String, Value>> {
        let schema = self.schema();
        self.items(bound).iter().map(|item| self.mvc.row(schema, item, options)).collect()
    }

    /// A new (unsaved) item, with auto numbers filled as `Add()` does.
    pub fn new_item(&self, bound: &Bound) -> Option<ArrayItem> {
        let (uuid, children) = self.mvc.model.new_item(self.path).ok()?;
        let mut probe = bound.clone();
        let mut items = self.items(&probe);
        items.push(ArrayItem { uuid: uuid.clone(), children });
        self.mvc.model.replace_items(&mut probe, self.path, items).ok()?;
        self.mvc.model.fill_auto_numbers(&mut probe);
        self.items(&probe).into_iter().find(|item| item.uuid == uuid)
    }

    /// `getBase($key, $path, $uuid)`.
    pub fn get(&self, bound: &Bound, uuid: Option<&str>, options: &Options) -> Option<J> {
        let schema = self.schema();
        let item = match uuid {
            Some(uuid) => self.items(bound).into_iter().find(|item| item.uuid == uuid)?,
            None => self.new_item(bound)?,
        };
        Some(self.mvc.nodes(schema, &item.children, options))
    }

    /// Store `item` (new or replaced) and validate it. Returns the validations;
    /// on success the bound model holds the change.
    pub fn put(&self, document: &Document, bound: &mut Bound, item: ArrayItem, options: &Options) -> Vec<(String, String)> {
        let mut items = self.items(bound);
        match items.iter_mut().find(|existing| existing.uuid == item.uuid) {
            Some(slot) => *slot = item.clone(),
            None => items.push(item.clone()),
        }
        if self.mvc.model.replace_items(bound, self.path, items).is_err() {
            return vec![(format!("{}.", self.key), "array path not found".into())];
        }
        self.mvc.model.fill_auto_numbers(bound);
        self.mvc.item_validations(document, bound, self.path, &item.uuid, self.key, options)
    }

    pub fn remove(&self, bound: &mut Bound, uuid: &str) -> bool {
        let items = self.items(bound);
        let kept: Vec<ArrayItem> = items.iter().filter(|item| item.uuid != uuid).cloned().collect();
        if kept.len() == items.len() {
            return false;
        }
        self.mvc.model.replace_items(bound, self.path, kept).is_ok()
    }
}

pub fn is_uuid(value: &str) -> bool {
    let parts: Vec<&str> = value.split('-').collect();
    parts.len() == 5
        && [8, 4, 4, 4, 12].iter().zip(&parts).all(|(len, part)| part.len() == *len)
        && value.chars().all(|ch| ch == '-' || ch.is_ascii_hexdigit())
}
