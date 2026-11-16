//! `FieldTypes/BaseListField.php`: a value chosen from a list of options, or several
//! joined by commas when `Multiple` is set. The option lists come from each subclass.

use serde_json::{json, Value};

use super::base_field::php_array;
use super::{setter_flag, setter_text, FieldState};
use crate::validation::Validator;
use crate::{php, OptionData};

/// One option: its label, or its label and option group (`OptionField` groups).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Choice {
    Label(String),
    Grouped { value: String, optgroup: String },
}

impl Choice {
    fn label(&self) -> &str {
        match self {
            Choice::Label(label) | Choice::Grouped { value: label, .. } => label,
        }
    }
}

/// The settings every list field shares.
#[derive(Debug, Clone, Default)]
pub(crate) struct BaseList {
    pub(crate) multiple: bool,
    blank_description: Option<String>,
}

impl BaseList {
    /// `setMultiple()` and `setBlankDesc()`.
    pub(crate) fn configure(&mut self, setter: &str, data: &OptionData) -> bool {
        match setter {
            "Multiple" => self.multiple = setter_flag(data),
            "BlankDesc" => self.blank_description = Some(setter_text(data).to_string()),
            _ => return false,
        }
        true
    }

    /// `getNodeOptions()`: a `None` entry unless the field is required or multiple, then
    /// every option with whether the value selects it (compared with PHP's `==`).
    pub(crate) fn node_options(&self, state: &FieldState, options: &[(String, Choice)]) -> Value {
        let selected_values: Vec<&str> = state.value.split(',').collect();
        let mut entries = Vec::with_capacity(options.len() + 1);
        if !state.required && !self.multiple {
            let blank = self
                .blank_description
                .as_deref()
                .filter(|blank| !blank.is_empty() && *blank != "0")
                .unwrap_or("None");
            entries.push((
                String::new(),
                json!({ "value": blank, "selected": i32::from(state.value.is_empty()) }),
            ));
        }
        for (key, choice) in options {
            let selected = selected_values
                .iter()
                .any(|value| php::loose_eq(key.as_bytes(), value.as_bytes()));
            let mut entry = match choice {
                Choice::Label(label) => json!({ "value": label }),
                Choice::Grouped { value, optgroup } => {
                    json!({ "value": value, "optgroup": optgroup })
                }
            };
            entry["selected"] = json!(i32::from(selected));
            entries.push((key.clone(), entry));
        }
        php_array(entries)
    }

    /// `getDescription()`: the labels of the selected values, or the values themselves when
    /// they aren't options.
    pub(crate) fn description(state: &FieldState, options: &[(String, Choice)]) -> String {
        state
            .value
            .split(',')
            .filter(|item| !item.is_empty())
            .map(|item| {
                options
                    .iter()
                    .find(|(key, _)| key == item)
                    .map_or(item, |(_, choice)| choice.label())
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// `BaseListField::getValidators()`: every value must be an option.
    pub(crate) fn validators(
        &self,
        state: &FieldState,
        default_message: &str,
        is_option: impl Fn(&str) -> bool,
    ) -> Vec<Validator> {
        if state.value.is_empty() {
            return Vec::new();
        }
        let messages = if self.multiple {
            state
                .value
                .split(',')
                .filter(|item| !is_option(item))
                .map(|item| list_message(state, default_message, item))
                .collect()
        } else if is_option(&state.value) {
            Vec::new()
        } else {
            vec![state.validation_message(default_message)]
        };
        vec![Validator::Callback { messages }]
    }
}

/// `getValidationMessage($item)`: a single `%s` is filled with the item.
fn list_message(state: &FieldState, default_message: &str, item: &str) -> String {
    let message = state.message.as_deref().unwrap_or(default_message);
    if message.matches("%s").count() == 1 {
        message.replacen("%s", item, 1)
    } else {
        message.to_string()
    }
}

/// `Option [%s] not in list.`, the message every list field defaults to.
pub(crate) const NOT_IN_LIST: &str = "Option [%s] not in list.";
