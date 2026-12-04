//! `models/OPNsense/Unbound/FieldTypes`.

mod alias_reflector;
mod unbound_interface_field;

use super::FieldType;

/// The field type for one of Unbound's own classes.
pub(super) fn field_type(class: &str) -> Option<Box<dyn FieldType>> {
    let kind: Box<dyn FieldType> = match class.strip_prefix(r"OPNsense\Unbound\FieldTypes\")? {
        "AliasReflector" => Box::new(alias_reflector::AliasReflector::default()),
        "UnboundInterfaceField" => {
            Box::new(unbound_interface_field::UnboundInterfaceField::default())
        }
        _ => return None,
    };
    Some(kind)
}
