//! `models/OPNsense/CaptivePortal/FieldTypes`.

mod origin_field;

use super::FieldType;

/// The field type for one of the Captive Portal's own classes.
pub(super) fn field_type(class: &str) -> Option<Box<dyn FieldType>> {
    match class.strip_prefix(r"OPNsense\CaptivePortal\FieldTypes\")? {
        "OriginField" => Some(Box::new(origin_field::OriginField::default())),
        _ => None,
    }
}
