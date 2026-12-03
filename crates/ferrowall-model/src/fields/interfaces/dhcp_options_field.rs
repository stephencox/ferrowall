//! The DHCP client option fields of `NetworkInterface` (26.7.10): `Dhcp4SendOptionsField`,
//! `Dhcp4RequestOptionsField`, `Dhcp6SendOptionsField` and `Dhcp6RequestOptionsField`. Each is a
//! text field whose lines must each name a known option (with acceptable parameters), each
//! bad line a message of its own.

use regex::Regex;
use std::sync::LazyLock;

use super::super::text_field::TextField;
use super::super::{Context, FieldState, FieldType};
use crate::validation::Validator;
use crate::{php, Error, OptionData};

/// `Dhcp4SendOptionsField::$validoptions`'s names (dhclient's tables.c).
const DHCP4_SEND: &[&str] = &[
    "subnet-mask",
    "time-offset",
    "routers",
    "time-servers",
    "ien116-name-servers",
    "domain-name-servers",
    "log-servers",
    "cookie-servers",
    "lpr-servers",
    "impress-servers",
    "resource-location-servers",
    "host-name",
    "boot-size",
    "merit-dump",
    "domain-name",
    "swap-server",
    "root-path",
    "extensions-path",
    "ip-forwarding",
    "non-local-source-routing",
    "policy-filter",
    "max-dgram-reassembly",
    "default-ip-ttl",
    "path-mtu-aging-timeout",
    "path-mtu-plateau-table",
    "interface-mtu",
    "all-subnets-local",
    "broadcast-address",
    "perform-mask-discovery",
    "mask-supplier",
    "router-discovery",
    "router-solicitation-address",
    "static-routes",
    "trailer-encapsulation",
    "arp-cache-timeout",
    "ieee802-3-encapsulation",
    "default-tcp-ttl",
    "tcp-keepalive-interval",
    "tcp-keepalive-garbage",
    "nis-domain",
    "nis-servers",
    "ntp-servers",
    "vendor-encapsulated-options",
    "netbios-name-servers",
    "netbios-dd-server",
    "netbios-node-type",
    "netbios-scope",
    "font-servers",
    "x-display-manager",
    "dhcp-requested-address",
    "dhcp-lease-time",
    "dhcp-option-overload",
    "dhcp-message-type",
    "dhcp-server-identifier",
    "dhcp-parameter-request-list",
    "dhcp-message",
    "dhcp-max-message-size",
    "dhcp-renewal-time",
    "dhcp-rebinding-time",
    "dhcp-class-identifier",
    "dhcp-client-identifier",
    "option-62",
    "option-63",
    "nisplus-domain",
    "nisplus-servers",
    "tftp-server-name",
    "bootfile-name",
    "mobile-ip-home-agent",
    "smtp-server",
    "pop-server",
    "nntp-server",
    "www-server",
    "finger-server",
    "irc-server",
    "streettalk-server",
    "streettalk-directory-assistance-server",
    "user-class",
    "option-78",
    "option-79",
    "option-80",
    "option-81",
    "option-82",
    "option-83",
    "option-84",
    "nds-servers",
    "nds-tree-name",
    "nds-context",
    "option-88",
    "option-89",
    "option-90",
    "option-91",
    "option-92",
    "option-93",
    "option-94",
    "option-95",
    "option-96",
    "option-97",
    "option-98",
    "option-99",
    "option-100",
    "option-101",
    "option-102",
    "option-103",
    "option-104",
    "option-105",
    "option-106",
    "option-107",
    "option-108",
    "option-109",
    "option-110",
    "option-111",
    "option-112",
    "option-113",
    "url",
    "option-115",
    "option-116",
    "option-117",
    "option-118",
    "domain-search",
    "option-120",
    "classless-routes",
    "option-122",
    "option-123",
    "option-124",
    "option-125",
    "option-126",
    "option-127",
    "option-128",
    "option-129",
    "option-130",
    "option-131",
    "option-132",
    "option-133",
    "option-134",
    "option-135",
    "option-136",
    "option-137",
    "option-138",
    "option-139",
    "option-140",
    "option-141",
    "option-142",
    "option-143",
    "option-144",
    "option-145",
    "option-146",
    "option-147",
    "option-148",
    "option-149",
    "option-150",
    "option-151",
    "option-152",
    "option-153",
    "option-154",
    "option-155",
    "option-156",
    "option-157",
    "option-158",
    "option-159",
    "option-160",
    "option-161",
    "option-162",
    "option-163",
    "option-164",
    "option-165",
    "option-166",
    "option-167",
    "option-168",
    "option-169",
    "option-170",
    "option-171",
    "option-172",
    "option-173",
    "option-174",
    "option-175",
    "option-176",
    "option-177",
    "option-178",
    "option-179",
    "option-180",
    "option-181",
    "option-182",
    "option-183",
    "option-184",
    "option-185",
    "option-186",
    "option-187",
    "option-188",
    "option-189",
    "option-190",
    "option-191",
    "option-192",
    "option-193",
    "option-194",
    "option-195",
    "option-196",
    "option-197",
    "option-198",
    "option-199",
    "option-200",
    "option-201",
    "option-202",
    "option-203",
    "option-204",
    "option-205",
    "option-206",
    "option-207",
    "option-208",
    "option-209",
    "option-210",
    "option-211",
    "option-212",
    "option-213",
    "option-214",
    "option-215",
    "option-216",
    "option-217",
    "option-218",
    "option-219",
    "option-220",
    "option-221",
    "option-222",
    "option-223",
    "option-224",
    "option-225",
    "option-226",
    "option-227",
    "option-228",
    "option-229",
    "option-230",
    "option-231",
    "option-232",
    "option-233",
    "option-234",
    "option-235",
    "option-236",
    "option-237",
    "option-238",
    "option-239",
    "option-240",
    "option-241",
    "option-242",
    "option-243",
    "option-244",
    "option-245",
    "option-246",
    "option-247",
    "option-248",
    "option-249",
    "option-250",
    "option-251",
    "option-252",
    "option-253",
    "option-254",
];

/// `Dhcp4RequestOptionsField::$validoptions`.
const DHCP4_REQUEST: &[&str] = &[
    "subnet-mask",
    "time-offset",
    "routers",
    "time-servers",
    "ien116-name-servers",
    "domain-name-servers",
    "log-servers",
    "cookie-servers",
    "lpr-servers",
    "impress-servers",
    "resource-location-servers",
    "host-name",
    "boot-size",
    "merit-dump",
    "domain-name",
    "swap-server",
    "root-path",
    "extensions-path",
    "ip-forwarding",
    "non-local-source-routing",
    "policy-filter",
    "max-dgram-reassembly",
    "default-ip-ttl",
    "path-mtu-aging-timeout",
    "path-mtu-plateau-table",
    "interface-mtu",
    "all-subnets-local",
    "broadcast-address",
    "perform-mask-discovery",
    "mask-supplier",
    "router-discovery",
    "router-solicitation-address",
    "static-routes",
    "trailer-encapsulation",
    "arp-cache-timeout",
    "ieee802-3-encapsulation",
    "default-tcp-ttl",
    "tcp-keepalive-interval",
    "tcp-keepalive-garbage",
    "nis-domain",
    "nis-servers",
    "ntp-servers",
    "vendor-encapsulated-options",
    "netbios-name-servers",
    "netbios-dd-server",
    "netbios-node-type",
    "netbios-scope",
    "font-servers",
    "x-display-manager",
    "dhcp-requested-address",
    "dhcp-lease-time",
    "dhcp-option-overload",
    "dhcp-message-type",
    "dhcp-server-identifier",
    "dhcp-parameter-request-list",
    "dhcp-message",
    "dhcp-max-message-size",
    "dhcp-renewal-time",
    "dhcp-rebinding-time",
    "dhcp-class-identifier",
    "dhcp-client-identifier",
    "option-62",
    "option-63",
    "nisplus-domain",
    "nisplus-servers",
    "tftp-server-name",
    "bootfile-name",
    "mobile-ip-home-agent",
    "smtp-server",
    "pop-server",
    "nntp-server",
    "www-server",
    "finger-server",
    "irc-server",
    "streettalk-server",
    "streettalk-directory-assistance-server",
    "user-class",
    "option-78",
    "option-79",
    "option-80",
    "option-81",
    "option-82",
    "option-83",
    "option-84",
    "nds-servers",
    "nds-tree-name",
    "nds-context",
    "option-88",
    "option-89",
    "option-90",
    "option-91",
    "option-92",
    "option-93",
    "option-94",
    "option-95",
    "option-96",
    "option-97",
    "option-98",
    "option-99",
    "option-100",
    "option-101",
    "option-102",
    "option-103",
    "option-104",
    "option-105",
    "option-106",
    "option-107",
    "option-108",
    "option-109",
    "option-110",
    "option-111",
    "option-112",
    "option-113",
    "url",
    "option-115",
    "option-116",
    "option-117",
    "option-118",
    "domain-search",
    "option-120",
    "classless-routes",
    "option-122",
    "option-123",
    "option-124",
    "option-125",
    "option-126",
    "option-127",
    "option-128",
    "option-129",
    "option-130",
    "option-131",
    "option-132",
    "option-133",
    "option-134",
    "option-135",
    "option-136",
    "option-137",
    "option-138",
    "option-139",
    "option-140",
    "option-141",
    "option-142",
    "option-143",
    "option-144",
    "option-145",
    "option-146",
    "option-147",
    "option-148",
    "option-149",
    "option-150",
    "option-151",
    "option-152",
    "option-153",
    "option-154",
    "option-155",
    "option-156",
    "option-157",
    "option-158",
    "option-159",
    "option-160",
    "option-161",
    "option-162",
    "option-163",
    "option-164",
    "option-165",
    "option-166",
    "option-167",
    "option-168",
    "option-169",
    "option-170",
    "option-171",
    "option-172",
    "option-173",
    "option-174",
    "option-175",
    "option-176",
    "option-177",
    "option-178",
    "option-179",
    "option-180",
    "option-181",
    "option-182",
    "option-183",
    "option-184",
    "option-185",
    "option-186",
    "option-187",
    "option-188",
    "option-189",
    "option-190",
    "option-191",
    "option-192",
    "option-193",
    "option-194",
    "option-195",
    "option-196",
    "option-197",
    "option-198",
    "option-199",
    "option-200",
    "option-201",
    "option-202",
    "option-203",
    "option-204",
    "option-205",
    "option-206",
    "option-207",
    "option-208",
    "option-209",
    "option-210",
    "option-211",
    "option-212",
    "option-213",
    "option-214",
    "option-215",
    "option-216",
    "option-217",
    "option-218",
    "option-219",
    "option-220",
    "option-221",
    "option-222",
    "option-223",
    "option-224",
    "option-225",
    "option-226",
    "option-227",
    "option-228",
    "option-229",
    "option-230",
    "option-231",
    "option-232",
    "option-233",
    "option-234",
    "option-235",
    "option-236",
    "option-237",
    "option-238",
    "option-239",
    "option-240",
    "option-241",
    "option-242",
    "option-243",
    "option-244",
    "option-245",
    "option-246",
    "option-247",
    "option-248",
    "option-249",
    "option-250",
    "option-251",
    "option-252",
    "option-253",
    "option-254",
];

/// `Dhcp6SendOptionsField::$validoptions`: each option's parameter pattern.
const DHCP6_SEND: &[(&str, &str)] = &[
    ("authentication", r"(?i)^[a-z0-9_-]+\z"),
    ("ia-pd", r"(?i)^[0-9]+\z"),
    ("ia-na", r"(?i)^[0-9]+\z"),
    (
        "raw-option",
        r"(?i)^[0-9]+\s+([0-9a-f]{2}:)+([0-9a-f]{2})\z",
    ),
    ("sip-server-address", r"^\z"),
    ("sip-server-domain-name", r"^\z"),
    ("rapid-commit", r"^\z"),
    ("domain-name-servers", r"^\z"),
    ("domain-name", r"^\z"),
    ("ntp-servers", r"^\z"),
    ("refreshtime", r"^\z"),
    ("nis-server-address", r"^\z"),
    ("nis-domain-name", r"^\z"),
    ("nisp-server-address", r"^\z"),
    ("nisp-domain-name", r"^\z"),
    ("bcmcs-server-address", r"^\z"),
    ("bcmcs-server-domain-name", r"^\z"),
];

/// `Dhcp6RequestOptionsField::$validoptions`: each option's parameter pattern (none takes one).
const DHCP6_REQUEST: &[(&str, &str)] = &[
    ("domain-name-servers", r"^\z"),
    ("domain-name", r"^\z"),
    ("ntp-servers", r"^\z"),
    ("refreshtime", r"^\z"),
    ("sip-server-address", r"^\z"),
    ("sip-server-domain-name", r"^\z"),
    ("nis-server-address", r"^\z"),
    ("nis-domain-name", r"^\z"),
    ("nisp-server-address", r"^\z"),
    ("nisp-domain-name", r"^\z"),
    ("bcmcs-server-address", r"^\z"),
    ("bcmcs-server-domain-name", r"^\z"),
];

/// A DHCPv4 send option's parameter (`/^[a-zA-Z0-9 .,:\_+\-\\\\]*$/D`), once a pair of
/// double quotes around it is taken off.
static DHCP4_PAYLOAD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-zA-Z0-9 .,:_+\-\\]*\z").expect("the pattern is valid"));

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Dhcp4Send,
    Dhcp4Request,
    Dhcp6Send,
    Dhcp6Request,
}

/// Whether one line of the field is acceptable to its kind.
fn acceptable(kind: Kind, line: &str) -> bool {
    match kind {
        Kind::Dhcp4Send => {
            let (name, rest) = line.split_once(' ').unwrap_or((line, ""));
            let mut payload = rest.trim_matches([' ', '\t', '\n', '\r', '\0', '\x0B']);
            if payload.len() >= 2 && payload.starts_with('"') && payload.ends_with('"') {
                payload = &payload[1..payload.len() - 1];
            }
            DHCP4_SEND.contains(&name) && DHCP4_PAYLOAD.is_match(payload)
        }
        Kind::Dhcp4Request => {
            let trimmed = line.trim_end_matches([' ', '\t', '\n', '\r', '\0', '\x0B']);
            !trimmed.contains(' ') && DHCP4_REQUEST.contains(&trimmed)
        }
        Kind::Dhcp6Send | Kind::Dhcp6Request => {
            let options = if kind == Kind::Dhcp6Send {
                DHCP6_SEND
            } else {
                DHCP6_REQUEST
            };
            let (name, rest) = line.split_once(' ').unwrap_or((line, ""));
            options
                .iter()
                .find(|(known, _)| *known == name)
                .is_some_and(|(_, pattern)| {
                    Regex::new(pattern).is_ok_and(|regex| regex.is_match(rest))
                })
        }
    }
}

#[derive(Debug, Clone)]
pub(super) struct DhcpOptionsField {
    kind: Kind,
    text: TextField,
}

impl DhcpOptionsField {
    pub(super) fn new(kind: Kind) -> DhcpOptionsField {
        DhcpOptionsField {
            kind,
            text: TextField::default(),
        }
    }
}

impl FieldType for DhcpOptionsField {
    fn class(&self) -> &'static str {
        match self.kind {
            Kind::Dhcp4Send => r"OPNsense\Interfaces\FieldTypes\Dhcp4SendOptionsField",
            Kind::Dhcp4Request => r"OPNsense\Interfaces\FieldTypes\Dhcp4RequestOptionsField",
            Kind::Dhcp6Send => r"OPNsense\Interfaces\FieldTypes\Dhcp6SendOptionsField",
            Kind::Dhcp6Request => r"OPNsense\Interfaces\FieldTypes\Dhcp6RequestOptionsField",
        }
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn configure(&mut self, setter: &str, data: &OptionData) -> Result<bool, Error> {
        self.text.configure_text(setter, data)
    }

    fn default_message(&self) -> &'static str {
        "Text does not validate."
    }

    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        let mut validators = self.text.text_validators(
            state,
            ctx.catalog.gettext(self.default_message()),
            ctx.catalog,
        );
        if !php::empty(&state.value) {
            let messages = state
                .value
                .split('\n')
                .filter(|line| !acceptable(self.kind, line))
                .map(|line| {
                    php::sprintf(
                        ctx.catalog.gettext("Invalid option or parameters \"%s\"."),
                        &[line],
                    )
                })
                .collect();
            validators.push(Validator::Callback { messages });
        }
        validators
    }
}

#[cfg(test)]
mod tests {
    use super::{acceptable, Kind};

    #[test]
    fn each_kind_takes_its_own_lines() {
        assert!(acceptable(Kind::Dhcp4Send, "host-name \"lab-fw\""));
        assert!(acceptable(
            Kind::Dhcp4Send,
            "dhcp-client-identifier 01:52:54:00:12:34:56"
        ));
        assert!(!acceptable(Kind::Dhcp4Send, "host-name lab;reboot"));
        assert!(!acceptable(Kind::Dhcp4Send, "no-such-option 1"));
        assert!(acceptable(Kind::Dhcp4Request, "subnet-mask "));
        assert!(!acceptable(Kind::Dhcp4Request, "subnet-mask 24"));
        assert!(acceptable(Kind::Dhcp6Send, "ia-pd 0"));
        assert!(acceptable(Kind::Dhcp6Send, "raw-option 23 00:01"));
        assert!(!acceptable(Kind::Dhcp6Send, "ia-pd x"));
        assert!(acceptable(Kind::Dhcp6Send, "rapid-commit"));
        assert!(acceptable(Kind::Dhcp6Request, "domain-name-servers"));
        assert!(!acceptable(Kind::Dhcp6Request, "domain-name-servers x"));
    }
}
