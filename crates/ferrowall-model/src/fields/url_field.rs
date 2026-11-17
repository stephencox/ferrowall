//! `FieldTypes/UrlField.php`: a URL as `filter_var(FILTER_VALIDATE_URL)` accepts it.

use super::{Context, FieldState, FieldType};
use crate::validation::Validator;

#[derive(Debug, Clone, Copy)]
pub(super) struct UrlField;

impl FieldType for UrlField {
    fn class(&self) -> &'static str {
        r"OPNsense\Base\FieldTypes\UrlField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(*self)
    }

    fn default_message(&self) -> &'static str {
        "Invalid URL."
    }

    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        if state.value.is_empty() {
            return Vec::new();
        }
        vec![Validator::Url {
            message: state.validation_message(ctx.catalog.gettext(self.default_message())),
        }]
    }
}
