//! `FieldTypes/IntegerField.php`: a whole number within `[MinimumValue, MaximumValue]`,
//! by default the range of a PHP int.

use super::{setter_text, Context, FieldState, FieldType};
use crate::php;
use crate::validation::Validator;
use crate::{Error, OptionData};

#[derive(Debug, Clone)]
pub(super) struct IntegerField {
    minimum: String,
    maximum: String,
}

impl Default for IntegerField {
    fn default() -> IntegerField {
        IntegerField {
            minimum: i64::MIN.to_string(),
            maximum: i64::MAX.to_string(),
        }
    }
}

impl FieldType for IntegerField {
    fn class(&self) -> &'static str {
        r"OPNsense\Base\FieldTypes\IntegerField"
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

    fn bounds(&self) -> Option<(String, String)> {
        Some((self.minimum.clone(), self.maximum.clone()))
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
            Validator::Integer { message },
        ]
    }
}
