//! `Unbound/FieldTypes/UnboundInterfaceField.php`: the interfaces Unbound may listen on or
//! send from. Every interface that isn't virtual, by its description or its key in capitals,
//! then each child of the legacy `<openvpn>` section as `ovpn<s|c><vpnid>`, all in natural
//! order of their labels.

use serde_json::Value;

use super::super::base_list_field::{as_choices, labels, natcasesort, Listed, NOT_IN_LIST};
use super::super::interfaces::{config_interfaces, described, text};
use super::super::{Context, FieldState, FieldType, Scope};
use crate::validation::Validator;
use crate::{php, Element, Error, OptionData};

#[derive(Debug, Clone, Default)]
pub(super) struct UnboundInterfaceField {
    listed: Listed,
}

/// `empty($setting)` of a SimpleXMLElement: an element without children, attributes or
/// text.
fn is_empty(element: &Element) -> bool {
    element.elements().next().is_none()
        && element.attributes.is_empty()
        && element.text().is_empty()
}

/// `substr($mode, $start, $length)` of a byte string, empty past its end.
fn substr(value: &str, start: usize, length: usize) -> &str {
    let end = value.len().min(start + length);
    value.get(start.min(end)..end).unwrap_or("")
}

impl FieldType for UnboundInterfaceField {
    fn class(&self) -> &'static str {
        r"OPNsense\Unbound\FieldTypes\UnboundInterfaceField"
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
        let mut pairs: Vec<(String, String)> = config_interfaces(ctx.document)
            .into_iter()
            .filter(|(_, node)| php::empty(&text(node, "virtual")))
            .map(|(key, node)| (key.to_string(), described(key, node)))
            .collect();
        // Every child of <openvpn>, whatever its tag: `openvpn-csc` too.
        let openvpn = ctx.document.root.child("openvpn");
        for setting in openvpn.iter().flat_map(|openvpn| openvpn.elements()) {
            if is_empty(setting) {
                continue;
            }
            let mode = setting.name.as_str();
            let vpnid = text(setting, "vpnid");
            let description = text(setting, "description");
            let named = if php::empty(&description) {
                vpnid.clone()
            } else {
                description
            };
            pairs.push((
                format!("ovpn{}{vpnid}", substr(mode, 8, 1)),
                format!("OpenVPN {} ({named})", substr(mode, 8, 6)),
            ));
        }
        let mut options = labels(pairs);
        natcasesort(&mut options);
        self.listed.options = as_choices(options);
        Ok(())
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
