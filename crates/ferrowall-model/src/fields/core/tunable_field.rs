//! `Core/FieldTypes/TunableField.php`: the stored tunables, each completed from what the
//! system reports (`system sysctl gather`) and from OPNsense's own defaults (`system sysctl
//! defaults`), and every default that isn't stored listed as a static item under the md5 of
//! its name.
//!
//! PHP keeps both lists in static properties for the rest of the request; ferrowall asks
//! configd each time the model loads.

use serde_json::{Map, Value};

use super::super::{Context, Field, FieldType};
use crate::Error;

/// What the system reports and OPNsense's defaults, which every load asks.
pub(crate) const ACTIONS: [&str; 2] = ["system sysctl gather", "system sysctl defaults"];

#[derive(Debug, Clone, Default)]
pub(super) struct TunableField {
    /// `$static_entries`, by tunable, once loading has filled them in.
    statics: Vec<(String, Map<String, Value>)>,
}

/// A configd answer as `json_decode(..., true) ?? []`: an object, or nothing.
fn decode(answer: &str) -> Map<String, Value> {
    match serde_json::from_str(answer) {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    }
}

/// `(string)` of a decoded JSON value, as PHP casts what `setValue()` is given.
fn text(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::Bool(true)) => "1".into(),
        _ => String::new(),
    }
}

/// PHP's `empty()` of a decoded value.
fn is_empty(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null | Value::Bool(false)) => true,
        Some(Value::Bool(true)) => false,
        Some(Value::String(text)) => text.is_empty() || text == "0",
        Some(Value::Number(number)) => number.as_f64() == Some(0.0),
        Some(Value::Array(list)) => list.is_empty(),
        Some(Value::Object(map)) => map.is_empty(),
    }
}

fn field_text(item: &Field, name: &str) -> String {
    item.child(name).map(Field::display).unwrap_or_default()
}

fn set(item: &mut Field, name: &str, value: &str) {
    if let Some(field) = item.child_mut(name) {
        field.set_value(value);
    }
}

impl FieldType for TunableField {
    fn class(&self) -> &'static str {
        r"OPNsense\Core\FieldTypes\TunableField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn is_container(&self) -> bool {
        true
    }

    fn is_array(&self) -> bool {
        true
    }

    fn populate_actions(&self) -> Vec<&str> {
        ACTIONS.to_vec()
    }

    fn post_load_items(
        &mut self,
        items: &mut Vec<(String, Field)>,
        ctx: &Context,
    ) -> Result<(), Error> {
        let [gather, defaults] = ACTIONS;
        let current = decode(&ctx.backend.configd_run(gather).unwrap_or_default());
        let mut statics: Vec<(String, Map<String, Value>)> =
            decode(&ctx.backend.configd_run(defaults).unwrap_or_default())
                .into_iter()
                .map(|(key, item)| match item {
                    Value::Object(item) => (key, item),
                    _ => (key, Map::new()),
                })
                .collect();
        for (key, item) in &mut statics {
            if is_empty(current.get(key.as_str())) {
                continue;
            }
            // Fill these when found on the system but not preset in the defaults.
            for name in ["type", "value", "description"] {
                if item.get(name).is_none_or(Value::is_null) {
                    let found = current[key.as_str()].get(name).cloned();
                    item.insert(name.into(), found.unwrap_or(Value::Null));
                }
            }
        }
        for (_, item) in items.iter_mut().filter(|(_, item)| !item.state.is_virtual) {
            if field_text(item, "value") == "default" {
                // 'default' is deprecated: the model signals it with an empty value.
                set(item, "value", "");
            }
            let tunable = field_text(item, "tunable");
            if let Some(found) = current.get(&tunable) {
                if field_text(item, "type").is_empty() {
                    set(item, "type", &text(found.get("type")));
                }
                if field_text(item, "descr").is_empty() {
                    set(item, "descr", &text(found.get("description")));
                }
            }
            if let Some((_, preset)) = statics.iter_mut().find(|(key, _)| *key == tunable) {
                set(item, "default_value", &text(preset.get("default")));
                if field_text(item, "type").is_empty() {
                    set(item, "type", &text(preset.get("type")));
                }
                if field_text(item, "descr").is_empty() {
                    set(item, "descr", &text(preset.get("description")));
                }
                // A stored tunable is no longer listed as a static item.
                preset.insert("optional".into(), Value::Bool(true));
            }
        }
        self.statics = statics;
        Ok(())
    }

    fn static_children(&self) -> Vec<(String, Vec<(&'static str, String)>)> {
        self.statics
            .iter()
            .filter(|(_, item)| is_empty(item.get("optional")))
            .map(|(key, item)| {
                (
                    crate::php::md5(key),
                    vec![
                        ("tunable", key.clone()),
                        ("value", text(item.get("value"))),
                        ("default_value", text(item.get("default"))),
                        ("descr", text(item.get("description"))),
                        ("type", text(item.get("type"))),
                    ],
                )
            })
            .collect()
    }
}
