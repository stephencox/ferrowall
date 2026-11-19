//! `FieldTypes/GidField.php`: a group's id, as UidField is a user's.

use super::super::{Context, FieldState, FieldType};
use super::uid_field::{id_validators, set_id};
use crate::validation::Validator;

#[derive(Debug, Clone)]
pub(super) struct GidField;

impl FieldType for GidField {
    fn class(&self) -> &'static str {
        r"OPNsense\Auth\FieldTypes\GidField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn default_message(&self) -> &'static str {
        "Invalid group ID."
    }

    fn set_value(&self, state: &mut FieldState, value: &str) {
        set_id(state, value);
    }

    fn apply_default(&self, state: &mut FieldState, siblings: &[String]) {
        state.value = super::next_free_id(siblings);
    }

    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        id_validators(state, ctx.catalog.gettext(self.default_message()))
    }
}
