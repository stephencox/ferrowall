//! `FieldTypes/MemberField.php`: a group's members, chosen from the users by uid.

use serde_json::Value;

use super::super::base_list_field::{as_choices, Listed, NOT_IN_LIST};
use super::super::{Context, FieldState, FieldType, Scope};
use crate::validation::Validator;
use crate::{Element, Error, OptionData};

#[derive(Debug, Clone, Default)]
pub(super) struct MemberField(Listed);

impl FieldType for MemberField {
    fn class(&self) -> &'static str {
        r"OPNsense\Auth\FieldTypes\MemberField"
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

    /// The users of `Auth\User`, uid to name, in their order (several names for a shared
    /// uid).
    fn post_load(
        &mut self,
        _state: &mut FieldState,
        ctx: &Context,
        _scope: Scope,
    ) -> Result<(), Error> {
        let content = ctx.models.node_content(r"OPNsense\Auth\User", ctx)?;
        let text = |user: &Value, key: &str| {
            user.get(key)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string()
        };
        let users = content
            .as_ref()
            .and_then(|content| content.get("user"))
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
            .map(|(_, user)| (text(user, "uid"), text(user, "name")));
        // 26.7.10: users sharing a uid are one option, named by all of them.
        let mut options: Vec<(String, String)> = Vec::new();
        for (uid, name) in users {
            match options.iter_mut().find(|(existing, _)| *existing == uid) {
                Some(entry) => {
                    entry.1.push_str(", ");
                    entry.1.push_str(&name);
                }
                None => options.push((uid, name)),
            }
        }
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
