//! `Interfaces/FieldTypes/VipNetworkField.php`: a virtual IP's `subnet` and `subnet_bits`,
//! checked together as one network. `subnet_bits` leaves the check to `subnet` when that
//! changed too, so the message shows once.

use serde_json::Value;

use super::super::text_field::TextField;
use super::super::{Context, Field, FieldState, FieldType};
use crate::validation::Validator;
use crate::{php, Error, OptionData};

#[derive(Debug, Clone, Default)]
pub(super) struct VipNetworkField(TextField);

impl FieldType for VipNetworkField {
    fn class(&self) -> &'static str {
        r"OPNsense\Interfaces\FieldTypes\VipNetworkField"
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

    fn default_message(&self) -> &'static str {
        self.0.default_message()
    }

    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        self.0.validators(state, ctx)
    }

    fn parent_validators(
        &self,
        state: &FieldState,
        ctx: &Context,
        parent: &Field,
    ) -> Vec<Validator> {
        let subnet = parent.child("subnet");
        if state.tag == "subnet_bits" && subnet.is_some_and(Field::is_changed) {
            return Vec::new();
        }
        let address = subnet.map(Field::value).unwrap_or_default();
        let bits = parent
            .child("subnet_bits")
            .map(Field::value)
            .unwrap_or_default();
        let message = if address.is_empty() || !php::is_ip_address(address) {
            Some("A valid network address is required.")
        } else if bits.is_empty() || !php::is_subnet(&format!("{address}/{bits}")) {
            Some("A valid network subnet is required.")
        } else {
            None
        };
        vec![Validator::Callback {
            messages: message
                .map(|message| ctx.catalog.gettext(message).to_string())
                .into_iter()
                .collect(),
        }]
    }
}
