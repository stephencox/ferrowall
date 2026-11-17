//! `FieldTypes/EmailField.php`: `preg_match('/^[a-z0-9._%+-]+@[a-z0-9.-]+\.[a-z]{2,}$/i')`,
//! where `$` also matches before a final newline.

use std::sync::LazyLock;

use super::{Context, FieldState, FieldType};
use crate::validation::Validator;

static ADDRESS: LazyLock<regex::bytes::Regex> = LazyLock::new(|| {
    regex::bytes::Regex::new(r"(?i-u)^[a-z0-9._%+-]+@[a-z0-9.-]+\.[a-z]{2,}\n?\z")
        .expect("the pattern is valid")
});

#[derive(Debug, Clone, Copy)]
pub(super) struct EmailField;

impl FieldType for EmailField {
    fn class(&self) -> &'static str {
        r"OPNsense\Base\FieldTypes\EmailField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(*self)
    }

    fn default_message(&self) -> &'static str {
        "Email address is invalid."
    }

    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        if state.value.is_empty() {
            return Vec::new();
        }
        let valid = ADDRESS.is_match(state.value.as_bytes());
        vec![Validator::Callback {
            messages: if valid {
                Vec::new()
            } else {
                vec![state.validation_message(ctx.catalog.gettext(self.default_message()))]
            },
        }]
    }
}
