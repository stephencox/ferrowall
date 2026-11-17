//! `FieldTypes/AuthGroupField.php`: a local group, by `gid`.

use serde_json::Value;

use super::base_list_field::{as_choices, labels, natcasesort, Listed, NOT_IN_LIST};
use super::{Context, FieldState, FieldType, Scope};
use crate::validation::Validator;
use crate::{Element, Error, OptionData};

#[derive(Debug, Clone, Default)]
pub(super) struct AuthGroupField(Listed);

impl FieldType for AuthGroupField {
    fn class(&self) -> &'static str {
        r"OPNsense\Base\FieldTypes\AuthGroupField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn configure(&mut self, setter: &str, data: &OptionData) -> Result<bool, Error> {
        Ok(self.0.list.configure(setter, data))
    }

    fn post_load(
        &mut self,
        _state: &mut FieldState,
        ctx: &Context,
        _scope: Scope,
    ) -> Result<(), Error> {
        let text = |element: &Element, name: &str| {
            element.child(name).map(Element::text).unwrap_or_default()
        };
        let groups = ctx
            .document
            .root
            .child("system")
            .into_iter()
            .flat_map(|system| system.children_named("group"));
        let mut options = labels(groups.map(|group| (text(group, "gid"), text(group, "name"))));
        natcasesort(&mut options);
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
