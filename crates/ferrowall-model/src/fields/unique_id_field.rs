//! `FieldTypes/UniqueIdField.php`: an id set once. A stored id never changes; an empty one
//! is filled with `uniqid('', true)` once loading is over, whatever value is offered.

use super::{FieldState, FieldType};
use crate::php;

#[derive(Debug, Clone, Copy)]
pub(super) struct UniqueIdField;

impl FieldType for UniqueIdField {
    fn class(&self) -> &'static str {
        r"OPNsense\Base\FieldTypes\UniqueIdField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(*self)
    }

    fn set_value(&self, state: &mut FieldState, value: &str) {
        // empty((string)$this): "0" counts as empty too.
        if matches!(state.value.as_str(), "" | "0") {
            if state.loaded {
                state.store(&php::uniqid());
            } else {
                state.store(value);
            }
        }
    }

    fn apply_default(&self, state: &mut FieldState, _siblings: &[String]) {
        state.loaded = true;
        self.set_value(state, "");
    }
}
