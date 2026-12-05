//! `models/OPNsense/Radvd/FieldTypes`.

mod vip_link_local_field;

use super::FieldType;

/// The field type for one of Radvd's own classes.
pub(super) fn field_type(class: &str) -> Option<Box<dyn FieldType>> {
    match class.strip_prefix(r"OPNsense\Radvd\FieldTypes\")? {
        "VipLinkLocalField" => Some(Box::new(vip_link_local_field::VipLinkLocalField)),
        _ => None,
    }
}
