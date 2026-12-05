//! `models/OPNsense/Dnsmasq/FieldTypes`.

mod hostname_field;

use super::network_field::{NetworkField, Variant};
use super::FieldType;

/// The field type for one of Dnsmasq's own classes.
pub(super) fn field_type(class: &str) -> Option<Box<dyn FieldType>> {
    match class.strip_prefix(r"OPNsense\Dnsmasq\FieldTypes\")? {
        "HostnameField" => Some(Box::new(hostname_field::HostnameField::default())),
        "RangeAddressField" => Some(Box::new(NetworkField::of(Variant::Range))),
        "DomainIPField" => Some(Box::new(NetworkField::of(Variant::DomainIp))),
        _ => None,
    }
}
