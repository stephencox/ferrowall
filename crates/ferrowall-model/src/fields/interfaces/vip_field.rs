//! `Interfaces/FieldTypes/VipField.php`: the virtual IPs, each with its `address`
//! (`subnet/bits`) and `vhid_txt` (a CARP VIP's VHID with its frequency) worked out on load.

use super::super::{Context, Field, FieldType};
use crate::{php, Error};

#[derive(Debug, Clone, Default)]
pub(super) struct VipField;

impl FieldType for VipField {
    fn class(&self) -> &'static str {
        r"OPNsense\Interfaces\FieldTypes\VipField"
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

    /// Over the stored items only, as PHP runs it after ArrayField's own, which has taken
    /// the template away.
    fn post_load_items(
        &mut self,
        items: &mut Vec<(String, Field)>,
        ctx: &Context,
    ) -> Result<(), Error> {
        let frequency = ctx.catalog.gettext("%s (freq. %s/%s)").to_string();
        for (_, item) in items.iter_mut().filter(|(_, item)| !item.state.is_virtual) {
            let value = |tag: &str| item.child(tag).map(Field::display).unwrap_or_default();
            let address = format!("{}/{}", value("subnet"), value("subnet_bits"));
            let vhid_txt = if value("mode") == "carp" {
                php::sprintf(
                    &frequency,
                    &[&value("vhid"), &value("advbase"), &value("advskew")],
                )
            } else {
                value("vhid")
            };
            if let Some(field) = item.child_mut("address") {
                field.set_value(&address);
            }
            if let Some(field) = item.child_mut("vhid_txt") {
                field.set_value(&vhid_txt);
            }
        }
        Ok(())
    }
}
