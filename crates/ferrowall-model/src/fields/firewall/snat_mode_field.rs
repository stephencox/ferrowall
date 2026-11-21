//! `Firewall/FieldTypes/SNatModeField.php`: Source NAT's mode, read from the legacy
//! `nat.outbound.mode` when loading ends (`automatic` when that isn't a mode), and saved
//! back there by `Filter::serializeToConfig()`.

use super::super::option_field::OptionField;
use super::super::{Context, FieldState, FieldType, Scope};
use super::mapped::inherit;
use crate::{Element, Error};

pub const DEFAULT_MODE: &str = "automatic";
pub const MODES: [&str; 4] = ["automatic", "hybrid", "advanced", "disabled"];

#[derive(Debug, Clone, Default)]
pub(super) struct SNatModeField {
    inner: OptionField,
}

/// `nat.outbound.mode` as stored, or `None` without one.
pub fn stored_mode(document: &crate::Document) -> Option<String> {
    document
        .root
        .child("nat")
        .and_then(|nat| nat.child("outbound"))
        .and_then(|outbound| outbound.child("mode"))
        .map(Element::text)
}

impl FieldType for SNatModeField {
    fn class(&self) -> &'static str {
        r"OPNsense\Firewall\FieldTypes\SNatModeField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    inherit!(inner; configure, set_value, node_data, description, default_message, validators);

    fn post_load(
        &mut self,
        state: &mut FieldState,
        ctx: &Context,
        scope: Scope,
    ) -> Result<(), Error> {
        let stored = stored_mode(ctx.document).unwrap_or_default();
        let mode = if MODES.contains(&stored.as_str()) {
            stored.as_str()
        } else {
            DEFAULT_MODE
        };
        self.inner.set_value(state, mode);
        self.inner.post_load(state, ctx, scope)
    }
}
