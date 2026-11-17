//! `FieldTypes/DescriptionField.php`: one line of 1 to 255 bytes. PHP checks it with
//! `preg_match('/^(.){1,255}$/')`, which counts bytes and lets `$` match before a final
//! newline.

use std::sync::LazyLock;

use super::text_field::TextField;
use super::{Context, FieldState, FieldType};
use crate::validation::Validator;
use crate::{Error, OptionData};

static ONE_LINE: LazyLock<regex::bytes::Regex> = LazyLock::new(|| {
    regex::bytes::Regex::new(r"(?-u)^(.){1,255}\n?\z").expect("the pattern is valid")
});

#[derive(Debug, Clone)]
pub(super) struct DescriptionField(TextField);

impl Default for DescriptionField {
    fn default() -> DescriptionField {
        DescriptionField(TextField::allowing(true, false, false))
    }
}

impl FieldType for DescriptionField {
    fn class(&self) -> &'static str {
        r"OPNsense\Base\FieldTypes\DescriptionField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn configure(&mut self, setter: &str, data: &OptionData) -> Result<bool, Error> {
        self.0.configure_text(setter, data)
    }

    fn default_message(&self) -> &'static str {
        "Description should be a string between 1 and 255 characters."
    }

    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        let mut validators = self.0.text_validators(
            state,
            ctx.catalog.gettext(self.default_message()),
            ctx.catalog,
        );
        if !state.value.is_empty() {
            let fits = ONE_LINE.is_match(state.value.as_bytes());
            validators.push(Validator::Callback {
                messages: if fits {
                    Vec::new()
                } else {
                    vec![state.validation_message(ctx.catalog.gettext(self.default_message()))]
                },
            });
        }
        validators
    }
}
