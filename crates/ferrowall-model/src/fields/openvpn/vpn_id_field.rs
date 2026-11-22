//! `OpenVPN/FieldTypes/VPNIdField.php`: an instance's id, the number in its device name.
//! An empty value set takes the lowest id no instance uses, legacy or not; an id another
//! instance uses is refused.
//!
//! PHP keeps the ids in a static, filled from `usedVPNIds()` when the model first loads, and
//! adds each id it hands out. Here each field keeps the ids the model loaded with. The two
//! differ only for a stored instance whose vpnid is empty (a hand-edited config): PHP hands
//! it 1 before the static is filled, and then never fills it, so in that request no other
//! id is checked against.

use serde_json::Value;

use super::super::integer_field::IntegerField;
use super::super::{Context, FieldState, FieldType, Scope};
use crate::validation::Validator;
use crate::{php, Error, OptionData};

#[derive(Debug, Clone, Default)]
pub(super) struct VPNIdField {
    inner: IntegerField,
    /// `usedVPNIds()`: each id by its key, the legacy sections' first (numbered), then each
    /// instance's by uuid.
    used: Vec<(String, String)>,
    related: bool,
}

impl FieldType for VPNIdField {
    fn class(&self) -> &'static str {
        r"OPNsense\OpenVPN\FieldTypes\VPNIdField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn configure(&mut self, setter: &str, data: &OptionData) -> Result<bool, Error> {
        self.inner.configure(setter, data)
    }

    fn default_message(&self) -> &'static str {
        self.inner.default_message()
    }

    fn post_load(
        &mut self,
        _state: &mut FieldState,
        ctx: &Context,
        _scope: Scope,
    ) -> Result<(), Error> {
        self.used = crate::openvpn::legacy_vpn_ids(ctx.document)
            .into_iter()
            .enumerate()
            .map(|(index, vpnid)| (index.to_string(), vpnid))
            .collect();
        Ok(())
    }

    fn relate_to_own_model(&mut self, content: &Value) -> bool {
        if !self.related {
            self.related = true;
            if let Some(Value::Object(instances)) = content.pointer("/Instances/Instance") {
                for (uuid, node) in instances {
                    let vpnid = node["vpnid"].as_str().unwrap_or_default();
                    if !vpnid.is_empty() {
                        self.used.push((uuid.clone(), vpnid.to_string()));
                    }
                }
            }
        }
        false
    }

    /// "enforce default when not set": the value is set as is, outside `setValue()`'s
    /// record of the initial value.
    fn set_value(&self, state: &mut FieldState, value: &str) {
        if !value.is_empty() {
            state.store(value);
            return;
        }
        let free = (1u64..)
            .find(|id| {
                let id = id.to_string();
                !self
                    .used
                    .iter()
                    .any(|(_, used)| php::loose_eq(id.as_bytes(), used.as_bytes()))
            })
            .unwrap_or(1);
        state.value = free.to_string();
    }

    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        let mut validators = self.inner.validators(state, ctx);
        let own = state.reference.rsplit('.').nth(1).unwrap_or_default();
        let taken = self.used.iter().any(|(key, used)| {
            php::loose_eq(used.as_bytes(), state.value.as_bytes()) && key != own
        });
        validators.push(Validator::Callback {
            messages: if taken {
                vec![ctx.catalog.gettext("Value should be unique").to_string()]
            } else {
                Vec::new()
            },
        });
        validators
    }
}
