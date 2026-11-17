//! `FieldTypes/NetworkField.php`: IP addresses or networks in CIDR form, of one or both
//! families; `any` passes unless wildcards are turned off.

use std::net::IpAddr;

use serde_json::Value;

use super::base_set_field::BaseSet;
use super::hostname_field::php_trim;
use super::{setter_flag, setter_text, Context, FieldState, FieldType};
use crate::php;
use crate::validation::Validator;
use crate::{Error, OptionData};

#[derive(Debug, Clone)]
pub(super) struct NetworkField {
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
    /// `isValidInput()`.
    fn is_valid(&self, input: &str) -> bool {
        let (v4, v6) = match self.address_family.as_str() {
            "ipv4" => (true, false),
            "ipv6" => (false, true),
            _ => (true, true),
        };
        self.set.items(input).into_iter().all(|item| {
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
                if mask > limit || (self.strict && !is_subnet_strict(item)) {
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

/// `Util::isSubnetStrict()`: a valid subnet with no host bits set.
fn is_subnet_strict(network: &str) -> bool {
    let Some((address, mask)) = network.split_once('/') else {
        return false;
    };
    let Ok(address) = address.parse::<IpAddr>() else {
        return false;
    };
    if !php::ctype_digit(mask) {
        return false;
    }
    let mask = php::intval(mask);
    match address {
        IpAddr::V4(address) if mask <= 32 => {
            let bits = u32::from(address);
            mask == 32 || bits & (u32::MAX >> mask) == 0
        }
        IpAddr::V6(address) if mask <= 128 => {
            let bits = u128::from(address);
            mask == 128 || bits & (u128::MAX >> mask) == 0
        }
        _ => false,
    }
}

impl FieldType for NetworkField {
    fn class(&self) -> &'static str {
        r"OPNsense\Base\FieldTypes\NetworkField"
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
        state.store(&php_trim(value).to_ascii_lowercase());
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
