//! `Interfaces/FieldTypes/VlanInterfaceField.php`: the devices a VLAN may be built on.
//!
//! Those `interface list ifconfig` reports that aren't VLANs, QinQs, loopbacks, `enc`,
//! `pflog`, `pfsync`, bridges or point-to-point, then the model's own VLANs, applied or not.
//! PHP builds the list once (a static) when the model first loads, so a VLAN added later in
//! the same request isn't in it.

use serde_json::Value;

use super::super::base_list_field::{Choice, Listed, NOT_IN_LIST};
use super::super::{Context, FieldState, FieldType, Scope};
use super::{config_interfaces, described, ifconfig, json_empty, text};
use crate::validation::Validator;
use crate::{php, Error, OptionData};

#[derive(Debug, Clone, Default)]
pub(super) struct VlanInterfaceField {
    listed: Listed,
    /// Each device's interface description, for the `[…]` after its label.
    names: Vec<(String, String)>,
    /// `gettext('%s (Tag: %s, Parent: %s)%s')`, kept for the model's own VLANs.
    vlan_label: String,
    related: bool,
}

const SKIPPED: [&str; 6] = ["qinq", "lo", "enc", "pflog", "pfsync", "bridge"];

impl VlanInterfaceField {
    fn named(&self, device: &str) -> String {
        self.names
            .iter()
            .find(|(key, name)| key == device && !name.is_empty())
            .map(|(_, name)| format!(" [{name}]"))
            .unwrap_or_default()
    }

    fn push(&mut self, key: String, label: String) {
        match self
            .listed
            .options
            .iter_mut()
            .find(|(existing, _)| *existing == key)
        {
            Some(entry) => entry.1 = Choice::Label(label),
            None => self.listed.options.push((key, Choice::Label(label))),
        }
    }
}

impl FieldType for VlanInterfaceField {
    fn class(&self) -> &'static str {
        r"OPNsense\Interfaces\FieldTypes\VlanInterfaceField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn configure(&mut self, setter: &str, data: &OptionData) -> Result<bool, Error> {
        Ok(self.listed.list.configure(setter, data))
    }

    fn post_load(
        &mut self,
        _state: &mut FieldState,
        ctx: &Context,
        _scope: Scope,
    ) -> Result<(), Error> {
        self.names = config_interfaces(ctx.document)
            .into_iter()
            .map(|(key, node)| (text(node, "if"), described(key, node)))
            .collect();
        self.vlan_label = ctx
            .catalog
            .gettext("%s (Tag: %s, Parent: %s)%s")
            .to_string();
        let answer = ctx.backend.configd_run("interface list ifconfig")?;
        self.listed.options.clear();
        for (device, details) in ifconfig(&answer) {
            let point_to_point = details["flags"]
                .as_array()
                .is_some_and(|flags| flags.iter().any(|flag| flag == "pointopoint"));
            if SKIPPED.iter().any(|prefix| device.starts_with(prefix)) || point_to_point {
                continue;
            }
            if !json_empty(&details["vlan"]) {
                continue;
            }
            let mac = details["macaddr"].as_str().unwrap_or_default();
            let label = format!("{device} ({mac}){}", self.named(&device));
            self.push(device, label);
        }
        Ok(())
    }

    /// "append not yet applied vlan interfaces", from the model's items as loaded.
    fn relate_to_own_model(&mut self, content: &Value) -> bool {
        if self.related {
            return false;
        }
        self.related = true;
        let Some(Value::Object(vlans)) = content.get("vlan") else {
            return false;
        };
        for vlan in vlans.values() {
            let field = |name: &str| vlan[name].as_str().unwrap_or_default().to_string();
            let device = field("vlanif");
            if device.starts_with("qinq") {
                continue;
            }
            let label = php::sprintf(
                &self.vlan_label,
                &[&device, &field("tag"), &field("if"), &self.named(&device)],
            );
            self.push(device, label);
        }
        false
    }

    fn node_data(&self, state: &FieldState, ctx: &Context) -> Value {
        self.listed.node_data(state, ctx.catalog)
    }

    fn description(&self, state: &FieldState, _ctx: &Context) -> String {
        self.listed.description(state)
    }

    fn default_message(&self) -> &'static str {
        NOT_IN_LIST
    }

    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        self.listed
            .validators(state, ctx.catalog.gettext(self.default_message()))
    }
}
