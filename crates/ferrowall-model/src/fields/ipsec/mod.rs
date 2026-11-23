//! `models/OPNsense/IPsec/FieldTypes`.

mod charon_log_level_field;
mod connnection_field;
mod ike_address_field;
mod ipsec_proposal_field;
mod pools_field;
mod spd_field;
mod vti_field;

use super::{Field, FieldType};

/// The field type for one of IPsec's own classes.
pub(super) fn field_type(class: &str) -> Option<Box<dyn FieldType>> {
    let kind: Box<dyn FieldType> = match class.strip_prefix(r"OPNsense\IPsec\FieldTypes\")? {
        "CharonLogLevelField" => Box::new(charon_log_level_field::CharonLogLevelField::default()),
        "ConnnectionField" => Box::new(connnection_field::ConnnectionField::default()),
        "IKEAddressField" => Box::new(ike_address_field::IKEAddressField),
        "IPsecProposalField" => Box::new(ipsec_proposal_field::IPsecProposalField::default()),
        "PoolsField" => Box::new(pools_field::PoolsField::default()),
        "SPDField" => Box::new(spd_field::SPDField::default()),
        "VTIField" => Box::new(vti_field::VTIField::default()),
        _ => return None,
    };
    Some(kind)
}

/// `$node->origin = strpos($key, $prefix) === 0 ? $legacy : $own` over every item.
fn set_origins(items: &mut [(String, Field)], prefix: &str, legacy: &str, own: &str) {
    for (key, item) in items {
        let origin = if key.starts_with(prefix) { legacy } else { own };
        if let Some(field) = item.child_mut("origin") {
            field.set_value(origin);
        }
    }
}
