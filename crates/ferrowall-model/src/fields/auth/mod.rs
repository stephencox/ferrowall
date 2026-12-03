//! `models/OPNsense/Auth/FieldTypes`: the fields of the users, groups and privileges.

mod api_key_field;
mod expires_field;
mod gid_field;
mod group_membership_field;
mod member_field;
mod priv_field;
mod store_b64_field;
mod uid_field;
mod username_field;

pub use api_key_field::{api_keys, loaded as stored_api_keys};

use super::FieldType;
use crate::Element;

/// The field type for one of Auth's own classes.
pub(super) fn field_type(class: &str) -> Option<Box<dyn FieldType>> {
    let kind: Box<dyn FieldType> = match class.strip_prefix(r"OPNsense\Auth\FieldTypes\")? {
        "ApiKeyField" => Box::new(api_key_field::ApiKeyField),
        "ExpiresField" => Box::new(expires_field::ExpiresField::default()),
        "GidField" => Box::new(gid_field::GidField),
        "GroupMembershipField" => Box::new(group_membership_field::GroupMembershipField::default()),
        "MemberField" => Box::new(member_field::MemberField::default()),
        "PrivField" => Box::new(priv_field::PrivField::default()),
        "StoreB64Field" => Box::new(store_b64_field::StoreB64Field::default()),
        "UidField" => Box::new(uid_field::UidField),
        "UsernameField" => Box::new(username_field::UsernameField),
        _ => return None,
    };
    Some(kind)
}

/// `setValue()` of a SimpleXMLElement in PrivField and MemberField: repeated elements (an
/// old config's one `<priv>` per privilege) joined with commas, else the one element's text.
fn joined(stored: &[&Element]) -> String {
    if stored.len() > 1 {
        stored
            .iter()
            .map(|element| element.text())
            .collect::<Vec<_>>()
            .join(",")
    } else {
        stored
            .first()
            .map(|element| element.text())
            .unwrap_or_default()
    }
}

/// The lowest id from 2000 that no other item uses: UidField's and GidField's
/// `setValue()` on a new item, comparing as integers (`asInt()`).
fn next_free_id(siblings: &[String]) -> String {
    let taken: Vec<i64> = siblings.iter().map(|id| crate::php::intval(id)).collect();
    (2000..)
        .find(|id| !taken.contains(id))
        .unwrap_or(2000)
        .to_string()
}
