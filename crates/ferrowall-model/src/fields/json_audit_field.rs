//! `FieldTypes/JsonAuditField.php`: who created and last changed an item, and when, with a
//! note of the user's own, kept as a `JsonField` (JSON, base64-encoded).
//!
//! Only the note is ever taken from input (`setNodes()` must give it structured input, an
//! array); the controller writes the rest through `update()`. A volatile one holding the
//! legacy `<created>` and `<updated>` elements of its item moves them, when it loads, into
//! every `JsonAuditField` of the same item, itself included.

use serde_json::{Map, Value};

use super::json_field::JsonField;
use super::{Context, FieldState, FieldType};
use crate::php;
use crate::validation::Validator;
use crate::Element;

/// `JsonField::$maxsize`.
const MAX_SIZE: usize = 1024 * 1024;

#[derive(Debug, Clone, Copy)]
pub(super) struct JsonAuditField;

/// `self::SCHEMA`.
fn schema() -> Map<String, Value> {
    let entry = || {
        let mut entry = Map::new();
        for key in ["username", "time", "description"] {
            entry.insert(key.into(), Value::String(String::new()));
        }
        Value::Object(entry)
    };
    let mut note = Map::new();
    note.insert("note".into(), Value::String(String::new()));
    let mut schema = Map::new();
    schema.insert("created".into(), entry());
    schema.insert("updated".into(), entry());
    schema.insert("userdata".into(), Value::Object(note));
    schema
}

/// `JsonField::deserialize()`: the decoded value, or nothing when it is empty or no JSON
/// object.
fn deserialize(value: &str) -> Map<String, Value> {
    if value.is_empty() {
        return Map::new();
    }
    match serde_json::from_slice(&php::base64_decode(value)) {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    }
}

/// `array_replace_recursive()`: `replacement`'s values over `base`'s, arrays merged key by
/// key, new keys after the old.
fn replace_recursive(
    mut base: Map<String, Value>,
    replacement: Map<String, Value>,
) -> Map<String, Value> {
    for (key, value) in replacement {
        match (base.get_mut(&key), value) {
            (Some(Value::Object(old)), Value::Object(new)) => {
                let merged = replace_recursive(std::mem::take(old), new);
                *old = merged;
            }
            (_, value) => {
                base.insert(key, value);
            }
        }
    }
    base
}

/// `serialize()`: the JSON, base64-encoded, or nothing when it is longer than `$maxsize`.
fn serialized(metadata: &Map<String, Value>) -> Option<String> {
    let json = crate::json::encode(&Value::Object(metadata.clone()), false);
    (json.len() <= MAX_SIZE).then(|| php::base64_encode(json.as_bytes()))
}

/// `empty()` of a decoded JSON value.
fn php_empty(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::Bool(flag) => !flag,
        Value::Number(number) => number.as_f64() == Some(0.0),
        Value::String(text) => text.is_empty() || text == "0",
        Value::Array(items) => items.is_empty(),
        Value::Object(map) => map.is_empty(),
    }
}

impl FieldType for JsonAuditField {
    fn class(&self) -> &'static str {
        r"OPNsense\Base\FieldTypes\JsonAuditField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(*self)
    }

    fn default_message(&self) -> &'static str {
        JsonField.default_message()
    }

    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        JsonField.validators(state, ctx)
    }

    /// A plain value is never taken: only the stored XML and structured input set it.
    fn set_value(&self, _state: &mut FieldState, _value: &str) {}

    /// The value as stored, or, for a volatile one, the legacy audit data of its item.
    fn load_in(&self, state: &mut FieldState, stored: &[&Element], item: &Element) {
        if !state.is_volatile {
            if let Some(first) = stored.first() {
                state.store(&first.text());
            }
            return;
        }
        let mut metadata = Map::new();
        for container in ["updated", "created"] {
            let mut set = Map::new();
            if let Some(element) = item.child(container) {
                for property in ["username", "time", "description"] {
                    if let Some(found) = element.child(property) {
                        set.insert(property.into(), Value::String(found.text()));
                    }
                }
            }
            if !set.is_empty() {
                metadata.insert(container.into(), Value::Object(set));
            }
        }
        if let Some(value) = (!metadata.is_empty())
            .then(|| serialized(&metadata))
            .flatten()
        {
            state.class_assigns.push(value);
        }
    }

    /// `serialize()` from a sibling's load.
    fn assign(&self, state: &mut FieldState, value: &str) {
        state.store(value);
    }

    fn is_structured(&self) -> bool {
        true
    }

    /// `setValue()` of an array: only a note in `userdata` is taken.
    fn set_structured(&self, state: &mut FieldState, input: &Value) {
        let Some(note) = input
            .get("userdata")
            .and_then(Value::as_object)
            .and_then(|userdata| userdata.get("note"))
        else {
            return;
        };
        let mut metadata = replace_recursive(schema(), deserialize(&state.value));
        let mut userdata = Map::new();
        userdata.insert(
            "note".into(),
            Value::String(super::base_field::php_string(note)),
        );
        metadata = replace_recursive(metadata, {
            let mut wrapper = Map::new();
            wrapper.insert("userdata".into(), Value::Object(userdata));
            wrapper
        });
        if let Some(value) = serialized(&metadata) {
            state.store(&value);
        }
    }

    /// The whole structure, every time, with each recorded time also as a date
    /// (`%time`, `Y-m-d H:i:s` in the box's time zone).
    fn node_data(&self, state: &FieldState, ctx: &Context) -> Value {
        let mut data = replace_recursive(schema(), deserialize(&state.value));
        let zone = crate::legacy_config::timezone(ctx.document);
        for kind in ["created", "updated"] {
            let Some(Value::Object(entry)) = data.get_mut(kind) else {
                continue;
            };
            let Some(time) = entry.get("time").filter(|time| !php_empty(time)) else {
                continue;
            };
            let seconds = match time {
                Value::String(text) => php::intval(text),
                Value::Number(number) => php::intval(&number.to_string()),
                _ => 1,
            };
            let date = jiff::Timestamp::from_second(seconds)
                .map(|at| {
                    at.to_zoned(zone.clone())
                        .strftime("%Y-%m-%d %H:%M:%S")
                        .to_string()
                })
                .unwrap_or_default();
            entry.insert("%time".into(), Value::String(date));
        }
        Value::Object(data)
    }
}

/// `update($username, $description)`: the change recorded as made by `username` at `time`
/// (`microtime(true)`), and as the creation too when none is recorded yet; nothing stored
/// when the JSON would pass the field's size.
pub(crate) fn update(state: &mut FieldState, username: &str, description: &str, time: f64) {
    let mut metadata = replace_recursive(schema(), deserialize(&state.value));
    let mut entry = Map::new();
    entry.insert("username".into(), Value::String(username.into()));
    entry.insert("time".into(), Value::String(format!("{time:.2}")));
    entry.insert("description".into(), Value::String(description.into()));
    let created = metadata
        .get("created")
        .and_then(|created| created.get("time"))
        .is_some_and(|time| !php_empty(time));
    if !created {
        metadata.insert("created".into(), Value::Object(entry.clone()));
    }
    metadata.insert("updated".into(), Value::Object(entry));
    if let Some(value) = serialized(&metadata) {
        state.store(&value);
    }
}
