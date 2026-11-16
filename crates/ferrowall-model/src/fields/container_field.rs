//! `FieldTypes/ContainerField.php`: a node that only holds other fields.

use super::FieldType;

#[derive(Debug, Clone, Copy)]
pub(super) struct ContainerField;

impl FieldType for ContainerField {
    fn class(&self) -> &'static str {
        r"OPNsense\Base\FieldTypes\ContainerField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(*self)
    }

    fn is_container(&self) -> bool {
        true
    }
}
