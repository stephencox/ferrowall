//! `Firewall/FieldTypes/AliasNameField.php`: an alias name pf can take: a letter or a single
//! underscore first, under 32 characters, not one of pf's keywords and not a protocol or
//! service name.

use std::sync::LazyLock;

use regex::Regex;

use super::super::{Context, FieldState, FieldType};
use crate::firewall::util::{is_protocol_name, is_service_name};
use crate::php;
use crate::validation::Validator;

/// pfctl's reserved words (`parse.y`), as the PHP lists them (`$reservedWords`).
const RESERVED: &[&str] = &[
    "af-to",
    "all",
    "allow-opts",
    "allow-related",
    "altq",
    "anchor",
    "antispoof",
    "any",
    "bandwidth",
    "binat",
    "binat-anchor",
    "binat-to",
    "bitmask",
    "block",
    "block-policy",
    "bridge-to",
    "buckets",
    "cbq",
    "code",
    "codelq",
    "debug",
    "divert-reply",
    "divert-to",
    "dnpipe",
    "dnqueue",
    "drop",
    "dup-to",
    "endpoint-independent",
    "ether",
    "fail-policy",
    "fairq",
    "fastroute",
    "file",
    "fingerprints",
    "flags",
    "floating",
    "flush",
    "for",
    "fragment",
    "from",
    "global",
    "group",
    "hfsc",
    "hogs",
    "hostid",
    "icmp-type",
    "icmp6-type",
    "if-bound",
    "in",
    "include",
    "inet",
    "inet6",
    "interval",
    "keep",
    "keepcounters",
    "l3",
    "label",
    "limit",
    "linkshare",
    "load",
    "log",
    "loginterface",
    "map-e-portset",
    "match",
    "matches",
    "max",
    "max-mss",
    "max-pkt-rate",
    "max-pkt-size",
    "max-src-conn",
    "max-src-conn-rate",
    "max-src-nodes",
    "max-src-states",
    "min-ttl",
    "modulate",
    "nat",
    "nat-anchor",
    "nat-to",
    "no",
    "no-df",
    "no-route",
    "no-sync",
    "on",
    "optimization",
    "os",
    "out",
    "overload",
    "pass",
    "pflow",
    "port",
    "prefer-ipv6-nexthop",
    "prio",
    "priority",
    "priq",
    "probability",
    "proto",
    "qlimit",
    "queue",
    "quick",
    "random",
    "random-id",
    "rdr",
    "rdr-anchor",
    "rdr-to",
    "realtime",
    "reassemble",
    "received-on",
    "reply-to",
    "require-order",
    "return",
    "return-icmp",
    "return-icmp6",
    "return-rst",
    "ridentifier",
    "round-robin",
    "route",
    "route-to",
    "rtable",
    "rule",
    "ruleset-optimization",
    "scrub",
    "set",
    "set-tos",
    "skip",
    "sloppy",
    "source-hash",
    "source-track",
    "state",
    "state-defaults",
    "state-policy",
    "static-port",
    "sticky-address",
    "syncookies",
    "synproxy",
    "table",
    "tag",
    "tagged",
    "target",
    "tbrsize",
    "timeout",
    "to",
    "tos",
    "ttl",
    "upperlimit",
    "urpf-failed",
    "user",
];

#[derive(Debug, Clone, Copy)]
pub(super) struct AliasNameField;

impl FieldType for AliasNameField {
    fn class(&self) -> &'static str {
        r"OPNsense\Firewall\FieldTypes\AliasNameField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(*self)
    }

    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        static NAME: LazyLock<Regex> = LazyLock::new(|| {
            // PCRE's `$` also matches before a final newline.
            Regex::new(
                r"^([a-zA-Z]|(([_a-zA-Z][a-zA-Z0-9]|[a-zA-Z][_a-zA-Z0-9])[_a-zA-Z0-9]{0,29}))\n?$",
            )
            .expect("the pattern is valid")
        });
        let value = state.value.as_str();
        if value.is_empty() {
            return Vec::new();
        }
        let mut messages = Vec::new();
        if !NAME.is_match(value) {
            messages.push(ctx.catalog.gettext("The name must start with a letter or single underscore, be less than 32 characters and only consist of alphanumeric characters or underscores.").to_string());
        }
        if RESERVED.contains(&value) {
            messages.push(php::sprintf(
                ctx.catalog
                    .gettext(r#"The name cannot be the internally reserved keyword "%s"."#),
                &[value],
            ));
        }
        if is_service_name(value, ctx.system) || is_protocol_name(value, ctx.system) {
            messages.push(
                ctx.catalog
                    .gettext("Reserved protocol or service names may not be used")
                    .to_string(),
            );
        }
        vec![Validator::Callback { messages }]
    }
}
