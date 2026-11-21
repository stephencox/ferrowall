//! `Firewall/FieldTypes/AliasField.php`: the aliases, with the dynamic ones (interface
//! networks, captive portal zones, the static `bogons` and lockout tables) listed as static
//! items, and each alias's table size and counters (`filter diag table_size`) filled in.
//!
//! PHP skips the counters when the model is loaded lazily (`new Alias(true)`); every load
//! here is a full one.

use serde_json::{Map, Value};

use super::super::{Context, Field, FieldType};
use crate::firewall::dynamic_aliases;
use crate::Error;

/// An alias item's fields, which a dynamic alias's payload may set.
const FIELDS: &[&str] = &[
    "enabled",
    "name",
    "type",
    "path_expression",
    "proto",
    "interface",
    "counters",
    "updatefreq",
    "content",
    "password",
    "username",
    "authtype",
    "expire",
    "categories",
    "description",
];

/// The counters a table's statistics fill in, besides `current_items` and `last_updated`.
const COUNTERS: &[&str] = &[
    "eval_nomatch",
    "eval_match",
    "in_block_p",
    "in_block_b",
    "in_pass_p",
    "in_pass_b",
    "out_block_p",
    "out_block_b",
    "out_pass_p",
    "out_pass_b",
];

#[derive(Debug, Clone, Default)]
pub(super) struct AliasField {
    /// The dynamic aliases, with their counters, once loading has collected them.
    statics: Vec<(String, Vec<(&'static str, String)>)>,
}

/// `(string)` of a decoded JSON value.
fn text(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::Bool(true)) => "1".into(),
        _ => String::new(),
    }
}

/// The table's values for an alias with statistics: `current_items`, `last_updated` and
/// each counter.
fn counters(stats: &Map<String, Value>, name: &str) -> Option<Vec<(&'static str, String)>> {
    let table = stats.get(name).filter(|table| !is_empty(table))?;
    let mut values = vec![
        ("current_items", text(table.get("count"))),
        ("last_updated", text(table.get("updated"))),
    ];
    values.extend(
        COUNTERS
            .iter()
            .map(|counter| (*counter, text(table.get(*counter)))),
    );
    Some(values)
}

/// PHP's `empty()` of a decoded value.
fn is_empty(value: &Value) -> bool {
    match value {
        Value::Null | Value::Bool(false) => true,
        Value::String(text) => crate::php::empty(text),
        Value::Number(number) => number.as_f64() == Some(0.0),
        Value::Array(list) => list.is_empty(),
        Value::Object(map) => map.is_empty(),
        Value::Bool(true) => false,
    }
}

impl FieldType for AliasField {
    fn class(&self) -> &'static str {
        r"OPNsense\Firewall\FieldTypes\AliasField"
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

    fn post_load_items(
        &mut self,
        items: &mut Vec<(String, Field)>,
        ctx: &Context,
    ) -> Result<(), Error> {
        let answer = ctx
            .backend
            .configd_run("filter diag table_size")
            .unwrap_or_default();
        let stats = match serde_json::from_str::<Value>(&answer) {
            Ok(Value::Object(mut found)) => match found.shift_remove("details") {
                Some(Value::Object(details)) => details,
                _ => Map::new(),
            },
            _ => Map::new(),
        };
        for (_, item) in items.iter_mut().filter(|(_, item)| !item.state.is_virtual) {
            let name = item.child("name").map(Field::display).unwrap_or_default();
            if name.is_empty() {
                continue;
            }
            for (field, value) in counters(&stats, &name).unwrap_or_default() {
                if let Some(node) = item.child_mut(field) {
                    node.set_value(&value);
                }
            }
        }
        self.statics = dynamic_aliases::collect(ctx)
            .into_iter()
            .map(|(name, payload)| {
                let mut values: Vec<(&'static str, String)> = FIELDS
                    .iter()
                    .filter_map(|field| {
                        payload.get(*field).map(|value| (*field, text(Some(value))))
                    })
                    .collect();
                values.extend(counters(&stats, &name).unwrap_or_default());
                (name, values)
            })
            .collect();
        Ok(())
    }

    fn static_children(&self) -> Vec<(String, Vec<(&'static str, String)>)> {
        self.statics.clone()
    }
}
