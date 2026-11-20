//! `models/OPNsense/Routing/FieldTypes`: the gateways (each with its monitor's settings as
//! they apply) and a gateway group's tiers.

mod gateway_field;
mod gateway_group_item_field;

use super::FieldType;

/// The field type for one of Routing's own classes.
pub(super) fn field_type(class: &str) -> Option<Box<dyn FieldType>> {
    match class.strip_prefix(r"OPNsense\Routing\FieldTypes\")? {
        "GatewayField" => Some(Box::new(gateway_field::GatewayField)),
        "GatewayGroupItemField" => Some(Box::new(
            gateway_group_item_field::GatewayGroupItemField::default(),
        )),
        _ => None,
    }
}
