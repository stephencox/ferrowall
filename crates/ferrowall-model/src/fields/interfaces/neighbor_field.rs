//! `Interfaces/FieldTypes/NeighborField.php`: the static neighbors, each with its `origin`.
//!
//! PHP adds items collected by the classes in `models/OPNsense/Interfaces/Neighbor/`, each
//! named after its source. Core ships none (the directory holds only a README), so every
//! item here is a stored one, of origin `manual`.

use super::super::{Context, Field, FieldType};
use crate::Error;

#[derive(Debug, Clone, Default)]
pub(super) struct NeighborField;

impl FieldType for NeighborField {
    fn class(&self) -> &'static str {
        r"OPNsense\Interfaces\FieldTypes\NeighborField"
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
            if let Some(origin) = item.child_mut("origin") {
                origin.set_value("manual");
            }
        }
        Ok(())
    }
}
