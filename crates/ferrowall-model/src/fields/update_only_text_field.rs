//! `FieldTypes/UpdateOnlyTextField.php`: a secret that is stored but never shown, and kept
//! when a form sends it back empty.

use super::text_field::TextField;
use super::{Context, FieldState, FieldType};
use crate::validation::Validator;
use crate::{Error, OptionData};

#[derive(Debug, Clone, Default)]
pub(super) struct UpdateOnlyTextField(TextField);

impl FieldType for UpdateOnlyTextField {
    fn class(&self) -> &'static str {
        r"OPNsense\Base\FieldTypes\UpdateOnlyTextField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn configure(&mut self, setter: &str, data: &OptionData) -> Result<bool, Error> {
        self.0.configure_text(setter, data)
    }

    fn set_value(&self, state: &mut FieldState, value: &str) {
        if !value.is_empty() {
            state.store(value);
        }
    }

    fn display(&self, _state: &FieldState) -> String {
        String::new()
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
