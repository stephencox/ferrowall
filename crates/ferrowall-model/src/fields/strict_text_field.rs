//! `FieldTypes/StrictTextField.php`: a `TextField` without spaces, newlines or control
//! characters.

use super::text_field::TextField;
use super::{Context, FieldState, FieldType};
use crate::validation::Validator;
use crate::{Error, OptionData};

#[derive(Debug, Clone)]
pub(super) struct StrictTextField(TextField);

impl Default for StrictTextField {
    fn default() -> StrictTextField {
        StrictTextField(TextField::allowing(false, false, false))
    }
}

impl FieldType for StrictTextField {
    fn class(&self) -> &'static str {
        r"OPNsense\Base\FieldTypes\StrictTextField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn configure(&mut self, setter: &str, data: &OptionData) -> Result<bool, Error> {
        self.0.configure_text(setter, data)
    }

    fn default_message(&self) -> &'static str {
        "Text does not validate."
    }

    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        self.0.text_validators(
            state,
            ctx.catalog.gettext(self.default_message()),
            ctx.catalog,
        )
    }
}
