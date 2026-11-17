//! `FieldTypes/BaseListField.php`: a value chosen from a list of options, or several
//! joined by commas when `Multiple` is set. The option lists come from each subclass.

use serde_json::{json, Value};

use super::base_field::php_array;
use super::{setter_flag, setter_text, FieldState};
use crate::gettext::Catalog;
use crate::validation::Validator;
use crate::{php, OptionData};

/// One option: its label, or the whole entry when it carries more than a label (an
/// `optgroup`), with its keys in the order PHP builds them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Choice {
    Label(String),
    Entry(serde_json::Map<String, Value>),
}

impl Choice {
    fn label(&self) -> String {
        match self {
            Choice::Label(label) => label.clone(),
            Choice::Entry(entry) => match entry.get("value") {
                Some(Value::String(label)) => label.clone(),
                Some(other) => other.to_string(),
                None => String::new(),
            },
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
            "multiple" => self.multiple = setter_flag(data),
            "blankdesc" => self.blank_description = Some(setter_text(data).to_string()),
            _ => return false,
        }
        true
    }

    /// `getNodeOptions()`: a `None` entry unless the field is required or multiple, then
    /// every option with whether the value selects it (compared with PHP's `==`).
    pub(crate) fn node_options(
        &self,
        state: &FieldState,
        options: &[(String, Choice)],
        catalog: &Catalog,
    ) -> Value {
        let selected_values: Vec<&str> = state.value.split(',').collect();
        let mut entries = Vec::with_capacity(options.len() + 1);
        if !state.required && !self.multiple {
            let blank = self
                .blank_description
                .as_deref()
                .filter(|blank| !blank.is_empty() && *blank != "0")
                .unwrap_or_else(|| catalog.gettext("None"));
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
                Choice::Entry(entry) => Value::Object(entry.clone()),
            };
            entry["selected"] = json!(i32::from(selected));
            entries.push((key.clone(), entry));
        }
        php_array(entries)
    }

    /// An option's label, as `natcasesort()` and `getDescription()` read it.
    pub(crate) fn description_of(choice: &Choice) -> String {
        choice.label()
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
                    .map_or_else(|| item.to_string(), |(_, choice)| choice.label())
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

/// The `filters` setter of the fields that list other config sections: each key names a
/// property of an entry, each value a pattern it must match.
#[derive(Debug, Clone, Default)]
pub(crate) struct Filters(Vec<(String, crate::php::Pattern)>);

impl Filters {
    pub(crate) fn parse(data: &OptionData) -> Result<Filters, crate::Error> {
        let OptionData::Map(entries) = data else {
            return Ok(Filters::default());
        };
        entries
            .iter()
            .map(|(key, pattern)| {
                let pattern =
                    crate::php::Pattern::new(setter_text(pattern)).map_err(crate::Error::Model)?;
                Ok((key.clone(), pattern))
            })
            .collect::<Result<Vec<_>, _>>()
            .map(Filters)
    }

    /// Whether every filter matches what `property` gives for its key. `None` is a property
    /// the entry doesn't have; `missing` is what PHP matches then (`"0"`), or `None` to skip
    /// that filter.
    pub(crate) fn matches(
        &self,
        property: impl Fn(&str) -> Option<String>,
        missing: Option<&str>,
    ) -> bool {
        self.0.iter().all(|(key, pattern)| {
            match property(key).or_else(|| missing.map(String::from)) {
                Some(value) => pattern.first_match(&value).is_some(),
                None => true,
            }
        })
    }
}

/// `natcasesort()`: by label in natural order, ignoring case; equal labels keep their order.
pub(crate) fn natcasesort(options: &mut [(String, String)]) {
    options.sort_by(|(_, a), (_, b)| php::strnatcasecmp(a, b));
}

/// Options from `(key, label)` pairs, the last label winning for a repeated key, as PHP's
/// `$data[$key] = $label` does.
pub(crate) fn labels(pairs: impl IntoIterator<Item = (String, String)>) -> Vec<(String, String)> {
    let mut options: Vec<(String, String)> = Vec::new();
    for (key, label) in pairs {
        match options.iter_mut().find(|(existing, _)| *existing == key) {
            Some(entry) => entry.1 = label,
            None => options.push((key, label)),
        }
    }
    options
}

pub(crate) fn as_choices(options: Vec<(String, String)>) -> Vec<(String, Choice)> {
    options
        .into_iter()
        .map(|(key, label)| (key, Choice::Label(label)))
        .collect()
}

/// A list field whose options are worked out when loading ends: the shared settings, and
/// the options themselves.
#[derive(Debug, Clone, Default)]
pub(crate) struct Listed {
    pub(crate) list: BaseList,
    pub(crate) options: Vec<(String, Choice)>,
}

impl Listed {
    pub(crate) fn node_data(&self, state: &FieldState, catalog: &Catalog) -> Value {
        self.list.node_options(state, &self.options, catalog)
    }

    pub(crate) fn description(&self, state: &FieldState) -> String {
        BaseList::description(state, &self.options)
    }

    pub(crate) fn is_option(&self, item: &str) -> bool {
        self.options.iter().any(|(key, _)| key == item)
    }

    pub(crate) fn validators(&self, state: &FieldState, default_message: &str) -> Vec<Validator> {
        self.list
            .validators(state, default_message, |item| self.is_option(item))
    }
}
