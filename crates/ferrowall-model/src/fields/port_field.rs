//! `FieldTypes/PortField.php`: a port number from 1 to 65535, and with the matching
//! setters a well-known service name, a port alias or a `from-to` range.

use serde_json::Value;

use super::base_list_field::{BaseList, Choice};
use super::{setter_flag, Context, FieldState, FieldType};
use crate::php;
use crate::validation::Validator;
use crate::{Element, Error, OptionData};

/// `PortField::$wellknownservices`, in its order, each with its port.
pub(crate) const WELL_KNOWN: [(&str, u16); 50] = [
    ("afs3-fileserver", 7000),
    ("aol", 5190),
    ("auth", 113),
    ("avt-profile-1", 5004),
    ("cvsup", 5999),
    ("domain", 53),
    ("domain-s", 853),
    ("ftp", 21),
    ("hbci", 3000),
    ("http", 80),
    ("https", 443),
    ("igmpv3lite", 465),
    ("imap", 143),
    ("imaps", 993),
    ("ipsec-msft", 10000),
    ("ipsec-nat-t", 4500),
    ("isakmp", 500),
    ("l2f", 1701),
    ("ldap", 389),
    ("ldaps", 636),
    ("microsoft-ds", 445),
    ("ms-streaming", 1755),
    ("ms-wbt-server", 3389),
    ("msnp", 1863),
    ("nat-stun-port", 3478),
    ("netbios-dgm", 138),
    ("netbios-ns", 137),
    ("netbios-ssn", 139),
    ("nntp", 119),
    ("ntp", 123),
    ("openvpn", 1194),
    ("pop3", 110),
    ("pop3s", 995),
    ("pptp", 1723),
    ("radius", 1812),
    ("radius-acct", 1813),
    ("rfb", 5900),
    ("sip", 5060),
    ("sip-tls", 5061),
    ("smtp", 25),
    ("snmp", 161),
    ("snmptrap", 162),
    ("ssh", 22),
    ("submission", 587),
    ("submissions", 465),
    ("telnet", 23),
    ("teredo", 3544),
    ("tftp", 69),
    ("urd", 465),
    ("wins", 1512),
];

/// `any` and every well-known service name.
fn selectable_services() -> impl Iterator<Item = &'static str> {
    std::iter::once("any").chain(WELL_KNOWN.iter().map(|(name, _)| *name))
}

#[derive(Debug, Clone, Default)]
pub(super) struct PortField {
    list: BaseList,
    well_known: bool,
    ranges: bool,
    aliases: bool,
    /// The aliases `Util::isPortAlias()` accepts: type `port`, with content.
    port_aliases: Vec<String>,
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

    /// Read for every port field built (two per rule): the alias section's own path, not a
    /// search of the whole document.
    fn bind(&mut self, ctx: &Context) {
        self.port_aliases = ctx
            .document
            .find("OPNsense/Firewall/Alias/aliases/alias")
            .into_iter()
            .filter(|alias| alias.child("type").map(Element::text).as_deref() == Some("port"))
            .filter(|alias| {
                alias
                    .child("content")
                    .is_some_and(|content| !content.text().is_empty())
            })
            .filter_map(|alias| alias.child("name").map(Element::text))
            .collect();
    }

    /// 26.7.10: a port alias's name is kept as it is (`Util::isPortAlias()` first), so an
    /// alias named like a service in another case isn't lowered to the service.
    fn set_value(&self, state: &mut FieldState, value: &str) {
        if self.port_aliases.iter().any(|alias| alias == value) {
            state.store(value);
            return;
        }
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
            message.push_str(
                &gettext("A service name is also possible (%s).").replacen(
                    "%s",
                    &WELL_KNOWN
                        .iter()
                        .map(|(name, _)| *name)
                        .collect::<Vec<_>>()
                        .join(", "),
                    1,
                ),
            );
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

    #[test]
    fn a_port_alias_named_like_a_service_keeps_its_case() {
        // 26.7.10 setValue(): `Util::isPortAlias($value)` first; AliasNameField refuses only
        // the exact (lower case) service names, so "HTTPS" can be a port alias.
        let document = Document::parse(
            "<opnsense><OPNsense><Firewall><Alias><aliases>\
             <alias uuid='1'><name>HTTPS</name><type>port</type><content>443\n8443</content></alias>\
             <alias uuid='2'><name>Ssh</name><type>port</type><content></content></alias>\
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
        let mut field = PortField {
            well_known: true,
            aliases: true,
            ..PortField::default()
        };
        field.bind(&ctx);
        let set = |value: &str| {
            let mut state =
                crate::fields::Field::new(r"OPNsense\Base\FieldTypes\PortField", "port", "port")
                    .unwrap()
                    .state;
            field.set_value(&mut state, value);
            state.value
        };
        assert_eq!(set("HTTPS"), "HTTPS");
        // an empty port alias isn't one (isPortAlias wants content); nor is another case
        assert_eq!(set("Ssh"), "ssh");
        assert_eq!(set("Https"), "https");
        assert_eq!(set("https"), "https");
    }
}
