//! `IDS/FieldTypes/PolicyContentField.php`: the installed rules' metadata values, from
//! configd's `ids list rulemetadata` (`{property: [values]}`), each keyed
//! `<property>.<value>` and labelled by its value, in configd's order. With no rules
//! installed the list is empty and any content is refused. PHP keeps the list in a static
//! once it isn't empty; ferrowall asks configd each time a model loads.

use serde_json::Value;

use super::super::base_list_field::{as_choices, labels, Listed, NOT_IN_LIST};
use super::super::{Context, FieldState, FieldType, Scope};
use crate::validation::Validator;
use crate::{Error, OptionData};

#[derive(Debug, Clone, Default)]
pub(in crate::fields) struct PolicyContentField {
    listed: Listed,
}

impl FieldType for PolicyContentField {
    fn class(&self) -> &'static str {
        r"OPNsense\IDS\FieldTypes\PolicyContentField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn configure(&mut self, setter: &str, data: &OptionData) -> Result<bool, Error> {
        Ok(self.listed.list.configure(setter, data))
    }

    fn post_load(
        &mut self,
        _state: &mut FieldState,
        ctx: &Context,
        _scope: Scope,
    ) -> Result<(), Error> {
        let response = ctx.backend.configd_run("ids list rulemetadata")?;
        let mut pairs = Vec::new();
        if let Ok(Value::Object(data)) = serde_json::from_str::<Value>(&response) {
            for (property, values) in data {
                let values: Vec<Value> = match values {
                    Value::Array(values) => values,
                    Value::Object(values) => values.into_iter().map(|(_, value)| value).collect(),
                    _ => Vec::new(),
                };
                for value in values {
                    let value = match value {
                        Value::String(text) => text,
                        Value::Null => String::new(),
                        other => other.to_string(),
                    };
                    pairs.push((format!("{property}.{value}"), value));
                }
            }
        }
        self.listed.options = as_choices(labels(pairs));
        Ok(())
    }

    fn node_data(&self, state: &FieldState, ctx: &Context) -> Value {
        self.listed.node_data(state, ctx.catalog)
    }

    fn description(&self, state: &FieldState, _ctx: &Context) -> String {
        self.listed.description(state)
    }

    fn default_message(&self) -> &'static str {
        NOT_IN_LIST
    }

    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        self.listed
            .validators(state, ctx.catalog.gettext(self.default_message()))
    }
}
