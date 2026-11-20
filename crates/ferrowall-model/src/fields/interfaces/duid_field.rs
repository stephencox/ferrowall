//! `Interfaces/FieldTypes/DUIDField.php`: a DHCPv6 DUID, bytes as hex pairs separated by
//! colons, of a known type (LLT, EN, LL or UUID).

use serde_json::Value;

use super::super::text_field::TextField;
use super::super::{Context, FieldState, FieldType};
use crate::validation::Validator;
use crate::{php, Error, OptionData};

#[derive(Debug, Clone, Default)]
pub(super) struct DUIDField(TextField);

/// `hexdec()`: the hex digits of `text`, every other character ignored.
fn hexdec(text: &str) -> u128 {
    text.chars()
        .filter_map(|digit| digit.to_digit(16))
        .fold(0u128, |total, digit| {
            total.saturating_mul(16).saturating_add(u128::from(digit))
        })
}

/// `isValidDuid()`. A missing second or fourth group reads as 0, as PHP's null does.
pub(crate) fn is_valid_duid(duid: &str) -> bool {
    let values: Vec<&str> = duid.split(':').collect();
    let group = |index: usize| values.get(index).map_or(0, |value| hexdec(value));
    let (kind, second) = (group(1), group(3));
    let known = (kind == 1 && second == 1) || (kind == 3 && second == 1) || kind == 4 || kind == 2;
    // "accept these faulty DUIDs we accepted previously"
    let faulty = kind == 0 && second == 4;
    if !(known || faulty) || values.len() < 6 || values.len() > 254 {
        return false;
    }
    values
        .iter()
        .all(|value| php::ctype_xdigit(value) && hexdec(value) <= 255)
}

impl FieldType for DUIDField {
    fn class(&self) -> &'static str {
        r"OPNsense\Interfaces\FieldTypes\DUIDField"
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
        let mut validators = self.0.validators(state, ctx);
        let valid = state.value.is_empty() || state.value == "0" || is_valid_duid(&state.value);
        validators.push(Validator::Callback {
            messages: if valid {
                Vec::new()
            } else {
                vec![ctx
                    .catalog
                    .gettext("A valid DUID must be specified.")
                    .to_string()]
            },
        });
        validators
    }
}
