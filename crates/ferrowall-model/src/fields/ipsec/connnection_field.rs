//! `IPsec/FieldTypes/ConnnectionField.php` (PHP's spelling): the connections, each given
//! the traffic selectors of its enabled children (`local_ts`, `remote_ts`), deduplicated
//! and joined by commas. PHP collects the children once (a static) when the model first
//! loads, and sets the values after loading, so they count as changed.

use serde_json::Value;

use super::super::{Field, FieldType};

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct ConnnectionField {
    related: bool,
}

/// The selectors `key` of the enabled children of each connection, in order.
fn child_selectors(content: &Value, key: &str, connection: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let Some(Value::Object(children)) = content.pointer("/children/child") else {
        return found;
    };
    for child in children.values() {
        let text = |name: &str| child[name].as_str().unwrap_or_default().to_string();
        if crate::php::empty(&text("enabled")) || text("connection") != connection {
            continue;
        }
        // array_unique() keeps the first of each.
        let value = text(key);
        if !found.contains(&value) {
            found.push(value);
        }
    }
    found
}

impl FieldType for ConnnectionField {
    fn class(&self) -> &'static str {
        r"OPNsense\IPsec\FieldTypes\ConnnectionField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(*self)
    }

    fn is_container(&self) -> bool {
        true
    }

    fn is_array(&self) -> bool {
        true
    }

    fn relate_items_to_own_model(
        &mut self,
        items: &mut [(String, Field)],
        content: &Value,
    ) -> bool {
        if self.related {
            return false;
        }
        self.related = true;
        for (uuid, item) in items.iter_mut() {
            if item.state.is_virtual {
                continue;
            }
            for key in ["local_ts", "remote_ts"] {
                let selectors = child_selectors(content, key, uuid);
                if selectors.is_empty() {
                    continue;
                }
                if let Some(field) = item.child_mut(key) {
                    field.set_value(&selectors.join(","));
                }
            }
        }
        false
    }
}
