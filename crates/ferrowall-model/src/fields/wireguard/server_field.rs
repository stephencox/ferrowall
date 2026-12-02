//! `Wireguard/FieldTypes/ServerField.php`: the instances, each stored one with its
//! virtuals: the config and stat files and the device, all from `instance`.

use super::super::{Context, Field, FieldType};
use crate::Error;

#[derive(Debug, Clone, Default)]
pub(super) struct ServerField;

impl FieldType for ServerField {
    fn class(&self) -> &'static str {
        r"OPNsense\Wireguard\FieldTypes\ServerField"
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

    fn post_load_items(
        &mut self,
        items: &mut Vec<(String, Field)>,
        _ctx: &Context,
    ) -> Result<(), Error> {
        for (_, item) in items.iter_mut().filter(|(_, item)| !item.state.is_virtual) {
            let instance = item
                .child("instance")
                .map(|field| field.value().to_string())
                .unwrap_or_default();
            for (name, value) in [
                (
                    "cnfFilename",
                    format!("/usr/local/etc/wireguard/wg{instance}.conf"),
                ),
                (
                    "statFilename",
                    format!("/usr/local/etc/wireguard/wg{instance}.stat"),
                ),
                ("interface", format!("wg{instance}")),
            ] {
                if let Some(field) = item.child_mut(name) {
                    field.set_value(&value);
                }
            }
        }
        Ok(())
    }
}
