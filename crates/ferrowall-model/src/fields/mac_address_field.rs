//! `FieldTypes/MacAddressField.php`: MAC addresses as `filter_var(FILTER_VALIDATE_MAC)`
//! accepts them.

use serde_json::Value;

use super::base_set_field::BaseSet;
use super::hostname_field::php_trim;
use super::{Context, FieldState, FieldType};
use crate::php;
use crate::validation::Validator;
use crate::{Error, OptionData};

#[derive(Debug, Clone)]
pub(super) struct MacAddressField(BaseSet);

impl Default for MacAddressField {
    fn default() -> MacAddressField {
        MacAddressField(BaseSet::new(false))
    }
}

impl FieldType for MacAddressField {
    fn class(&self) -> &'static str {
        r"OPNsense\Base\FieldTypes\MacAddressField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn configure(&mut self, setter: &str, data: &OptionData) -> Result<bool, Error> {
        Ok(self.0.configure(setter, data))
    }

    fn set_value(&self, state: &mut FieldState, value: &str) {
        state.store(php_trim(value));
    }

    fn node_data(&self, state: &FieldState, _ctx: &Context) -> Value {
        self.0.node_data(state)
    }

    fn default_message(&self) -> &'static str {
        "Invalid MAC address."
    }

    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        if state.value.is_empty() {
            return Vec::new();
        }
        let valid = self.0.items(&state.value).into_iter().all(php::filter_mac);
        vec![Validator::Callback {
            messages: if valid {
                Vec::new()
            } else {
                vec![state.validation_message(ctx.catalog.gettext(self.default_message()))]
            },
        }]
    }
}
