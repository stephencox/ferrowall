//! `Firewall/FieldTypes/ScheduleField.php`: the legacy schedules, each by its name.

use serde_json::Value;

use super::super::base_list_field::{as_choices, labels, Listed, NOT_IN_LIST};
use super::super::{Context, FieldState, FieldType, Scope};
use crate::validation::Validator;
use crate::{Element, Error, OptionData};

#[derive(Debug, Clone, Default)]
pub(super) struct ScheduleField {
    listed: Listed,
}

impl FieldType for ScheduleField {
    fn class(&self) -> &'static str {
        r"OPNsense\Firewall\FieldTypes\ScheduleField"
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
        let names = ctx
            .document
            .root
            .child("schedules")
            .into_iter()
            .flat_map(|schedules| schedules.children_named("schedule"))
            .filter_map(|schedule| schedule.child("name").map(Element::text))
            .filter(|name| !name.is_empty())
            .map(|name| (name.clone(), name));
        self.listed.options = as_choices(labels(names));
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
