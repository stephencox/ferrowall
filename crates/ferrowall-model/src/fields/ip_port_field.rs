//! `FieldTypes/IPPortField.php`: `address:port`, `[ipv6]:port`, optionally a host name
//! or no port, one or a list.

use std::sync::LazyLock;

use serde_json::Value;

use super::base_set_field::BaseSet;
use super::hostname_field::php_trim;
use super::{setter_flag, setter_text, Context, FieldState, FieldType, SystemFiles};
use crate::php;
use crate::validation::Validator;
use crate::{Error, OptionData};

#[derive(Debug, Clone)]
pub(super) struct IPPortField {
    set: BaseSet,
    address_family: String,
    port_optional: bool,
    hostname_allowed: bool,
}

impl Default for IPPortField {
    fn default() -> IPPortField {
        IPPortField {
            set: BaseSet::new(false),
            address_family: String::new(),
            port_optional: false,
            hostname_allowed: false,
        }
    }
}

/// `preg_split('/\[([^\]]+)\]/', $value, -1, PREG_SPLIT_DELIM_CAPTURE | PREG_SPLIT_NO_EMPTY)`.
fn split_brackets(value: &str) -> Vec<&str> {
    static BRACKETS: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"\[([^\]]+)\]").expect("the pattern is valid"));
    let mut parts = Vec::new();
    let mut last = 0;
    for found in BRACKETS.captures_iter(value) {
        let whole = found.get(0).expect("a match has group 0");
        parts.push(&value[last..whole.start()]);
        parts.push(found.get(1).map_or("", |inner| inner.as_str()));
        last = whole.end();
    }
    parts.push(&value[last..]);
    parts.retain(|part| !part.is_empty());
    parts
}

impl IPPortField {
    fn item_is_valid(&self, item: &str, system: &SystemFiles) -> bool {
        let family = self.address_family.as_str();
        let parts: Vec<&str> = item.split(':').collect();
        let is_v4 = |text: &str| php::filter_ip(text, true, false);
        let is_v6 = |text: &str| php::filter_ip(text, false, true);
        let host = |text: &str| php::filter_domain(text, true);
        if family == "ipv4" || family.is_empty() {
            if parts.len() == 2 && is_v4(parts[0]) && is_port(parts[1], system) {
                return true;
            }
            if self.port_optional && is_v4(item) {
                return true;
            }
        }
        if self.hostname_allowed {
            if parts.len() == 2 && is_port(parts[1], system) && host(parts[0]) {
                return true;
            }
            if self.port_optional && host(item) {
                return true;
            }
        }
        if family == "ipv6" || family.is_empty() {
            let parts = split_brackets(item);
            if parts.len() == 2
                && is_v6(parts[0])
                && parts[1].contains(':')
                && is_port(parts[1].trim_matches([':', ' ']), system)
            {
                return true;
            }
            if self.port_optional && is_v6(item) {
                return true;
            }
        }
        false
    }
}

/// `Util::isPort()`: one port or a `from:to` range, each a number from 1 to 65535 or a
/// service name from `/etc/services`.
pub(crate) fn is_port(text: &str, system: &SystemFiles) -> bool {
    let ports: Vec<&str> = text.split(':').collect();
    let all_valid = ports.iter().all(|port| {
        let number = php::ctype_digit(port)
            && php::filter_int(port)
            && port
                .parse::<u32>()
                .is_ok_and(|port| (1..=65535).contains(&port));
        number || is_service_name(port, system)
    });
    all_valid && ports.len() <= 2
}

/// `Util::getservbyname()`: every name and alias in `/etc/services`, as its `preg_split`
/// reads the lines.
fn is_service_name(name: &str, system: &SystemFiles) -> bool {
    system
        .services()
        .split('\n')
        .filter(|line| line.len() > 1 && !line.starts_with('#'))
        .any(|line| {
            php::split_whitespace_runs(line)
                .into_iter()
                .enumerate()
                .take_while(|(_, token)| !token.starts_with('#'))
                .any(|(index, token)| index != 1 && token == name)
        })
}

impl FieldType for IPPortField {
    fn class(&self) -> &'static str {
        r"OPNsense\Base\FieldTypes\IPPortField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn configure(&mut self, setter: &str, data: &OptionData) -> Result<bool, Error> {
        match setter {
            "addressfamily" => {
                self.address_family = setter_text(data).to_ascii_lowercase().trim().to_string()
            }
            "portoptional" => self.port_optional = setter_flag(data),
            "hostnameallowed" => self.hostname_allowed = setter_flag(data),
            _ => return Ok(self.set.configure(setter, data)),
        }
        Ok(true)
    }

    fn set_value(&self, state: &mut FieldState, value: &str) {
        state.store(php_trim(value));
    }

    fn node_data(&self, state: &FieldState, _ctx: &Context) -> Value {
        self.set.node_data(state)
    }

    fn default_message(&self) -> &'static str {
        "Invalid IP-port combination."
    }

    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        if state.value.is_empty() {
            return Vec::new();
        }
        let message = state.validation_message(ctx.catalog.gettext(self.default_message()));
        let messages = self
            .set
            .items(&state.value)
            .into_iter()
            .find(|item| !self.item_is_valid(item, ctx.system))
            .map(|item| format!("\"{item}\" is invalid. {message}"))
            .into_iter()
            .collect();
        vec![Validator::Callback { messages }]
    }
}
