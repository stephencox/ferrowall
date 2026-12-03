//! `FieldTypes/ApiKeyField.php`: a user's API keys, one `key|hashed secret|created|description`
//! line each. An older config's `<item><key/><secret/></item>` elements are read into lines.
//! The value is never shown; it only changes through `add()`, `del()` and
//! `setDescription()` (here [`api_keys`]).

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
        if let Some(first) = stored.first() {
            state.store(&loaded(first));
        }
    }

    /// Update only: an empty value leaves the keys as they are.
    fn set_value(&self, state: &mut FieldState, value: &str) {
        if !crate::php::empty(value) {
            state.store(value);
        }
    }
}

/// The value `setValue()` makes of the stored `<apikeys>`: its text, or an older config's
/// `<item><key/><secret/></item>` elements as lines.
pub fn loaded(stored: &Element) -> String {
    if stored.child("item").is_none() {
        return stored.text();
    }
    let text =
        |element: &Element, name: &str| element.child(name).map(Element::text).unwrap_or_default();
    stored
        .elements()
        .map(|item| format!("{}|{}", text(item, "key"), text(item, "secret")))
        .collect::<Vec<_>>()
        .join("\n")
}

/// `get()`, `all()`, `del()`, `setDescription()` and `add()`, over the field's value: one
/// `key|secret|created|descr` line per key (`created` and `descr` may be missing from a line
/// an older release wrote), rewritten whole by every change.
pub mod api_keys {
    /// One stored key.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Key {
        pub key: String,
        pub secret: String,
        pub created: String,
        pub descr: String,
    }

    /// `deserialize()`: the keys, by key (a later line replaces an earlier one where it
    /// stood); a line without a `|` is dropped.
    fn deserialize(value: &str) -> Vec<Key> {
        let mut keys: Vec<Key> = Vec::new();
        for line in value.split('\n').filter(|line| !crate::php::empty(line)) {
            let parts: Vec<&str> = line.splitn(4, '|').collect();
            if parts.len() < 2 {
                continue;
            }
            let part = |at: usize| parts.get(at).map_or(String::new(), |part| part.to_string());
            let key = Key {
                key: part(0),
                secret: part(1),
                created: part(2),
                descr: part(3),
            };
            match keys.iter_mut().find(|known| known.key == key.key) {
                Some(known) => *known = key,
                None => keys.push(key),
            }
        }
        keys
    }

    /// `serialize()`.
    fn serialize(keys: &[Key]) -> String {
        keys.iter()
            .map(|key| format!("{}|{}|{}|{}", key.key, key.secret, key.created, key.descr))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// `get($key)`.
    pub fn get(value: &str, key: &str) -> Option<Key> {
        deserialize(value)
            .into_iter()
            .find(|found| found.key == key)
    }

    /// `all()`: each key with its id (the key in base64).
    pub fn all(value: &str) -> Vec<(Key, String)> {
        deserialize(value)
            .into_iter()
            .map(|key| {
                let id = crate::php::base64_encode(key.key.as_bytes());
                (key, id)
            })
            .collect()
    }

    /// `del($key)`: the value without that key and `true`, or the value as it was and `false`.
    pub fn del(value: &str, key: &str) -> (String, bool) {
        let mut keys = deserialize(value);
        let before = keys.len();
        keys.retain(|found| found.key != key);
        if keys.len() == before {
            (value.to_string(), false)
        } else {
            (serialize(&keys), true)
        }
    }

    /// `setDescription($key, $value)`: the value with that key's description replaced and
    /// `true`, or the value as it was and `false`.
    pub fn set_description(value: &str, key: &str, descr: &str) -> (String, bool) {
        let mut keys = deserialize(value);
        match keys.iter_mut().find(|found| found.key == key) {
            Some(found) => {
                found.descr = descr.to_string();
                (serialize(&keys), true)
            }
            None => (value.to_string(), false),
        }
    }

    /// The value `add()` leaves: the new key with its hashed secret, made at `created`
    /// (`time()`), and no description.
    pub fn with(value: &str, key: &str, hashed: &str, created: &str) -> String {
        let mut keys = deserialize(value);
        let added = Key {
            key: key.to_string(),
            secret: hashed.to_string(),
            created: created.to_string(),
            descr: String::new(),
        };
        match keys.iter_mut().find(|found| found.key == key) {
            Some(found) => *found = added,
            None => keys.push(added),
        }
        serialize(&keys)
    }
}
