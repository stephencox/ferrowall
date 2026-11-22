//! `OpenVPN/FieldTypes/InstanceField.php`: the instances, each stored one given its files
//! and device names, virtual: never stored or listed, read where the instance is run.

use super::super::{Context, Field, FieldType};
use crate::Error;

#[derive(Debug, Clone, Default)]
pub(super) struct InstanceField;

impl FieldType for InstanceField {
    fn class(&self) -> &'static str {
        r"OPNsense\OpenVPN\FieldTypes\InstanceField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn is_container(&self) -> bool {
        true
    }

    fn is_array(&self) -> bool {
        true
    }

    /// Over the items with a uuid that aren't virtual; the template gets none, so a new
    /// instance has none either.
    fn post_load_items(
        &mut self,
        items: &mut Vec<(String, Field)>,
        _ctx: &Context,
    ) -> Result<(), Error> {
        for (_, item) in items.iter_mut() {
            let Some(uuid) = item.attribute("uuid").map(str::to_string) else {
                continue;
            };
            if item.state.is_virtual || uuid.is_empty() {
                continue;
            }
            let value = |tag: &str| item.child(tag).map(Field::display).unwrap_or_default();
            let (vpnid, dev_type) = (value("vpnid"), value("dev_type"));
            // `((string)$node->role)[0]`: "" for an empty role.
            let role: String = value("role").chars().take(1).collect();
            let files = [
                (
                    "cnfFilename",
                    format!("/var/etc/openvpn/instance-{uuid}.conf"),
                ),
                ("pidFilename", format!("/var/run/ovpn-instance-{uuid}.pid")),
                (
                    "sockFilename",
                    format!("/var/etc/openvpn/instance-{uuid}.sock"),
                ),
                (
                    "statFilename",
                    format!("/var/etc/openvpn/instance-{uuid}.stat"),
                ),
                ("csoDirectory", format!("/var/etc/openvpn-csc/{vpnid}")),
                ("__devnode", format!("{dev_type}{vpnid}")),
                ("__devname", format!("ovpn{role}{vpnid}")),
            ];
            for (name, payload) in files {
                let reference = format!("{}.{name}", item.state.reference);
                let mut field =
                    Field::new(r"OPNsense\Base\FieldTypes\TextField", &reference, name)?;
                field.state.is_virtual = true;
                field.set_value(&payload);
                item.add_child(name, field);
            }
        }
        Ok(())
    }
}
