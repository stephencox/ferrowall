//! `models/OPNsense/Interfaces/FieldTypes`: the devices an interface, VLAN, LAGG or bridge is
//! built on, a tunnel's local address, the VIP and neighbor lists, and the DUID.

mod bridge_member_field;
mod device_field;
mod dhcp_options_field;
mod duid_field;
mod gateway_field;
mod if_desc_field;
mod lagg_interface_field;
mod link_address_field;
mod media_types_field;
mod neighbor_field;
mod vip_field;
mod vip_interface_field;
mod vip_network_field;
mod vlan_interface_field;

pub use link_address_field::link_address_options;

use serde_json::Value;

use super::FieldType;
use crate::{Document, Element};

/// The field type for one of Interfaces' own classes.
pub(super) fn field_type(class: &str) -> Option<Box<dyn FieldType>> {
    let kind: Box<dyn FieldType> = match class.strip_prefix(r"OPNsense\Interfaces\FieldTypes\")? {
        "BridgeMemberField" => Box::new(bridge_member_field::BridgeMemberField::default()),
        "DeviceField" => Box::new(device_field::DeviceField::default()),
        "DUIDField" => Box::new(duid_field::DUIDField::default()),
        "Dhcp4SendOptionsField" => Box::new(dhcp_options_field::DhcpOptionsField::new(
            dhcp_options_field::Kind::Dhcp4Send,
        )),
        "Dhcp4RequestOptionsField" => Box::new(dhcp_options_field::DhcpOptionsField::new(
            dhcp_options_field::Kind::Dhcp4Request,
        )),
        "Dhcp6SendOptionsField" => Box::new(dhcp_options_field::DhcpOptionsField::new(
            dhcp_options_field::Kind::Dhcp6Send,
        )),
        "Dhcp6RequestOptionsField" => Box::new(dhcp_options_field::DhcpOptionsField::new(
            dhcp_options_field::Kind::Dhcp6Request,
        )),
        "GatewayField" => Box::new(gateway_field::GatewayField::default()),
        "IfDescField" => Box::new(if_desc_field::IfDescField::default()),
        "LaggInterfaceField" => Box::new(lagg_interface_field::LaggInterfaceField::default()),
        "LinkAddressField" => Box::new(link_address_field::LinkAddressField::default()),
        "MediaTypesField" => Box::new(media_types_field::MediaTypesField::default()),
        "NetworkInterfaceField" => Box::new(super::array_field::ArrayField),
        "NeighborField" => Box::new(neighbor_field::NeighborField),
        "VipField" => Box::new(vip_field::VipField),
        "VipInterfaceField" => Box::new(vip_interface_field::VipInterfaceField::default()),
        "VipNetworkField" => Box::new(vip_network_field::VipNetworkField::default()),
        "VlanInterfaceField" => Box::new(vlan_interface_field::VlanInterfaceField::default()),
        _ => return None,
    };
    Some(kind)
}

/// `$config->interfaces->children()`: each interface by its key.
pub(crate) fn config_interfaces(document: &Document) -> Vec<(&str, &Element)> {
    document
        .root
        .child("interfaces")
        .map(|interfaces| {
            interfaces
                .elements()
                .map(|element| (element.name.as_str(), element))
                .collect()
        })
        .unwrap_or_default()
}

/// `(string)$node->$name`.
pub(crate) fn text(element: &Element, name: &str) -> String {
    element.child(name).map(Element::text).unwrap_or_default()
}

/// An interface's description, or its key in capitals.
pub(crate) fn described(key: &str, element: &Element) -> String {
    let descr = text(element, "descr");
    if crate::php::empty(&descr) {
        key.to_ascii_uppercase()
    } else {
        descr
    }
}

/// `json_decode(configdRun('interface list ifconfig'), true)`: each device and its details,
/// nothing when the answer isn't an object.
pub(crate) fn ifconfig(answer: &str) -> Vec<(String, Value)> {
    match serde_json::from_str::<Value>(answer) {
        Ok(Value::Object(devices)) => devices.into_iter().collect(),
        _ => Vec::new(),
    }
}

/// PHP's `empty()` of a decoded JSON value.
pub(crate) fn json_empty(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::Bool(flag) => !flag,
        Value::Number(number) => number.as_f64() == Some(0.0),
        Value::String(text) => crate::php::empty(text),
        Value::Array(items) => items.is_empty(),
        Value::Object(entries) => entries.is_empty(),
    }
}
