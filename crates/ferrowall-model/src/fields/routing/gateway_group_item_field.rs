//! `Routing/FieldTypes/GatewayGroupItemField.php`: a gateway group's first tier, a
//! `JsonKeyValueStoreField` of gateways. A legacy group stores each gateway as `name|tier`:
//! loading it, tier 1 becomes this field and tiers 2 to 5 its siblings `item2`..`item5`.

use std::collections::BTreeMap;

use super::super::json_key_value_store_field::JsonKeyValueStoreField;
use super::super::{Context, FieldState, FieldType, OptionData, Scope, Validator};
use crate::Error;
use serde_json::Value;

#[derive(Debug, Clone, Default)]
pub(super) struct GatewayGroupItemField {
    inner: JsonKeyValueStoreField,
}

impl FieldType for GatewayGroupItemField {
    fn class(&self) -> &'static str {
        r"OPNsense\Routing\FieldTypes\GatewayGroupItemField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    /// `$internalIsContainer = false`.
    fn is_container(&self) -> bool {
        false
    }

    fn configure(&mut self, setter: &str, data: &OptionData) -> Result<bool, Error> {
        self.inner.configure(setter, data)
    }

    /// `setValue($value)` with the stored elements.
    fn load(&self, state: &mut FieldState, stored: &[&crate::Element]) {
        let texts: Vec<String> = stored.iter().map(|element| element.text()).collect();
        if !texts.iter().any(|text| text.contains('|')) {
            if let Some(first) = texts
                .first()
                .filter(|text| !text.is_empty() && *text != "0")
            {
                self.inner.set_value(state, first);
            }
            return;
        }
        // `list($name, $tier) = explode('|', $item)`, the tiers in order (`ksort`).
        let mut tiers: BTreeMap<i64, Vec<String>> = BTreeMap::new();
        for text in &texts {
            let (name, tier) = text.split_once('|').unwrap_or((text, ""));
            tiers
                .entry(tier.trim().parse().unwrap_or(0))
                .or_default()
                .push(name.to_string());
        }
        for (tier, names) in tiers {
            let gateways = names.join(",");
            if tier == 1 {
                self.inner.set_value(state, &gateways);
                continue;
            }
            if tier > 5 {
                // "bad data"
                return;
            }
            let property = if tier > 1 {
                format!("item{tier}")
            } else {
                "item".to_string()
            };
            if property == state.tag {
                self.inner.set_value(state, &gateways);
            } else {
                state.assigns.push((property, gateways));
            }
        }
    }

    fn post_load(
        &mut self,
        state: &mut FieldState,
        ctx: &Context,
        scope: Scope,
    ) -> Result<(), Error> {
        self.inner.post_load(state, ctx, scope)
    }

    fn node_data(&self, state: &FieldState, ctx: &Context) -> Value {
        self.inner.node_data(state, ctx)
    }

    fn description(&self, state: &FieldState, ctx: &Context) -> String {
        self.inner.description(state, ctx)
    }

    fn default_message(&self) -> &'static str {
        self.inner.default_message()
    }

    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        self.inner.validators(state, ctx)
    }
}
