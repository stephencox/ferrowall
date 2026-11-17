//! `FieldTypes/CSVListField.php`: a list (`AsList` by default) whose whole value, or each
//! item with `MaskPerItem`, must match `Mask`.

use serde_json::Value;

use super::base_set_field::BaseSet;
use super::{setter_flag, setter_text, Context, FieldState, FieldType};
use crate::php::{self, Pattern};
use crate::validation::Validator;
use crate::{Error, OptionData};

#[derive(Debug, Clone)]
pub(super) struct CSVListField {
    set: BaseSet,
    mask: Option<Pattern>,
    mask_per_item: bool,
}

impl Default for CSVListField {
    fn default() -> CSVListField {
        CSVListField {
            set: BaseSet::new(true),
            mask: None,
            mask_per_item: false,
        }
    }
}

/// `preg_match()` and then `$matches[0] == $value`.
fn whole_match(pattern: &Pattern, value: &str) -> bool {
    pattern
        .first_match(value)
        .is_some_and(|matched| php::loose_eq(matched, value.as_bytes()))
}

impl FieldType for CSVListField {
    fn class(&self) -> &'static str {
        r"OPNsense\Base\FieldTypes\CSVListField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn configure(&mut self, setter: &str, data: &OptionData) -> Result<bool, Error> {
        match setter {
            "mask" => {
                self.mask = Some(Pattern::new(setter_text(data).trim()).map_err(Error::Model)?)
            }
            "maskperitem" => self.mask_per_item = setter_flag(data),
            _ => return Ok(self.set.configure(setter, data)),
        }
        Ok(true)
    }

    fn node_data(&self, state: &FieldState, _ctx: &Context) -> Value {
        self.set.node_data(state)
    }

    fn default_message(&self) -> &'static str {
        "List validation error."
    }

    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        let (Some(mask), false) = (&self.mask, state.value.is_empty()) else {
            return Vec::new();
        };
        let message = state.validation_message(ctx.catalog.gettext(self.default_message()));
        let messages = if self.mask_per_item {
            self.set
                .items(&state.value)
                .into_iter()
                .find(|item| !whole_match(mask, item))
                .map(|item| format!("\"{item}\" is invalid. {message}"))
                .into_iter()
                .collect()
        } else if whole_match(mask, &state.value) {
            Vec::new()
        } else {
            vec![message]
        };
        vec![Validator::Callback { messages }]
    }
}
