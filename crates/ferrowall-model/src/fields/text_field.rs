//! `FieldTypes/TextField.php`: free text, optionally limited to a mask and to text without
//! spaces, newlines or control characters.

use super::{setter_flag, setter_text, Context, FieldState, FieldType};
use crate::gettext::Catalog;
use crate::php::Pattern;
use crate::validation::Validator;
use crate::{Error, OptionData};

#[derive(Debug, Clone)]
pub(crate) struct TextField {
    mask: Option<Pattern>,
    allow_spaces: bool,
    allow_newlines: bool,
    allow_special: bool,
}

impl Default for TextField {
    fn default() -> TextField {
        TextField::allowing(true, true, true)
    }
}

impl TextField {
    /// The defaults of `TextField` and of its subclasses, which narrow them.
    pub(crate) fn allowing(spaces: bool, newlines: bool, special: bool) -> TextField {
        TextField {
            mask: None,
            allow_spaces: spaces,
            allow_newlines: newlines,
            allow_special: special,
        }
    }

    /// `TextField::getValidators()` after `BaseField`'s, with `message` as the class's
    /// default validation message, translated.
    pub(crate) fn text_validators(
        &self,
        state: &FieldState,
        message: &str,
        catalog: &Catalog,
    ) -> Vec<Validator> {
        let value = &state.value;
        if value.is_empty() {
            return Vec::new();
        }
        let refused = if !self.allow_spaces && value.contains([' ', '\t']) {
            Some("Text may not contain spaces or tabs.")
        } else if !self.allow_newlines && value.contains(['\n', '\r']) {
            Some("Text may not contain newlines.")
        } else if !self.allow_special && value.contains(['\0', '\x0b', '\x0c']) {
            Some("Text may not contain special control characters.")
        } else {
            None
        };
        let mut validators = vec![Validator::Callback {
            messages: refused
                .map(|refused| catalog.gettext(refused).to_string())
                .into_iter()
                .collect(),
        }];
        if let Some(pattern) = &self.mask {
            validators.push(Validator::Regex {
                message: state.validation_message(message),
                pattern: pattern.clone(),
            });
        }
        validators
    }

    pub(crate) fn configure_text(
        &mut self,
        setter: &str,
        data: &OptionData,
    ) -> Result<bool, Error> {
        match setter {
            "mask" => {
                let mask = setter_text(data).trim();
                self.mask = Some(Pattern::new(mask).map_err(Error::Model)?);
            }
            "allowspaces" => self.allow_spaces = setter_flag(data),
            "allownewlines" => self.allow_newlines = setter_flag(data),
            "allowspecial" => self.allow_special = setter_flag(data),
            _ => return Ok(false),
        }
        Ok(true)
    }
}

impl FieldType for TextField {
    fn class(&self) -> &'static str {
        r"OPNsense\Base\FieldTypes\TextField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn configure(&mut self, setter: &str, data: &OptionData) -> Result<bool, Error> {
        self.configure_text(setter, data)
    }

    fn default_message(&self) -> &'static str {
        "Text does not validate."
    }

    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        self.text_validators(
            state,
            ctx.catalog.gettext(self.default_message()),
            ctx.catalog,
        )
    }
}
