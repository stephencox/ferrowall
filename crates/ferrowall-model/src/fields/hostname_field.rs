//! `FieldTypes/HostnameField.php`: host names or IP addresses, optionally with wildcards
//! or a zone root (`@`), one or a list.

use serde_json::Value;

use super::base_set_field::BaseSet;
use super::{setter_flag, Context, FieldState, FieldType};
use crate::php;
use crate::validation::Validator;
use crate::{Error, OptionData};

#[derive(Debug, Clone)]
pub(super) struct HostnameField {
    set: BaseSet,
    ip_allowed: bool,
    host_wildcard_allowed: bool,
    fqdn_wildcard_allowed: bool,
    zone_root_allowed: bool,
    is_dns_name: bool,
}

impl Default for HostnameField {
    fn default() -> HostnameField {
        HostnameField {
            set: BaseSet::new(false),
            ip_allowed: true,
            host_wildcard_allowed: false,
            fqdn_wildcard_allowed: false,
            zone_root_allowed: false,
            is_dns_name: false,
        }
    }
}

impl HostnameField {
    /// The callback of `getValidators()`: each item of the list on its own (26.7.11 resets
    /// `$result` per item; before, an item that matched no rule passed after a good one).
    fn first_invalid<'a>(&self, value: &'a str) -> Option<&'a str> {
        for original in self.set.items(value) {
            let mut result = false;
            let is_ip = php::filter_ip(original, true, true);
            let prefixed = (self.fqdn_wildcard_allowed && original.starts_with("*."))
                || (self.zone_root_allowed && original.starts_with("@."));
            let item = if prefixed { &original[2..] } else { original };
            let accepted = (self.zone_root_allowed && item == "@")
                || (self.host_wildcard_allowed && item == "*")
                || (self.ip_allowed && is_ip);
            if accepted {
                result = true;
            } else if php::filter_domain(item, !self.is_dns_name) {
                let has_blank_slash_or_star = item
                    .contains(|c: char| c.is_ascii_whitespace() || matches!(c, '/' | '*' | '\x0b'));
                result = !is_ip && !has_blank_slash_or_star;
            }
            if !result {
                return Some(original);
            }
        }
        None
    }
}

impl FieldType for HostnameField {
    fn class(&self) -> &'static str {
        r"OPNsense\Base\FieldTypes\HostnameField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn configure(&mut self, setter: &str, data: &OptionData) -> Result<bool, Error> {
        let flag = match setter {
            "isdnsname" => &mut self.is_dns_name,
            "ipallowed" => &mut self.ip_allowed,
            "hostwildcardallowed" => &mut self.host_wildcard_allowed,
            "fqdnwildcardallowed" => &mut self.fqdn_wildcard_allowed,
            "zonerootallowed" => &mut self.zone_root_allowed,
            _ => return Ok(self.set.configure(setter, data)),
        };
        *flag = setter_flag(data);
        Ok(true)
    }

    fn set_value(&self, state: &mut FieldState, value: &str) {
        state.store(php_trim(value));
    }

    fn node_data(&self, state: &FieldState, _ctx: &Context) -> Value {
        self.set.node_data(state)
    }

    fn default_message(&self) -> &'static str {
        "[%s] is not a valid IP address or hostname."
    }

    fn validators(&self, state: &FieldState, _ctx: &Context) -> Vec<Validator> {
        self.validators_with(state, self.default_message())
    }
}

impl HostnameField {
    /// The field's separator (`FieldSeparator`), `,` unless set.
    pub(super) fn separator(&self) -> &str {
        &self.set.separator
    }

    /// `getValidators()` with a subclass's `defaultValidationMessage()`.
    pub(super) fn validators_with(&self, state: &FieldState, default: &str) -> Vec<Validator> {
        if state.value.is_empty() {
            return Vec::new();
        }
        let messages = self
            .first_invalid(&state.value)
            .map(|item| fill(state, default, item))
            .into_iter()
            .collect();
        vec![Validator::Callback { messages }]
    }
}

/// PHP's `trim()`: spaces, tabs, newlines, carriage returns, NUL and vertical tab.
pub(crate) fn php_trim(value: &str) -> &str {
    value.trim_matches([' ', '\t', '\n', '\r', '\0', '\x0b'])
}

/// `getValidationMessage($item)`.
pub(crate) fn fill(state: &FieldState, default_message: &str, item: &str) -> String {
    let message = state.message.as_deref().unwrap_or(default_message);
    if message.matches("%s").count() == 1 {
        message.replacen("%s", item, 1)
    } else {
        message.to_string()
    }
}
