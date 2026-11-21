//! `Firewall/FieldTypes/PortMappedField.php`: a port forward's source or destination port,
//! a PortField whose stored value is taken as text.

use super::super::port_field::PortField;
use super::super::FieldType;
use super::mapped::inherit;

#[derive(Debug, Clone, Default)]
pub(super) struct PortMappedField {
    inner: PortField,
}

impl FieldType for PortMappedField {
    fn class(&self) -> &'static str {
        r"OPNsense\Firewall\FieldTypes\PortMappedField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    inherit!(inner; configure, set_value, post_load, node_data, description, default_message,
        validators);
}
