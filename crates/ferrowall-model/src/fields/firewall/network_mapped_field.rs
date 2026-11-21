//! `Firewall/FieldTypes/NetworkMappedField.php`: a port forward's source or destination
//! network. Loaded from a legacy `<address>` or `<network>`, a value that isn't empty is put
//! in both of the container's `address` and `network` fields that exist by then.

use super::super::network_alias_field::NetworkAliasField;
use super::super::{FieldState, FieldType};
use super::mapped::inherit;

#[derive(Debug, Clone, Default)]
pub(super) struct NetworkMappedField {
    inner: NetworkAliasField,
}

impl FieldType for NetworkMappedField {
    fn class(&self) -> &'static str {
        r"OPNsense\Firewall\FieldTypes\NetworkMappedField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    inherit!(inner; configure, set_value, post_load, node_data, description, default_message,
        validators);

    fn load(&self, state: &mut FieldState, stored: &[&crate::Element]) {
        let value = stored.first().map(|first| first.text()).unwrap_or_default();
        if !value.is_empty() {
            for sibling in ["address", "network"] {
                state.assigns.push((sibling.into(), value.clone()));
            }
        }
        self.inner.set_value(state, &value);
    }
}
