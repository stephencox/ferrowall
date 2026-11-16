//! Field types: one file per class in `models/OPNsense/Base/FieldTypes`. `base_field.rs`
//! holds what every `BaseField` holds and does; each other file holds what its class
//! overrides.

mod array_field;
mod auto_number_field;
mod base64_field;
mod base_field;
mod boolean_field;
mod container_field;
mod description_field;
mod email_field;
mod integer_field;
mod json_field;
mod numeric_field;
mod strict_text_field;
mod text_field;
mod unique_id_field;
mod update_only_text_field;
mod url_field;

use std::fmt::Debug;

use serde_json::Value;

pub use base_field::{Field, FieldState};

use crate::validation::Validator;
use crate::{Document, Error, OptionData};

/// What a field may read besides itself while it is loaded, shown or validated.
#[derive(Debug, Clone, Copy)]
pub struct Context<'a> {
    pub document: &'a Document,
}

/// The behaviour a `BaseField` subclass overrides. The defaults are `BaseField`'s own.
pub trait FieldType: Debug + Send + Sync {
    /// The PHP class, fully qualified.
    fn class(&self) -> &'static str;

    fn clone_box(&self) -> Box<dyn FieldType>;

    /// `isContainer()`: containers hold child fields and take no setters.
    fn is_container(&self) -> bool {
        false
    }

    /// `isArrayType()`.
    fn is_array(&self) -> bool {
        false
    }

    /// The value and default a new field starts with (`$internalValue`).
    fn initial_value(&self) -> &'static str {
        ""
    }

    /// A setter of this class (`<Mask>` calls `setMask()`). `false` when the class has no
    /// such setter, which drops it as `getFieldObject()` does.
    fn configure(&mut self, _setter: &str, _data: &OptionData) -> Result<bool, Error> {
        Ok(false)
    }

    /// `setValue()`.
    fn set_value(&self, state: &mut FieldState, value: &str) {
        state.store(value);
    }

    /// `__toString()`.
    fn display(&self, state: &FieldState) -> String {
        state.value.clone()
    }

    /// `getNodeData()`.
    fn node_data(&self, state: &FieldState, _ctx: &Context) -> Value {
        Value::String(self.display(state))
    }

    /// `getDescription()`.
    fn description(&self, state: &FieldState, _ctx: &Context) -> String {
        self.display(state)
    }

    /// `defaultValidationMessage()`.
    fn default_message(&self) -> &'static str {
        "Validation failed."
    }

    /// The validators this class adds after `BaseField::getValidators()`'s.
    fn validators(&self, _state: &FieldState, _ctx: &Context) -> Vec<Validator> {
        Vec::new()
    }

    /// `applyDefault()`. `siblings` are this field's values in the other items of its
    /// array, which `AutoNumberField` numbers from.
    fn apply_default(&self, state: &mut FieldState, _siblings: &[String]) {
        state.value = state.default.clone();
    }
}

/// The field type for a PHP class, or `None` when it isn't ported.
pub fn field_type(class: &str) -> Option<Box<dyn FieldType>> {
    use self::{
        array_field::ArrayField, auto_number_field::AutoNumberField, base64_field::Base64Field,
        boolean_field::BooleanField, container_field::ContainerField,
        description_field::DescriptionField, email_field::EmailField, integer_field::IntegerField,
        json_field::JsonField, numeric_field::NumericField, strict_text_field::StrictTextField,
        text_field::TextField, unique_id_field::UniqueIdField,
        update_only_text_field::UpdateOnlyTextField, url_field::UrlField,
    };
    let short = class.strip_prefix(r"OPNsense\Base\FieldTypes\")?;
    let kind: Box<dyn FieldType> = match short {
        "ArrayField" => Box::new(ArrayField),
        "AutoNumberField" => Box::new(AutoNumberField::default()),
        "Base64Field" => Box::new(Base64Field::default()),
        "BooleanField" => Box::new(BooleanField),
        "ContainerField" => Box::new(ContainerField),
        "DescriptionField" => Box::new(DescriptionField::default()),
        "EmailField" => Box::new(EmailField),
        "IntegerField" => Box::new(IntegerField::default()),
        "JsonField" => Box::new(JsonField),
        "NumericField" => Box::new(NumericField::default()),
        "StrictTextField" => Box::new(StrictTextField::default()),
        "TextField" => Box::new(TextField::default()),
        "UniqueIdField" => Box::new(UniqueIdField),
        "UpdateOnlyTextField" => Box::new(UpdateOnlyTextField::default()),
        "UrlField" => Box::new(UrlField),
        _ => return None,
    };
    Some(kind)
}

/// A setter's argument as the string PHP would pass for a text setter.
pub(crate) fn setter_text(data: &OptionData) -> &str {
    match data {
        OptionData::Text(text) => text,
        OptionData::Map(_) => "",
    }
}

/// `strtoupper(trim($value)) == 'Y'`.
pub(crate) fn setter_flag(data: &OptionData) -> bool {
    setter_text(data).trim().eq_ignore_ascii_case("y")
}
