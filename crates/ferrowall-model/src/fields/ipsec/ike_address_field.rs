//! `IPsec/FieldTypes/IKEAddressField.php`: a connection's local or remote addresses, each a
//! hostname, an address or a subnet, separated by commas.

use serde_json::{json, Value};

use super::super::base_field::php_array;
use super::super::{Context, FieldState, FieldType};
use crate::firewall::util::{is_domain, is_ip_address, is_subnet};
use crate::php;
use crate::validation::Validator;

#[derive(Debug, Clone, Default)]
pub(super) struct IKEAddressField;

impl FieldType for IKEAddressField {
    fn class(&self) -> &'static str {
        r"OPNsense\IPsec\FieldTypes\IKEAddressField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    /// Every entry, selected.
    fn node_data(&self, state: &FieldState, _ctx: &Context) -> Value {
        let mut entries: Vec<(String, Value)> = Vec::new();
        for net in state.value.split(',') {
            let entry = json!({"value": net, "selected": 1});
            match entries.iter_mut().find(|(key, _)| key == net) {
                Some(existing) => existing.1 = entry,
                None => entries.push((net.to_string(), entry)),
            }
        }
        php_array(entries)
    }

    /// `$this->internalValue != null`: an empty value isn't checked.
    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        if state.value.is_empty() {
            return Vec::new();
        }
        let messages = state
            .value
            .split(',')
            .filter(|entry| !(is_ip_address(entry) || is_subnet(entry) || is_domain(entry)))
            .map(|entry| {
                php::sprintf(
                    ctx.catalog
                        .gettext("Entry \"%s\" is not a valid hostname, IP address or range."),
                    &[entry],
                )
            })
            .collect();
        vec![Validator::Callback { messages }]
    }
}
