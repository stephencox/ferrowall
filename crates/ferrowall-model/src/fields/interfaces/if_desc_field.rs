//! `Interfaces/FieldTypes/IfDescField.php`: an interface's description, which reads as its
//! key in capitals when empty. The key is the item's (`interface.<key>.descr`); a uuid key,
//! the template's, gives no hint.

use serde_json::Value;

use super::super::description_field::DescriptionField;
use super::super::{Context, FieldState, FieldType};
use crate::validation::Validator;
use crate::{Error, OptionData};

#[derive(Debug, Clone, Default)]
pub(super) struct IfDescField(DescriptionField);

impl FieldType for IfDescField {
    fn class(&self) -> &'static str {
        r"OPNsense\Interfaces\FieldTypes\IfDescField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn configure(&mut self, setter: &str, data: &OptionData) -> Result<bool, Error> {
        self.0.configure(setter, data)
    }

    fn node_data(&self, state: &FieldState, ctx: &Context) -> Value {
        self.0.node_data(state, ctx)
    }

    fn description(&self, state: &FieldState, _ctx: &Context) -> String {
        if !state.value.is_empty() {
            return state.value.clone();
        }
        let mut parts = state.reference.rsplit('.');
        let key = parts.nth(1).unwrap_or_default();
        if key.len() > 30 {
            String::new()
        } else {
            key.to_ascii_uppercase()
        }
    }

    fn default_message(&self) -> &'static str {
        self.0.default_message()
    }

    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        self.0.validators(state, ctx)
    }
}
