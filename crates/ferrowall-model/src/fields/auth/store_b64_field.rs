//! `FieldTypes/StoreB64Field.php`: text kept base64-encoded in the config (a user's SSH
//! keys) and shown decoded.

use super::super::text_field::TextField;
use super::super::{Context, FieldState, FieldType};
use crate::php;
use crate::validation::Validator;
use crate::{Error, OptionData};

#[derive(Debug, Clone, Default)]
pub(super) struct StoreB64Field(TextField);

impl FieldType for StoreB64Field {
    fn class(&self) -> &'static str {
        r"OPNsense\Auth\FieldTypes\StoreB64Field"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn configure(&mut self, setter: &str, data: &OptionData) -> Result<bool, Error> {
        self.0.configure_text(setter, data)
    }

    /// `__toString()`: the stored text decoded.
    fn display(&self, state: &FieldState) -> String {
        String::from_utf8_lossy(&php::base64_decode(&state.value)).into_owned()
    }

    /// The config's value as stored; a value given afterwards is encoded first.
    fn set_value(&self, state: &mut FieldState, value: &str) {
        if !state.loaded {
            state.store(value);
        } else if !php::empty(value) {
            state.store(&php::base64_encode(value.as_bytes()));
        } else {
            state.store("");
        }
    }

    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        self.0.text_validators(
            state,
            ctx.catalog.gettext(self.default_message()),
            ctx.catalog,
        )
    }
}
