//! `FieldTypes/JsonField.php`: JSON stored base64-encoded. The value is decoded leniently
//! (`base64_decode()` without strict) and must then pass `json_validate()`.

use super::{Context, FieldState, FieldType};
use crate::php;
use crate::validation::Validator;

#[derive(Debug, Clone, Copy)]
pub(super) struct JsonField;

impl FieldType for JsonField {
    fn class(&self) -> &'static str {
        r"OPNsense\Base\FieldTypes\JsonField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(*self)
    }

    fn default_message(&self) -> &'static str {
        "Invalid JSON type."
    }

    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        if state.value.is_empty() {
            return Vec::new();
        }
        let json = php::base64_decode(&state.value);
        let valid = serde_json::from_slice::<serde_json::Value>(&json).is_ok();
        vec![Validator::Callback {
            messages: if valid {
                Vec::new()
            } else {
                vec![state.validation_message(ctx.catalog.gettext(self.default_message()))]
            },
        }]
    }
}
