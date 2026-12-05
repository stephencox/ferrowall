//! `models/OPNsense/IDS/FieldTypes`.

mod policy_content_field;

use super::FieldType;

/// The field type for one of IDS's own classes.
pub(super) fn field_type(class: &str) -> Option<Box<dyn FieldType>> {
    match class.strip_prefix(r"OPNsense\IDS\FieldTypes\")? {
        // An ArrayField whose items get their rule's message and source only once
        // queryRuleInfo() asked for them: crate::ids::query_rule_info() does that.
        "PolicyRulesField" => Some(Box::new(super::array_field::ArrayField)),
        "PolicyContentField" => Some(Box::new(policy_content_field::PolicyContentField::default())),
        _ => None,
    }
}
