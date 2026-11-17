//! `FieldTypes/BooleanField.php`: `0` or `1`, `0` by default.

use super::{Context, FieldState, FieldType};
use crate::php::Pattern;
use crate::validation::Validator;

#[derive(Debug, Clone, Copy)]
pub(super) struct BooleanField;

impl FieldType for BooleanField {
    fn class(&self) -> &'static str {
        r"OPNsense\Base\FieldTypes\BooleanField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(*self)
    }

    fn initial_value(&self) -> &'static str {
        "0"
    }

    fn default_message(&self) -> &'static str {
        "Value should be a boolean (0,1)."
    }

    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        if state.value.is_empty() {
            return Vec::new();
        }
        vec![Validator::Regex {
            message: state.validation_message(ctx.catalog.gettext(self.default_message())),
            pattern: Pattern::new("/^[01]$/").expect("the pattern is valid"),
        }]
    }
}
