//! `IPsec/FieldTypes/VTIField.php`: the virtual tunnel interfaces, with the legacy tunnels'
//! (`ipsec list legacy_vti`) as static items keyed `ipsec<reqid>`. Every item's `origin` is
//! `legacy` for those, `vti` for the stored ones, set after loading.

use serde_json::Value;

use super::super::{Context, Field, FieldType};
use crate::Error;

/// The fields a legacy VTI's record can fill, as the template has them.
const FIELDS: [&str; 11] = [
    "enabled",
    "reqid",
    "local",
    "remote",
    "tunnel_local",
    "tunnel_remote",
    "tunnel_local2",
    "tunnel_remote2",
    "skip_fw",
    "origin",
    "description",
];

#[derive(Debug, Clone, Default)]
pub(super) struct VTIField {
    statics: Vec<(String, Vec<(&'static str, String)>)>,
}

/// A JSON value as PHP's `(string)` gives it.
fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        Value::Bool(true) => "1".to_string(),
        _ => String::new(),
    }
}

/// `getStaticChildren()`: each legacy VTI configd lists, enabled.
fn legacy_vtis(ctx: &Context) -> Vec<(String, Vec<(&'static str, String)>)> {
    let answer = ctx
        .backend
        .configd_run("ipsec list legacy_vti")
        .unwrap_or_default();
    let Ok(Value::Array(vtis)) = serde_json::from_str::<Value>(&answer) else {
        return Vec::new();
    };
    let mut result: Vec<(String, Vec<(&'static str, String)>)> = Vec::new();
    for vti in vtis {
        let Value::Object(mut record) = vti else {
            continue;
        };
        record.insert("enabled".into(), Value::String("1".into()));
        let key = format!("ipsec{}", text(record.get("reqid").unwrap_or(&Value::Null)));
        let values = FIELDS
            .iter()
            .filter_map(|field| record.get(*field).map(|value| (*field, text(value))))
            .collect();
        // $result[$key] = $vti: a repeated reqid replaces the earlier one in its place.
        match result.iter_mut().find(|(existing, _)| *existing == key) {
            Some(entry) => entry.1 = values,
            None => result.push((key, values)),
        }
    }
    result
}

impl FieldType for VTIField {
    fn class(&self) -> &'static str {
        r"OPNsense\IPsec\FieldTypes\VTIField"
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
        _items: &mut Vec<(String, Field)>,
        ctx: &Context,
    ) -> Result<(), Error> {
        self.statics = legacy_vtis(ctx);
        Ok(())
    }

    fn static_children(&self) -> Vec<(String, Vec<(&'static str, String)>)> {
        self.statics.clone()
    }

    fn after_static_children(&self, items: &mut [(String, Field)]) {
        super::set_origins(items, "ipsec", "legacy", "vti");
    }
}
