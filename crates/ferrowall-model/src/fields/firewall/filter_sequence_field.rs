//! `Firewall/FieldTypes/FilterSequenceField.php`: a rule's sequence. A new rule's is the
//! highest of the others (at least 0: `$this->minimum_value` is AutoNumberField's private,
//! which PHP reads here as null) plus 100.

use super::super::auto_number_field::AutoNumberField;
use super::super::{FieldState, FieldType};
use super::mapped::inherit;
use crate::php;

#[derive(Debug, Clone, Default)]
pub(super) struct FilterSequenceField {
    inner: AutoNumberField,
}

/// The highest of `(int)` of each value that is at or above `minimum`, else `minimum`.
pub(super) fn highest(minimum: i64, values: &[String]) -> i64 {
    values
        .iter()
        .map(|value| php::intval(value))
        .fold(
            minimum,
            |highest, number| {
                if number >= highest {
                    number
                } else {
                    highest
                }
            },
        )
}

impl FieldType for FilterSequenceField {
    fn class(&self) -> &'static str {
        r"OPNsense\Firewall\FieldTypes\FilterSequenceField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    inherit!(inner; configure, default_message, validators);

    fn apply_default(&self, state: &mut FieldState, siblings: &[String]) {
        state.value = (highest(0, siblings) + 100).to_string();
    }
}
