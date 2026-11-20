//! `models/OPNsense/IPsec/FieldTypes`.

mod charon_log_level_field;

use super::FieldType;

/// The field type for one of IPsec's own classes.
pub(super) fn field_type(class: &str) -> Option<Box<dyn FieldType>> {
    match class.strip_prefix(r"OPNsense\IPsec\FieldTypes\")? {
        "CharonLogLevelField" => Some(Box::new(
            charon_log_level_field::CharonLogLevelField::default(),
        )),
        _ => None,
    }
}
