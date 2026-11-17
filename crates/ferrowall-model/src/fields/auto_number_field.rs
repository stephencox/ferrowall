//! `FieldTypes/AutoNumberField.php`: an integer that a new array item gets as the lowest
//! number from `MinimumValue` up that no other item uses.

use super::{setter_text, Context, FieldState, FieldType};
use crate::php::{self, Number};
use crate::validation::Validator;
use crate::{Error, OptionData};

#[derive(Debug, Clone)]
pub(super) struct AutoNumberField {
    minimum: String,
    maximum: String,
}

impl Default for AutoNumberField {
    fn default() -> AutoNumberField {
        AutoNumberField {
            minimum: "1".into(),
            maximum: (i64::MAX - 1).to_string(),
        }
    }
}

impl FieldType for AutoNumberField {
    fn class(&self) -> &'static str {
        r"OPNsense\Base\FieldTypes\AutoNumberField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn configure(&mut self, setter: &str, data: &OptionData) -> Result<bool, Error> {
        let bound = match setter {
            "minimumvalue" => &mut self.minimum,
            "maximumvalue" => &mut self.maximum,
            _ => return Ok(false),
        };
        if php::is_numeric(setter_text(data)) {
            *bound = setter_text(data).to_string();
        }
        Ok(true)
    }

    fn default_message(&self) -> &'static str {
        "Invalid integer value."
    }

    /// `in_array($newId, $allIds)` compares an int with each string under `==`.
    fn apply_default(&self, state: &mut FieldState, siblings: &[String]) {
        let minimum = php::intval(&self.minimum);
        let maximum = php::intval(&self.maximum).saturating_add(1);
        let taken = |id: i64| {
            siblings
                .iter()
                .any(|sibling| match php::numeric_value(sibling) {
                    Some(number) => {
                        number.partial_cmp(&Number::Int(id)) == Some(std::cmp::Ordering::Equal)
                    }
                    None => *sibling == id.to_string(),
                })
        };
        let mut id = minimum;
        while id <= maximum && taken(id) {
            id += 1;
        }
        state.value = id.to_string();
    }

    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        if state.value.is_empty() {
            return Vec::new();
        }
        let message = state.validation_message(ctx.catalog.gettext(self.default_message()));
        vec![
            Validator::Integer {
                message: message.clone(),
            },
            Validator::MinMax {
                message,
                min: self.minimum.clone(),
                max: self.maximum.clone(),
            },
        ]
    }
}
