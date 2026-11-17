//! `FieldTypes/PortField.php`: a port number from 1 to 65535, and with the matching
//! setters a well-known service name, a port alias or a `from-to` range.

use serde_json::Value;

use super::base_list_field::{BaseList, Choice};
use super::{setter_flag, Context, FieldState, FieldType};
use crate::php;
use crate::validation::Validator;
use crate::{Element, Error, OptionData};

/// `PortField::$wellknownservices`, in its order.
const WELL_KNOWN: [&str; 46] = [
    "afs3-fileserver",
    "aol",
    "auth",
    "avt-profile-1",
    "cvsup",
    "domain",
    "ftp",
    "hbci",
    "http",
    "https",
    "igmpv3lite",
    "imap",
    "imaps",
    "ipsec-msft",
    "ipsec-nat-t",
    "isakmp",
    "l2f",
    "ldap",
    "microsoft-ds",
    "ms-streaming",
    "ms-wbt-server",
    "msnp",
    "nat-stun-port",
    "netbios-dgm",
    "netbios-ns",
    "netbios-ssn",
    "nntp",
    "ntp",
    "openvpn",
    "pop3",
    "pop3s",
    "pptp",
    "radius",
    "radius-acct",
    "rfb",
    "sip",
    "smtp",
    "snmp",
    "snmptrap",
    "ssh",
    "submission",
    "telnet",
    "teredo",
    "tftp",
    "urd",
    "wins",
];

/// `['any'] + array_keys(self::$wellknownservices)`: the union keeps `any` at key 0 and so
/// drops the first service name.
fn selectable_services() -> impl Iterator<Item = &'static str> {
    std::iter::once("any").chain(WELL_KNOWN.iter().skip(1).copied())
}

#[derive(Debug, Clone, Default)]
pub(super) struct PortField {
    list: BaseList,
    well_known: bool,
    ranges: bool,
    aliases: bool,
}

impl PortField {
    /// The names of the port aliases (`Alias::getCachedData()`, type `port`).
    fn port_aliases(ctx: &Context) -> Vec<String> {
        ctx.document
            .find("//OPNsense/Firewall/Alias/aliases/alias")
            .into_iter()
            .filter(|alias| alias.child("type").map(Element::text).as_deref() == Some("port"))
            .filter_map(|alias| alias.child("name").map(Element::text))
            .collect()
    }

    /// The option keys `actionPostLoadingEvent()` builds, in order.
    fn options(&self, ctx: &Context) -> Vec<(String, Choice)> {
        let mut keys: Vec<String> = Vec::new();
        if self.well_known {
            keys.extend(selectable_services().map(String::from));
        }
        if self.aliases {
            keys.extend(PortField::port_aliases(ctx));
        }
        keys.extend((1..=65535).map(|port: u32| port.to_string()));
        keys.into_iter()
            .map(|key| (key.clone(), Choice::Label(key)))
            .collect()
    }

    fn is_option(&self, item: &str, aliases: &[String]) -> bool {
        let number = item
            .parse::<u32>()
            .is_ok_and(|port| (1..=65535).contains(&port) && port.to_string() == item);
        number
            || (self.well_known && selectable_services().any(|service| service == item))
            || (self.aliases && aliases.iter().any(|alias| alias == item))
            || (self.ranges && is_range(item))
    }
}

/// The ranges `getValidators()` adds to the options: `from-to`, both from 1 to 65535 as
/// `FILTER_VALIDATE_INT` reads them, `from` below `to`.
fn is_range(item: &str) -> bool {
    let parts: Vec<&str> = item.split('-').collect();
    let [from, to] = parts.as_slice() else {
        return false;
    };
    let bound = |text: &str| {
        (text == text.trim() && php::filter_int(text))
            .then(|| text.trim().parse::<i64>().ok())
            .flatten()
            .filter(|port| (1..=65535).contains(port))
    };
    matches!((bound(from), bound(to)), (Some(from), Some(to)) if from < to)
}

impl FieldType for PortField {
    fn class(&self) -> &'static str {
        r"OPNsense\Base\FieldTypes\PortField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn configure(&mut self, setter: &str, data: &OptionData) -> Result<bool, Error> {
        let flag = match setter {
            "enablewellknown" => &mut self.well_known,
            "enableranges" => &mut self.ranges,
            "enablealias" => &mut self.aliases,
            _ => return Ok(self.list.configure(setter, data)),
        };
        *flag = setter_flag(data);
        Ok(true)
    }

    fn set_value(&self, state: &mut FieldState, value: &str) {
        let lowered = value.trim().to_ascii_lowercase();
        if self.well_known && selectable_services().any(|service| service == lowered) {
            state.store(&lowered);
        } else {
            state.store(value);
        }
    }

    /// `getNodeOptions()`: the option list only for a multiple field; otherwise the value.
    fn node_data(&self, state: &FieldState, ctx: &Context) -> Value {
        if self.list.multiple {
            self.list
                .node_options(state, &self.options(ctx), ctx.catalog)
        } else {
            Value::String(self.display(state))
        }
    }

    fn description(&self, state: &FieldState, _ctx: &Context) -> String {
        // Every option's label is its key, so the description is the value's items.
        BaseList::description(state, &[])
    }

    fn default_message(&self) -> &'static str {
        "Please specify a valid port number (1-65535)."
    }

    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        let gettext = |msgid| ctx.catalog.gettext(msgid);
        let mut message = gettext(self.default_message()).to_string();
        if self.well_known {
            message.push(' ');
            message.push_str(&gettext("A service name is also possible (%s).").replacen(
                "%s",
                &WELL_KNOWN.join(", "),
                1,
            ));
        }
        let aliases = if self.aliases {
            PortField::port_aliases(ctx)
        } else {
            Vec::new()
        };
        self.list
            .validators(state, &message, |item| self.is_option(item, &aliases))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fields::SystemFiles;
    use crate::{Backend, Document};

    #[derive(Debug)]
    struct NoConfigd;

    impl Backend for NoConfigd {
        fn configd_run(&self, action: &str) -> Result<String, Error> {
            Err(Error::Model(format!("no configd for {action}")))
        }
    }

    #[test]
    fn port_aliases_are_options_when_enabled() {
        let document = Document::parse(
            "<opnsense><OPNsense><Firewall><Alias><aliases>\
             <alias uuid='1'><name>web</name><type>port</type></alias>\
             <alias uuid='2'><name>lan</name><type>network</type></alias>\
             </aliases></Alias></Firewall></OPNsense></opnsense>",
        )
        .unwrap();
        let system = SystemFiles::default();
        let ctx = Context {
            document: &document,
            system: &system,
            backend: &NoConfigd,
            models: &crate::InstalledModels::new("/nonexistent"),
            catalog: crate::gettext::Catalog::english(),
        };
        let field = PortField {
            aliases: true,
            ..PortField::default()
        };
        let aliases = PortField::port_aliases(&ctx);
        assert_eq!(aliases, ["web"]);
        assert!(field.is_option("web", &aliases));
        assert!(!field.is_option("lan", &aliases));
    }
}
