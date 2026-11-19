//! `FieldTypes/ApiKeyField.php`: a user's API keys, one `key|hashed secret` line each. An
//! older config's `<item><key/><secret/></item>` elements are read into lines. The value is
//! never shown; it only changes through `add()` and `del()` (here [`api_keys`]).

use super::super::{FieldState, FieldType};
use crate::Element;

#[derive(Debug, Clone)]
pub(super) struct ApiKeyField;

impl FieldType for ApiKeyField {
    fn class(&self) -> &'static str {
        r"OPNsense\Auth\FieldTypes\ApiKeyField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn display(&self, _state: &FieldState) -> String {
        String::new()
    }

    fn load(&self, state: &mut FieldState, stored: &[&Element]) {
        let Some(first) = stored.first() else {
            return;
        };
        if first.child("item").is_some() {
            let text = |element: &Element, name: &str| {
                element.child(name).map(Element::text).unwrap_or_default()
            };
            let lines: Vec<String> = first
                .elements()
                .map(|item| format!("{}|{}", text(item, "key"), text(item, "secret")))
                .collect();
            state.store(&lines.join("\n"));
        } else {
            state.store(&first.text());
        }
    }

    /// Update only: an empty value leaves the keys as they are.
    fn set_value(&self, state: &mut FieldState, value: &str) {
        if !crate::php::empty(value) {
            state.store(value);
        }
    }
}

/// `get()`, `all()`, `del()` and the line `add()` appends, over the field's value.
pub mod api_keys {
    fn lines(value: &str) -> impl Iterator<Item = &str> {
        value.split('\n').filter(|line| !crate::php::empty(line))
    }

    /// `get($key)`: the key and its hashed secret.
    pub fn get(value: &str, key: &str) -> Option<(String, String)> {
        lines(value).find_map(|line| {
            let parts: Vec<&str> = line.split('|').collect();
            (parts.len() == 2 && parts[0] == key)
                .then(|| (parts[0].to_string(), parts[1].to_string()))
        })
    }

    /// `all()`: each key with its id (the key in base64).
    pub fn all(value: &str) -> Vec<(String, String)> {
        lines(value)
            .filter_map(|line| {
                let parts: Vec<&str> = line.split('|').collect();
                (parts.len() == 2).then(|| {
                    (
                        parts[0].to_string(),
                        crate::php::base64_encode(parts[0].as_bytes()),
                    )
                })
            })
            .collect()
    }

    /// `del($key)`: the value without that key's lines (each kept line ends in a newline, as
    /// PHP rebuilds it), and whether one was found.
    pub fn del(value: &str, key: &str) -> (String, bool) {
        let prefix = format!("{key}|");
        let mut found = false;
        let mut kept = String::new();
        for line in lines(value) {
            if line.starts_with(&prefix) {
                found = true;
            } else {
                kept.push_str(line);
                kept.push('\n');
            }
        }
        (kept, found)
    }

    /// The value with `key|hashed` appended, as `add()` joins it.
    pub fn with(value: &str, key: &str, hashed: &str) -> String {
        let mut all: Vec<String> = lines(value).map(String::from).collect();
        all.push(format!("{key}|{hashed}"));
        all.join("\n")
    }
}
