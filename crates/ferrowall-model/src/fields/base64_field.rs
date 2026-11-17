//! `FieldTypes/Base64Field.php`: text that must be canonical base64. PHP decodes it
//! strictly and encodes it again; the result must equal the value without its newlines.

use super::text_field::TextField;
use super::{Context, FieldState, FieldType};
use crate::php;
use crate::validation::Validator;
use crate::{Error, OptionData};

#[derive(Debug, Clone, Default)]
pub(super) struct Base64Field(TextField);

impl FieldType for Base64Field {
    fn class(&self) -> &'static str {
        r"OPNsense\Base\FieldTypes\Base64Field"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn configure(&mut self, setter: &str, data: &OptionData) -> Result<bool, Error> {
        self.0.configure_text(setter, data)
    }

    fn default_message(&self) -> &'static str {
        "Invalid Base64-encoded string."
    }

    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        let mut validators = self.0.text_validators(
            state,
            ctx.catalog.gettext(self.default_message()),
            ctx.catalog,
        );
        if !state.value.is_empty() {
            // base64_encode(false) is "", so a failed decode never matches.
            let encoded = php::base64_decode_strict(&state.value)
                .map(|bytes| php::base64_encode(&bytes))
                .unwrap_or_default();
            let canonical = encoded == state.value.replace('\n', "");
            validators.push(Validator::Callback {
                messages: if canonical {
                    Vec::new()
                } else {
                    vec![state.validation_message(ctx.catalog.gettext(self.default_message()))]
                },
            });
        }
        validators
    }
}
