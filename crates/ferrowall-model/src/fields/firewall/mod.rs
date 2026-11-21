//! `models/OPNsense/Firewall/FieldTypes`: the aliases (with the dynamic ones and their table
//! counters), an alias's name and content, the interface groups, and the rules: the rule
//! arrays and their sequences, Source NAT's mode, schedules, TOS values, and the port
//! forwards' categories and legacy fields.

mod alias_content_field;
mod alias_field;
mod alias_name_field;
mod category_field;
mod dnat_associated_rule_field;
mod dnat_sequence_field;
mod filter_rule_field;
mod filter_sequence_field;
mod group_field;
mod group_name_field;
mod interface_field;
mod mapped;
mod network_mapped_field;
mod port_mapped_field;
mod schedule_field;
pub mod snat_mode_field;
mod tos_field;

use super::FieldType;

/// The field type for one of Firewall's own classes.
pub(super) fn field_type(class: &str) -> Option<Box<dyn FieldType>> {
    let kind: Box<dyn FieldType> = match class.strip_prefix(r"OPNsense\Firewall\FieldTypes\")? {
        "AliasContentField" => Box::new(alias_content_field::AliasContentField),
        "AliasField" => Box::new(alias_field::AliasField::default()),
        "AliasNameField" => Box::new(alias_name_field::AliasNameField),
        "CategoryField" => Box::new(category_field::CategoryField::default()),
        "CategoryMapField" => Box::new(category_field::CategoryMapField),
        "DNatAssociatedRuleField" => {
            Box::new(dnat_associated_rule_field::DNatAssociatedRuleField::default())
        }
        "DNatSequenceField" => Box::new(dnat_sequence_field::DNatSequenceField::default()),
        "FilterRuleField" => Box::new(filter_rule_field::FilterRuleField),
        "FilterSequenceField" => Box::new(filter_sequence_field::FilterSequenceField::default()),
        "NetworkMappedField" => Box::new(network_mapped_field::NetworkMappedField::default()),
        "PortMappedField" => Box::new(port_mapped_field::PortMappedField::default()),
        "ScheduleField" => Box::new(schedule_field::ScheduleField::default()),
        "SNatModeField" => Box::new(snat_mode_field::SNatModeField::default()),
        "SourceNatRuleField" => Box::new(filter_rule_field::SourceNatRuleField),
        "TosField" => Box::new(tos_field::TosField::default()),
        "GroupField" => Box::new(group_field::GroupField),
        "GroupNameField" => Box::new(group_name_field::GroupNameField),
        "InterfaceField" => Box::new(interface_field::InterfaceField::default()),
        _ => return None,
    };
    Some(kind)
}
