//! `Kea/FieldTypes/KeaClasslessStaticRouteField.php`: DHCPv4 option 121, comma-separated
//! `network - router` pairs, both IPv4, the network without host bits.

use super::super::{Context, FieldState, FieldType};
use crate::fields::hostname_field::php_trim;
use crate::firewall::util::{is_ipv4_address, is_subnet_strict};
use crate::validation::Validator;
use crate::{Error, OptionData};

#[derive(Debug, Clone, Default)]
pub(super) struct KeaClasslessStaticRouteField;

impl FieldType for KeaClasslessStaticRouteField {
    fn class(&self) -> &'static str {
        r"OPNsense\Kea\FieldTypes\KeaClasslessStaticRouteField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn configure(&mut self, _setter: &str, _data: &OptionData) -> Result<bool, Error> {
        Ok(false)
    }

    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        if state.value.is_empty() {
            return Vec::new();
        }
        let format = ctx
            .catalog
            .gettext("Entry \"%s,%s\" is not a valid dest_net - router_ip pair.");
        let messages = state
            .value
            .split(',')
            .filter_map(|item| {
                let entries: Vec<&str> = item.split('-').map(php_trim).collect();
                let valid = match entries.as_slice() {
                    [network, router] => {
                        is_subnet_strict(network)
                            && is_ipv4_address(network.split('/').next().unwrap_or_default())
                            && is_ipv4_address(router)
                    }
                    _ => false,
                };
                let network = entries.first().copied().unwrap_or_default();
                let router = entries.get(1).copied().unwrap_or_default();
                (!valid).then(|| crate::php::sprintf(format, &[network, router]))
            })
            .collect();
        vec![Validator::Callback { messages }]
    }
}
