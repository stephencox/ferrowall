//! `FieldTypes/NetworkField.php`: IP addresses or networks in CIDR form, of one or both
//! families; `any` passes unless wildcards are turned off.

use serde_json::Value;

use super::base_set_field::BaseSet;
use super::hostname_field::php_trim;
use super::{setter_flag, setter_text, Context, FieldState, FieldType};
use crate::php;
use crate::validation::Validator;
use crate::{Error, OptionData};

/// Which class a network field is: the base one, or one of Dnsmasq's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Variant {
    Plain,
    /// `Dnsmasq\FieldTypes\RangeAddressField`: a partial IPv6 address (`::10`) is valid
    /// when a network in front of it would make it one.
    Range,
    /// `Dnsmasq\FieldTypes\DomainIPField`: `!` sets nothing, and a stored legacy
    /// `address#port@source` fills its siblings.
    DomainIp,
}

#[derive(Debug, Clone)]
pub(super) struct NetworkField {
    variant: Variant,
    set: BaseSet,
    net_mask_required: bool,
    net_mask_allowed: bool,
    wildcard_enabled: bool,
    address_family: String,
    strict: bool,
}

impl Default for NetworkField {
    fn default() -> NetworkField {
        NetworkField {
            variant: Variant::Plain,
            set: BaseSet::new(false),
            net_mask_required: false,
            net_mask_allowed: true,
            wildcard_enabled: true,
            address_family: String::new(),
            strict: false,
        }
    }
}

impl NetworkField {
    pub(super) fn of(variant: Variant) -> NetworkField {
        NetworkField {
            variant,
            ..NetworkField::default()
        }
    }

    /// `isValidInput()`.
    fn is_valid(&self, input: &str) -> bool {
        let (v4, v6) = match self.address_family.as_str() {
            "ipv4" => (true, false),
            "ipv6" => (false, true),
            _ => (true, true),
        };
        self.set.items(input).into_iter().all(|item| {
            if self.variant == Variant::Range && item.starts_with("::") {
                return php::filter_ip(&format!("2000{item}"), false, true);
            }
            let address = if item.contains('/') {
                if !self.net_mask_allowed {
                    return false;
                }
                let parts: Vec<&str> = item.split('/').collect();
                if parts.len() > 2 || !php::ctype_digit(parts[1]) {
                    return false;
                }
                let mask = php::intval(parts[1]);
                let limit = if parts[0].contains(':') { 128 } else { 32 };
                if mask > limit || (self.strict && !php::is_subnet_strict(item)) {
                    return false;
                }
                parts[0]
            } else if self.net_mask_required {
                return false;
            } else {
                item
            };
            php::filter_ip(address, v4, v6)
        })
    }
}

impl FieldType for NetworkField {
    fn class(&self) -> &'static str {
        match self.variant {
            Variant::Plain => r"OPNsense\Base\FieldTypes\NetworkField",
            Variant::Range => r"OPNsense\Dnsmasq\FieldTypes\RangeAddressField",
            Variant::DomainIp => r"OPNsense\Dnsmasq\FieldTypes\DomainIPField",
        }
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn configure(&mut self, setter: &str, data: &OptionData) -> Result<bool, Error> {
        match setter {
            "netmaskrequired" => self.net_mask_required = setter_flag(data),
            "netmaskallowed" => self.net_mask_allowed = setter_flag(data),
            "wildcardenabled" => self.wildcard_enabled = setter_flag(data),
            "strict" => self.strict = setter_flag(data),
            "addressfamily" => self.address_family = setter_text(data).trim().to_ascii_lowercase(),
            _ => return Ok(self.set.configure(setter, data)),
        }
        Ok(true)
    }

    fn set_value(&self, state: &mut FieldState, value: &str) {
        // DomainIPField: `$value == '!'` sets nothing.
        let value = if self.variant == Variant::DomainIp && value == "!" {
            ""
        } else {
            value
        };
        state.store(&php_trim(value).to_ascii_lowercase());
    }

    /// DomainIPField's `setValue()` of the stored XML: `address#port@source` (a `#` or `@`
    /// after the second character) sets the item's `srcip` and `port` and keeps the address;
    /// anything else, `!` included, is taken as it is.
    fn load(&self, state: &mut FieldState, stored: &[&crate::Element]) {
        let Some(first) = stored.first() else {
            return;
        };
        let text = first.text();
        let legacy = |mark: char| text.find(mark).is_some_and(|at| at > 1);
        if self.variant != Variant::DomainIp || !(legacy('#') || legacy('@')) {
            state.store(&php_trim(&text).to_ascii_lowercase());
            return;
        }
        let mut parts = text.splitn(2, '@');
        let address = parts.next().unwrap_or_default();
        if let Some(source) = parts.next() {
            // explode("@") keeps only the second part.
            let source = source.split('@').next().unwrap_or_default();
            state.assigns.push(("srcip".into(), source.to_string()));
        }
        let mut parts = address.splitn(2, '#');
        let address = parts.next().unwrap_or_default();
        if let Some(port) = parts.next() {
            let port = port.split('#').next().unwrap_or_default();
            state.assigns.push(("port".into(), port.to_string()));
        }
        state.store(&php_trim(address).to_ascii_lowercase());
    }

    fn node_data(&self, state: &FieldState, _ctx: &Context) -> Value {
        self.set.node_data(state)
    }

    fn default_message(&self) -> &'static str {
        "Please specify a valid network segment or IP address."
    }

    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        if state.value.is_empty() || (state.value == "any" && self.wildcard_enabled) {
            return Vec::new();
        }
        let valid = self.is_valid(&state.value);
        vec![Validator::Callback {
            messages: if valid {
                Vec::new()
            } else {
                vec![state.validation_message(ctx.catalog.gettext(self.default_message()))]
            },
        }]
    }
}
