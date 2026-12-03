//! `controllers/OPNsense/Base/ControllerBase.php`'s forms: `getForm()` (`parseFormNode()`)
//! and `getFormGrid()`, reading `controllers/<vendor>/<module>/forms/<name>.xml` from the
//! installed MVC tree.

use std::cmp::Ordering;
use std::path::{Path, PathBuf};

use ferrowall_model::gettext::Catalog;
use ferrowall_model::{Document, Element, Error};
use serde_json::{Map, Value};

/// A PHP array as `parseFormNode()` builds one: integer and string keys in insertion order.
#[derive(Debug, Clone, Default)]
struct PhpArray {
    entries: Vec<(Key, Value)>,
    next: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Key {
    Int(i64),
    Str(String),
}

impl PhpArray {
    fn set(&mut self, key: &str, value: Value) {
        let key = Key::Str(key.to_string());
        match self
            .entries
            .iter_mut()
            .find(|(existing, _)| *existing == key)
        {
            Some(entry) => entry.1 = value,
            None => self.entries.push((key, value)),
        }
    }

    fn push(&mut self, value: Value) {
        self.entries.push((Key::Int(self.next), value));
        self.next += 1;
    }

    /// `array_merge($this, $other)`: `other`'s string keys set over these, its numbered
    /// entries appended.
    fn merge(&mut self, other: PhpArray) {
        for (key, value) in other.entries {
            match key {
                Key::Str(name) => self.set(&name, value),
                Key::Int(_) => self.push(value),
            }
        }
    }

    fn get(&self, key: &str) -> Option<&Value> {
        let key = Key::Str(key.to_string());
        self.entries
            .iter()
            .find(|(existing, _)| *existing == key)
            .map(|(_, value)| value)
    }

    fn get_mut(&mut self, key: &str) -> Option<&mut Value> {
        let key = Key::Str(key.to_string());
        self.entries
            .iter_mut()
            .find(|(existing, _)| *existing == key)
            .map(|(_, value)| value)
    }

    /// As `json_encode()` writes it: a list when its keys are 0, 1, 2… in order.
    fn into_value(self) -> Value {
        let is_list = self
            .entries
            .iter()
            .enumerate()
            .all(|(index, (key, _))| *key == Key::Int(index as i64));
        if is_list {
            Value::Array(self.entries.into_iter().map(|(_, value)| value).collect())
        } else {
            Value::Object(
                self.entries
                    .into_iter()
                    .map(|(key, value)| {
                        let key = match key {
                            Key::Int(int) => int.to_string(),
                            Key::Str(text) => text,
                        };
                        (key, value)
                    })
                    .collect::<Map<String, Value>>(),
            )
        }
    }
}

/// `getFormXML()`: the form's file, parsed.
fn form_xml(app_dir: &Path, module: &str, name: &str) -> Result<Document, Error> {
    let file: PathBuf = app_dir
        .join("controllers")
        .join(module)
        .join("forms")
        .join(format!("{name}.xml"));
    let text = std::fs::read_to_string(&file)
        .map_err(|_| Error::Model(format!("form xml {} missing", file.display())))?;
    Document::parse_keeping_blanks(&text)
        .map_err(|_| Error::Model(format!("form xml {} not valid", file.display())))
}

/// `getForm()`: the form `name` of `module` (`OPNsense/Firewall`), as `parseFormNode()`
/// builds it, its texts in `catalog`'s language.
pub fn form(app_dir: &Path, module: &str, name: &str, catalog: &Catalog) -> Result<Value, Error> {
    Ok(parse_form_node(&form_xml(app_dir, module, name)?.root, catalog).into_value())
}

/// The field properties every field has, `false` when not given.
const FIELD_DEFAULTS: [&str; 11] = [
    "advanced",
    "help",
    "hint",
    "style",
    "maxheight",
    "width",
    "allownew",
    "readonly",
    "type",
    "collapse",
    "static",
];

/// The field properties that, set on any field, set the form's own flag.
const FORM_FLAGS: [&str; 4] = ["advanced", "help", "collapse", "static"];

fn empty(value: &Value) -> bool {
    match value {
        Value::Bool(flag) => !flag,
        Value::String(text) => text.is_empty() || text == "0",
        Value::Null => true,
        _ => false,
    }
}

/// `parseFormNode()`: a root section and the `advanced` and `help` flags, then each child:
/// tabs (each its id, description and own parse, or its subtabs'), fields (a `header` field
/// starting a new section), translated texts, and anything else as its text.
fn parse_form_node(node: &Element, catalog: &Catalog) -> PhpArray {
    let description = |node: &Element| {
        Value::String(
            catalog
                .gettext(node.attr("description").unwrap_or(""))
                .to_string(),
        )
    };
    let mut result = PhpArray::default();
    result.set(
        "sections",
        serde_json::json!([{ "children": [], "type": false }]),
    );
    result.set("advanced", Value::Bool(false));
    result.set("help", Value::Bool(false));
    for child in node.elements() {
        match child.name.as_str() {
            "tab" => {
                if result.get("tabs").is_none() {
                    result.set("tabs", Value::Array(Vec::new()));
                }
                let mut tab = PhpArray::default();
                tab.set(
                    "tab_id",
                    Value::String(child.attr("id").unwrap_or("").to_string()),
                );
                tab.set("tab_descr", description(child));
                if child.child("subtab").is_some() {
                    let mut subtabs = Vec::new();
                    for subnode in child.elements().filter(|node| node.name == "subtab") {
                        let mut subtab = parse_form_node(subnode, catalog);
                        subtab.set("tab_id", attribute_object(subnode, "id"));
                        subtab.set("tab_descr", description(subnode));
                        subtabs.push(subtab.into_value());
                    }
                    tab.set("subtabs", Value::Array(subtabs));
                } else {
                    tab.merge(parse_form_node(child, catalog));
                }
                if let Some(Value::Array(tabs)) = result.get_mut("tabs") {
                    tabs.push(tab.into_value());
                }
            }
            // Only read inside a tab.
            "subtab" => {}
            "field" => add_field(&mut result, parse_form_node(child, catalog)),
            "help" | "hint" | "label" => {
                let text = child.text();
                let shown = if text.is_empty() {
                    String::new()
                } else {
                    catalog.gettext(&text).to_string()
                };
                result.set(&child.name, Value::String(shown));
            }
            "grid_view" => {}
            name => result.set(name, Value::String(child.text())),
        }
    }
    result
}

/// `json_encode()` of a `SimpleXMLElement` attribute, as a subtab's id is kept: an object
/// holding its text under `0`.
fn attribute_object(node: &Element, name: &str) -> Value {
    match node.attr(name) {
        Some(text) => serde_json::json!({ "0": text }),
        None => Value::Null,
    }
}

/// A parsed `<field>` with its defaults, into the form: a header starts a section, anything
/// else joins the last one. A field with `advanced`, `help`, `collapse` or `static` sets the
/// form's flag.
fn add_field(result: &mut PhpArray, mut field: PhpArray) {
    for name in FIELD_DEFAULTS {
        match field.get(name) {
            None => field.set(name, Value::Bool(false)),
            Some(value) if !empty(value) && FORM_FLAGS.contains(&name) => {
                result.set(name, Value::Bool(true))
            }
            Some(_) => {}
        }
    }
    let is_header = field.get("type") == Some(&Value::String("header".to_string()));
    let Some(Value::Array(sections)) = result.get_mut("sections") else {
        return;
    };
    if is_header {
        field.set("children", Value::Array(Vec::new()));
        sections.push(field.into_value());
    } else if let Some(Value::Object(last)) = sections.last_mut() {
        if let Some(Value::Array(children)) = last.get_mut("children") {
            children.push(field.into_value());
        }
    }
}

/// `getFormGrid()`: the form's fields as grid columns, ordered by their `grid_view`
/// `sequence` (fields without one last, in form order), after a hidden `uuid` column. A field
/// whose `grid_view` says `ignore` is left out. `root` cuts the column ids after that part of
/// the field id; without it a column id is the id's last part.
pub fn form_grid(
    app_dir: &Path,
    module: &str,
    name: &str,
    grid_id: Option<&str>,
    root: Option<&str>,
    catalog: &Catalog,
) -> Result<Value, Error> {
    let document = form_xml(app_dir, module, name)?;
    let mut columns: Vec<(String, Map<String, Value>)> = Vec::new();
    let mut index = 0;
    for field in document.root.elements().filter(|node| node.name == "field") {
        let id = field.child("id").map(Element::text).unwrap_or_default();
        if id.is_empty() || id == "0" {
            continue;
        }
        let Some((sequence, record)) = column(field, root, catalog) else {
            continue;
        };
        columns.push((format!("{:010}.{index:03}", php_int(&sequence)), record));
        index += 1;
    }
    let identifier = serde_json::json!({
        "column-id": "uuid", "label": catalog.gettext("ID"), "type": "string", "identifier": "true", "visible": "false"
    });
    let identifier = match identifier {
        Value::Object(map) => map,
        _ => Map::new(),
    };
    let first = format!("{:010}.{:03}", 0, 0);
    match columns.iter_mut().find(|(key, _)| *key == first) {
        Some(entry) => entry.1 = identifier,
        None => columns.push((first, identifier)),
    }
    // ksort(): the keys are numeric strings, compared as numbers.
    columns.sort_by(
        |(a, _), (b, _)| match (a.parse::<f64>(), b.parse::<f64>()) {
            (Ok(a), Ok(b)) => a.partial_cmp(&b).unwrap_or(Ordering::Equal),
            _ => a.cmp(b),
        },
    );
    let basename = grid_id.unwrap_or(name);
    Ok(serde_json::json!({
        "edit_dialog_id": format!("dialog_{basename}"),
        "fields": columns.into_iter().map(|(_, record)| Value::Object(record)).collect::<Vec<_>>(),
        "table_id": basename,
    }))
}

/// One field's column and its sequence, or `None` when its `grid_view` ignores it.
fn column(
    field: &Element,
    root: Option<&str>,
    catalog: &Catalog,
) -> Option<(String, Map<String, Value>)> {
    let mut record = Map::new();
    for (key, value) in [
        ("column-id", ""),
        ("label", ""),
        ("visible", "true"),
        ("sortable", "true"),
        ("identifier", "false"),
        ("type", "string"),
    ] {
        record.insert(key.into(), Value::String(value.into()));
    }
    for item in field.elements() {
        match item.name.as_str() {
            "label" => {
                let text = item.text();
                if !text.is_empty() {
                    record.insert(
                        "label".into(),
                        Value::String(catalog.gettext(&text).to_string()),
                    );
                }
            }
            "id" => {
                let id = item.text();
                let parts: Vec<&str> = id.split('.').collect();
                let column_id = match root.filter(|root| !root.is_empty()) {
                    // array_slice($parts, array_search($root, $parts) + 1), false + 1 being 1.
                    Some(root) => parts[parts
                        .iter()
                        .position(|part| *part == root)
                        .map_or(1, |at| at + 1)
                        .min(parts.len())..]
                        .join("."),
                    None => parts.last().copied().unwrap_or("").to_string(),
                };
                record.insert("column-id".into(), Value::String(column_id));
            }
            _ => {}
        }
    }
    let mut sequence = "9999999".to_string();
    if let Some(grid_view) = field.child("grid_view") {
        for item in grid_view.elements() {
            match item.name.as_str() {
                "ignore" if item.text() != "false" => return None,
                "sequence" => sequence = item.text(),
                "label" => {
                    let text = item.text();
                    let shown = if text.is_empty() {
                        String::new()
                    } else {
                        catalog.gettext(&text).to_string()
                    };
                    record.insert("label".into(), Value::String(shown));
                }
                name => {
                    record.insert(name.into(), Value::String(item.text()));
                }
            }
        }
    }
    Some((sequence, record))
}

/// PHP's `(int)` of a string, as `sprintf('%d')` reads it.
fn php_int(text: &str) -> i64 {
    let text = text.trim_start();
    let (sign, digits) = match text.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, text.strip_prefix('+').unwrap_or(text)),
    };
    let digits: String = digits.chars().take_while(char::is_ascii_digit).collect();
    digits.parse::<i64>().map_or(0, |value| sign * value)
}
