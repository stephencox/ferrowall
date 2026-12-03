//! `Firewall/FieldTypes/DNatSequenceField.php`: a port forward's sequence, numbered by one
//! counter (a static property, so one request's). It starts at the highest stored sequence
//! (at least 0: `$this->minimum_value` is AutoNumberField's private, which PHP reads here as
//! null) and goes up 100 for each rule loaded without one, in order, and for each new
//! rule; the template of an empty list isn't numbered. The counter is left in each rule's
//! default, which a new rule's copy of the template keeps.

use super::super::auto_number_field::AutoNumberField;
use super::super::{FieldState, FieldType};
use super::filter_sequence_field::highest;
use super::mapped::inherit;
use crate::php;

#[derive(Debug, Clone, Default)]
pub(super) struct DNatSequenceField {
    inner: AutoNumberField,
}

impl FieldType for DNatSequenceField {
    fn class(&self) -> &'static str {
        r"OPNsense\Firewall\FieldTypes\DNatSequenceField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    inherit!(inner; configure, default_message, validators);

    fn post_load_column(&self, column: &mut [(&mut FieldState, bool)]) {
        let values: Vec<String> = column
            .iter()
            .map(|(state, _)| state.value.clone())
            .collect();
        let mut counter = highest(0, &values);
        for (state, in_virtual) in column.iter_mut() {
            if state.value.is_empty() && !*in_virtual {
                counter += 100;
                state.value = counter.to_string();
            }
        }
        for (state, _) in column.iter_mut() {
            state.default = counter.to_string();
        }
    }

    /// The counter goes up 100. Rules added before in the same model count as well: the
    /// highest of them is where the counter got to.
    fn apply_default(&self, state: &mut FieldState, siblings: &[String]) {
        let counter = php::intval(&state.default);
        state.value = (highest(counter, siblings) + 100).to_string();
    }
}
