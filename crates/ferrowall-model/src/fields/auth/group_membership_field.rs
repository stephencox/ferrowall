//! `FieldTypes/GroupMembershipField.php`: the groups a user is in, read from the groups'
//! `member` lists by the user's uid. Volatile: the groups keep the membership.

use serde_json::Value;

use super::super::base_list_field::{as_choices, labels, Listed, NOT_IN_LIST};
use super::super::{Context, FieldState, FieldType, Scope};
use crate::validation::Validator;
use crate::{Element, Error, OptionData};

#[derive(Debug, Clone, Default)]
pub(super) struct GroupMembershipField(Listed);

impl FieldType for GroupMembershipField {
    fn class(&self) -> &'static str {
        r"OPNsense\Auth\FieldTypes\GroupMembershipField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn configure(&mut self, setter: &str, data: &OptionData) -> Result<bool, Error> {
        Ok(self.0.list.configure(setter, data))
    }

    fn post_load(
        &mut self,
        state: &mut FieldState,
        ctx: &Context,
        scope: Scope,
    ) -> Result<(), Error> {
        let uid = scope
            .siblings
            .iter()
            .find(|(tag, _)| tag == "uid")
            .map(|(_, value)| value.as_str())
            .unwrap_or_default();
        let text = |element: &Element, name: &str| {
            element.child(name).map(Element::text).unwrap_or_default()
        };
        let groups: Vec<&Element> = ctx
            .document
            .root
            .child("system")
            .into_iter()
            .flat_map(|system| system.children_named("group"))
            .collect();
        let mut member_of: Vec<String> = Vec::new();
        for group in &groups {
            for member in group.children_named("member") {
                for id in member.text().split(',') {
                    if id == uid {
                        member_of.push(text(group, "gid"));
                    }
                }
            }
        }
        self.0.options = as_choices(labels(
            groups
                .iter()
                .map(|group| (text(group, "gid"), text(group, "name"))),
        ));
        if !member_of.is_empty() {
            state.value = member_of.join(",");
        }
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
