//! `FieldTypes/PrivField.php`: privileges, chosen from the ACL's (`ACL::getPrivList()`),
//! listed by translated name.

use serde_json::Value;

use super::super::base_list_field::{as_choices, Listed, NOT_IN_LIST};
use super::super::{Context, FieldState, FieldType, Scope};
use crate::validation::Validator;
use crate::{Element, Error, OptionData};

#[derive(Debug, Clone, Default)]
pub(super) struct PrivField(Listed);

impl FieldType for PrivField {
    fn class(&self) -> &'static str {
        r"OPNsense\Auth\FieldTypes\PrivField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn configure(&mut self, setter: &str, data: &OptionData) -> Result<bool, Error> {
        Ok(self.0.list.configure(setter, data))
    }

    fn load(&self, state: &mut FieldState, stored: &[&Element]) {
        state.store(&super::joined(stored));
    }

    fn post_load(
        &mut self,
        _state: &mut FieldState,
        ctx: &Context,
        _scope: Scope,
    ) -> Result<(), Error> {
        let mut options: Vec<(String, String)> = ctx
            .models
            .privileges()
            .into_iter()
            .map(|(id, name)| (id, ctx.catalog.gettext(&name).to_string()))
            .collect();
        // uasort() by strcasecmp(), stable as PHP 8 sorts.
        options.sort_by_key(|(_, name)| name.to_ascii_lowercase());
        self.0.options = as_choices(options);
        Ok(())
    }

    fn node_data(&self, state: &FieldState, ctx: &Context) -> Value {
        self.0.node_data(state, ctx.catalog)
    }

    fn description(&self, state: &FieldState, _ctx: &Context) -> String {
        self.0.description(state)
    }

    fn default_message(&self) -> &'static str {
        NOT_IN_LIST
    }

    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        self.0
            .validators(state, ctx.catalog.gettext(self.default_message()))
    }
}
