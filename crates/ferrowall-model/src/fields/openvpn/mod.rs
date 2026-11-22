//! `models/OPNsense/OpenVPN/FieldTypes`.

mod instance_field;
mod open_vpn_server_field;
mod remote_host_field;
mod vpn_id_field;

use super::FieldType;

/// The field type for one of OpenVPN's own classes.
pub(super) fn field_type(class: &str) -> Option<Box<dyn FieldType>> {
    let kind: Box<dyn FieldType> = match class.strip_prefix(r"OPNsense\OpenVPN\FieldTypes\")? {
        "InstanceField" => Box::new(instance_field::InstanceField),
        "OpenVPNServerField" => Box::new(open_vpn_server_field::OpenVPNServerField::default()),
        "RemoteHostField" => Box::new(remote_host_field::RemoteHostField),
        "VPNIdField" => Box::new(vpn_id_field::VPNIdField::default()),
        _ => return None,
    };
    Some(kind)
}
