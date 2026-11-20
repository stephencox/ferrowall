//! `models/OPNsense/Diagnostics/FieldTypes`: the devices a packet capture may listen on, and
//! its host filter.

mod host_field;
mod interface_field;

use super::FieldType;

/// The field type for one of Diagnostics' own classes.
pub(super) fn field_type(class: &str) -> Option<Box<dyn FieldType>> {
    match class.strip_prefix(r"OPNsense\Diagnostics\FieldTypes\")? {
        "HostField" => Some(Box::new(host_field::HostField)),
        "InterfaceField" => Some(Box::new(interface_field::InterfaceField::default())),
        _ => None,
    }
}
