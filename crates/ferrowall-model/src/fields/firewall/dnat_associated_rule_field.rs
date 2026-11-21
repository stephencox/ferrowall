//! `Firewall/FieldTypes/DNatAssociatedRuleField.php`: the legacy port forward's associated
//! filter rule, kept for migration only. A stored `pass` sets the rule's `pass`; the field
//! itself is always emptied.

use super::super::network_alias_field::NetworkAliasField;
use super::super::{FieldState, FieldType};
use super::mapped::inherit;

#[derive(Debug, Clone, Default)]
pub(super) struct DNatAssociatedRuleField {
    inner: NetworkAliasField,
}

impl FieldType for DNatAssociatedRuleField {
    fn class(&self) -> &'static str {
        r"OPNsense\Firewall\FieldTypes\DNatAssociatedRuleField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    inherit!(inner; configure, post_load, node_data, description, default_message, validators);

    /// "unused, flush".
    fn set_value(&self, state: &mut FieldState, _value: &str) {
        self.inner.set_value(state, "");
    }

    fn load(&self, state: &mut FieldState, stored: &[&crate::Element]) {
        if stored.first().is_some_and(|first| first.text() == "pass") {
            state.assigns.push(("pass".into(), "pass".into()));
        }
        self.set_value(state, "");
    }
}
