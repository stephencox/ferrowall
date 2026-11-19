//! `FieldTypes/UidField.php`: a user's id, the next free one from 2000 for a new user, and
//! never changed once it has a value.

use super::super::{Context, FieldState, FieldType};
use crate::validation::Validator;

#[derive(Debug, Clone)]
pub(super) struct UidField;

/// UidField's and GidField's validators: IntegerField's, then a whole number in 0–65535.
pub(super) fn id_validators(state: &FieldState, message: &str) -> Vec<Validator> {
    if state.value.is_empty() {
        return Vec::new();
    }
    let message = state.validation_message(message);
    vec![
        Validator::MinMax {
            message: message.clone(),
            min: i64::MIN.to_string(),
            max: i64::MAX.to_string(),
        },
        Validator::Integer {
            message: message.clone(),
        },
        Validator::Integer {
            message: message.clone(),
        },
        Validator::MinMax {
            message,
            min: "0".into(),
            max: "65535".into(),
        },
    ]
}

/// `setValue()`: only an empty id takes a value. After loading, PHP would number an empty id
/// afresh from the other items; a loaded item keeps what it is given here instead, since only
/// `applyDefault()` sees the other items.
pub(super) fn set_id(state: &mut FieldState, value: &str) {
    if crate::php::empty(&state.value) {
        state.store(value);
    }
}

impl FieldType for UidField {
    fn class(&self) -> &'static str {
        r"OPNsense\Auth\FieldTypes\UidField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn default_message(&self) -> &'static str {
        "Invalid user ID."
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
