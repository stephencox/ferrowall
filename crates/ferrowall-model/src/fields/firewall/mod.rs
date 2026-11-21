//! `models/OPNsense/Firewall/FieldTypes`: the aliases (with the dynamic ones and their table
//! counters), an alias's name and content, and the interface groups.

mod alias_content_field;
mod alias_field;
mod alias_name_field;
mod group_field;
mod group_name_field;
mod interface_field;

use super::FieldType;

/// The field type for one of Firewall's own classes.
pub(super) fn field_type(class: &str) -> Option<Box<dyn FieldType>> {
    let kind: Box<dyn FieldType> = match class.strip_prefix(r"OPNsense\Firewall\FieldTypes\")? {
        "AliasContentField" => Box::new(alias_content_field::AliasContentField),
        "AliasField" => Box::new(alias_field::AliasField::default()),
        "AliasNameField" => Box::new(alias_name_field::AliasNameField),
        "GroupField" => Box::new(group_field::GroupField),
        "GroupNameField" => Box::new(group_name_field::GroupNameField),
        "InterfaceField" => Box::new(interface_field::InterfaceField::default()),
        _ => return None,
    };
    Some(kind)
}
