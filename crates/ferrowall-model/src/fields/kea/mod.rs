//! `models/OPNsense/Kea/FieldTypes`.

mod kea_classless_static_route_field;
mod kea_option_data_field;
mod kea_pools_field;
mod kea_static_routes_field;

pub use kea_pools_field::check_subnet;

use super::FieldType;

/// The field type for one of Kea's own classes.
pub(super) fn field_type(class: &str) -> Option<Box<dyn FieldType>> {
    match class.strip_prefix(r"OPNsense\Kea\FieldTypes\")? {
        "KeaOptionDataField" => Some(Box::new(
            kea_option_data_field::KeaOptionDataField::default(),
        )),
        "KeaPoolsField" => Some(Box::new(kea_pools_field::KeaPoolsField)),
        "KeaStaticRoutesField" => Some(Box::new(kea_static_routes_field::KeaStaticRoutesField)),
        "KeaClasslessStaticRouteField" => Some(Box::new(
            kea_classless_static_route_field::KeaClasslessStaticRouteField,
        )),
        _ => None,
    }
}
