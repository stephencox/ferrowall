//! `FieldTypes/ConfigdActionsField.php`: a configd action, as `configd actions json` lists
//! them, labelled by description. PHP keeps the list in a cache file until configd
//! restarts; ferrowall asks configd each time a model loads.

use serde_json::Value;

use super::base_list_field::{as_choices, labels, natcasesort, Filters, Listed, NOT_IN_LIST};
use super::{Context, FieldState, FieldType, Scope};
use crate::validation::Validator;
use crate::{Error, OptionData};

#[derive(Debug, Clone, Default)]
pub(super) struct ConfigdActionsField {
    listed: Listed,
    filters: Filters,
}

impl FieldType for ConfigdActionsField {
    fn class(&self) -> &'static str {
        r"OPNsense\Base\FieldTypes\ConfigdActionsField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn configure(&mut self, setter: &str, data: &OptionData) -> Result<bool, Error> {
        if setter == "filters" {
            self.filters = Filters::parse(data)?;
            return Ok(true);
        }
        Ok(self.listed.list.configure(setter, data))
    }

    fn post_load(
        &mut self,
        _state: &mut FieldState,
        ctx: &Context,
        _scope: Scope,
    ) -> Result<(), Error> {
        let response = ctx.backend.configd_run("configd actions json")?;
        let actions = match serde_json::from_str::<Value>(&response) {
            Ok(Value::Object(actions)) => actions,
            _ => serde_json::Map::new(),
        };
        let property = |action: &Value, name: &str| match action.get(name) {
            Some(Value::String(text)) => Some(text.clone()),
            Some(Value::Null) | None => None,
            Some(other) => Some(other.to_string()),
        };
        // A filter on a property the action doesn't have is skipped.
        let mut options = labels(
            actions
                .iter()
                .filter(|(_, action)| self.filters.matches(|name| property(action, name), None))
                .map(|(key, action)| {
                    let label = property(action, "description").filter(|label| !label.is_empty());
                    (key.clone(), label.unwrap_or_else(|| key.clone()))
                }),
        );
        natcasesort(&mut options);
        self.listed.options = as_choices(options);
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
