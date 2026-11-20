//! `Routing/FieldTypes/GatewayField.php`: each gateway's monitor settings as they apply,
//! `current_<setting>` (its own value, else dpinger's default), virtual: never stored or
//! listed, read where the settings are used.

use super::super::{Context, Field, FieldType};
use crate::Error;

/// `getDpingerDefaults()`.
pub(crate) const DPINGER_DEFAULTS: [(&str, &str); 8] = [
    ("data_length", "1"),
    ("interval", "1"),
    ("latencyhigh", "500"),
    ("latencylow", "200"),
    ("loss_interval", "4"),
    ("losshigh", "20"),
    ("losslow", "10"),
    ("time_period", "60"),
];

#[derive(Debug, Clone, Default)]
pub(super) struct GatewayField;

impl FieldType for GatewayField {
    fn class(&self) -> &'static str {
        r"OPNsense\Routing\FieldTypes\GatewayField"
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

    /// `calculateCurrent()` for every item.
    fn post_load_items(
        &mut self,
        items: &mut Vec<(String, Field)>,
        _ctx: &Context,
    ) -> Result<(), Error> {
        for (_, item) in items.iter_mut() {
            for (property, default) in DPINGER_DEFAULTS {
                let target = format!("current_{property}");
                if item.child(&target).is_none() {
                    let reference = format!("{}.{target}", item.state.reference);
                    let mut current =
                        Field::new(r"OPNsense\Base\FieldTypes\TextField", &reference, &target)?;
                    current.state.is_virtual = true;
                    item.add_child(&target, current);
                }
                let own = item.child(property).map(Field::display).unwrap_or_default();
                let value = if own.is_empty() || own == "0" {
                    default.to_string()
                } else {
                    own
                };
                if let Some(current) = item.child_mut(&target) {
                    current.set_value(&value);
                }
            }
        }
        Ok(())
    }
}
