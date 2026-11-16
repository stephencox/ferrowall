//! `FieldTypes/LegacyLinkField.php`: shows a value kept elsewhere in `config.xml`
//! (`Source`, a dotted path such as `ipsec.enable`). It can't be set, and its own copy in the
//! model's section is always written empty.

use super::{setter_text, Context, FieldState, FieldType};
use crate::{Element, Error, OptionData};

#[derive(Debug, Clone, Default)]
pub(super) struct LegacyLinkField {
    source: String,
    /// What `__toString()` reads at `source`, looked up when loading ends.
    linked: String,
}

impl FieldType for LegacyLinkField {
    fn class(&self) -> &'static str {
        r"OPNsense\Base\FieldTypes\LegacyLinkField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn configure(&mut self, setter: &str, data: &OptionData) -> Result<bool, Error> {
        if setter != "source" {
            return Ok(false);
        }
        self.source = setter_text(data).to_string();
        Ok(true)
    }

    fn post_load(
        &mut self,
        _state: &mut FieldState,
        ctx: &Context,
        _siblings: &[(String, String)],
    ) -> Result<(), Error> {
        if self.source.is_empty() {
            return Ok(());
        }
        let mut element = Some(&ctx.document.root);
        for name in self.source.split('.') {
            element = element.and_then(|element| element.child(name));
        }
        self.linked = element.map(Element::text).unwrap_or_default();
        Ok(())
    }

    fn set_value(&self, _state: &mut FieldState, _value: &str) {}

    fn display(&self, _state: &FieldState) -> String {
        self.linked.clone()
    }
}
