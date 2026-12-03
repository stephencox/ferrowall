//! `Interfaces/FieldTypes/MediaTypesField.php` (26.7.10): the media types configd lists
//! (`interface list media-opts`, its keys), each its own label.

use serde_json::Value;

use super::super::base_list_field::{as_choices, Listed, NOT_IN_LIST};
use super::super::{Context, FieldState, FieldType, Scope};
use crate::validation::Validator;
use crate::{Error, OptionData};

#[derive(Debug, Clone, Default)]
pub(super) struct MediaTypesField {
    listed: Listed,
}

impl FieldType for MediaTypesField {
    fn class(&self) -> &'static str {
        r"OPNsense\Interfaces\FieldTypes\MediaTypesField"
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
        let answer = ctx.backend.configd_run("interface list media-opts")?;
        // `array_keys(json_decode(...))`; an answer that isn't a JSON object offers none
        // (PHP would stop on array_keys(null)).
        let options = match serde_json::from_str::<Value>(&answer) {
            Ok(Value::Object(types)) => {
                types.keys().map(|key| (key.clone(), key.clone())).collect()
            }
            _ => Vec::new(),
        };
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
