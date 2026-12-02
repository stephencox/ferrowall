//! `models/OPNsense/Wireguard/FieldTypes`.

mod client_field;
mod server_field;

use super::FieldType;

/// The field type for one of WireGuard's own classes.
pub(super) fn field_type(class: &str) -> Option<Box<dyn FieldType>> {
    let kind: Box<dyn FieldType> = match class.strip_prefix(r"OPNsense\Wireguard\FieldTypes\")? {
        "ClientField" => Box::new(client_field::ClientField),
        "ServerField" => Box::new(server_field::ServerField),
        _ => return None,
    };
    Some(kind)
}
