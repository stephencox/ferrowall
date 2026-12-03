//! `FieldTypes/OptionField.php`: a list field whose options are written in the model
//! (`OptionValues`). An empty label shows the key, and a nested group gives its options
//! an `optgroup`.

use serde_json::Value;

use super::base_list_field::{BaseList, Choice, NOT_IN_LIST};
use super::{Context, FieldState, FieldType};
use crate::validation::Validator;
use crate::{Error, OptionData};

#[derive(Debug, Clone, Default)]
pub(super) struct OptionField {
    list: BaseList,
    options: Vec<(String, Choice)>,
}

impl FieldType for OptionField {
    fn class(&self) -> &'static str {
        r"OPNsense\Base\FieldTypes\OptionField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn configure(&mut self, setter: &str, data: &OptionData) -> Result<bool, Error> {
        if setter != "optionvalues" {
            return Ok(self.list.configure(setter, data));
        }
        if let OptionData::Map(entries) = data {
            self.options = entries
                .iter()
                .flat_map(|(key, value)| match value {
                    OptionData::Text(label) => {
                        let label = if label.is_empty() {
                            key.clone()
                        } else {
                            label.clone()
                        };
                        vec![(key.clone(), Choice::Label(label))]
                    }
                    OptionData::Map(group) => group
                        .iter()
                        .map(|(subkey, subvalue)| {
                            let label = match subvalue {
                                OptionData::Text(label) if !label.is_empty() => label.clone(),
                                _ => subkey.clone(),
                            };
                            let mut entry = serde_json::Map::new();
                            entry.insert("value".into(), Value::String(label));
                            entry.insert("optgroup".into(), Value::String(key.clone()));
                            (subkey.clone(), Choice::Entry(entry))
                        })
                        .collect(),
                })
                .collect();
        }
        Ok(true)
    }

    fn node_data(&self, state: &FieldState, ctx: &Context) -> Value {
        self.list.node_options(state, &self.options, ctx.catalog)
    }

    fn description(&self, state: &FieldState, _ctx: &Context) -> String {
        BaseList::description(state, &self.options)
    }

    fn default_message(&self) -> &'static str {
        NOT_IN_LIST
    }

    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        self.list
            .validators(state, ctx.catalog.gettext(self.default_message()), |item| {
                self.options.iter().any(|(key, _)| key == item)
            })
    }
}
