//! `Kea/FieldTypes/KeaStaticRoutesField.php`: DHCPv4 option 33, comma-separated pairs of a
//! destination and a router address.

use super::super::{Context, FieldState, FieldType};
use crate::fields::hostname_field::php_trim;
use crate::firewall::util::is_ip_address;
use crate::validation::Validator;
use crate::{Error, OptionData};

#[derive(Debug, Clone, Default)]
pub(super) struct KeaStaticRoutesField;

impl FieldType for KeaStaticRoutesField {
    fn class(&self) -> &'static str {
        r"OPNsense\Kea\FieldTypes\KeaStaticRoutesField"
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
            .gettext("Entry \"%s,%s\" is not a valid dest-ip,router-ip pair.");
        let entries: Vec<&str> = state.value.split(',').map(php_trim).collect();
        let messages = entries
            .chunks(2)
            .filter_map(|pair| {
                let destination = pair.first().copied().unwrap_or_default();
                let router = pair.get(1).copied().unwrap_or_default();
                (!is_ip_address(destination) || !is_ip_address(router))
                    .then(|| crate::php::sprintf(format, &[destination, router]))
            })
            .collect();
        vec![Validator::Callback { messages }]
    }
}
