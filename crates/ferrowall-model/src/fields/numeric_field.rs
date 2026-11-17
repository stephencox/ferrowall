//! `FieldTypes/NumericField.php`: a number within `[MinimumValue, MaximumValue]`, by
//! default ±99999999999999.

use super::{setter_text, Context, FieldState, FieldType};
use crate::php;
use crate::validation::Validator;
use crate::{Error, OptionData};

#[derive(Debug, Clone)]
pub(super) struct NumericField {
    minimum: String,
    maximum: String,
}

impl Default for NumericField {
    fn default() -> NumericField {
        NumericField {
            minimum: "-99999999999999.0".into(),
            maximum: "99999999999999.0".into(),
        }
    }
}

impl FieldType for NumericField {
    fn class(&self) -> &'static str {
        r"OPNsense\Base\FieldTypes\NumericField"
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
        "Invalid numeric value."
    }

    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        if state.value.is_empty() {
            return Vec::new();
        }
        let message = state.validation_message(ctx.catalog.gettext(self.default_message()));
        vec![
            Validator::MinMax {
                message: message.clone(),
                min: self.minimum.clone(),
                max: self.maximum.clone(),
            },
            Validator::Numericality { message },
        ]
    }
}
