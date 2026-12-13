//! `models/OPNsense/Core/FieldTypes`.

mod tunable_field;

pub(crate) use tunable_field::ACTIONS as TUNABLE_ACTIONS;

use super::FieldType;

/// The field type for one of Core's own classes.
pub(super) fn field_type(class: &str) -> Option<Box<dyn FieldType>> {
    match class.strip_prefix(r"OPNsense\Core\FieldTypes\")? {
        "TunableField" => Some(Box::new(tunable_field::TunableField::default())),
        _ => None,
    }
}
