//! Dnsmasq leaf types: `DomainIPField`, `HostnameField`, and `RangeAddressField`.
//!
//! `HostnameField` without a prefix is still this class. The model classifies the
//! base hostname type before it asks `port`, so owning that name does not replace it.

use std::net::Ipv6Addr;

use super::Context;

/// `HostnameField::defaultValidationMessage`, including the trailing space PHP concatenates.
const LABEL_MESSAGE: &str = concat!(
    "Labels must be 1\u{2013}63 characters, start with a letter or digit, ",
    "and may contain only letters, digits, '-' or '_'. "
);
const WILDCARD_MESSAGE: &str = "Wildcards are not allowed.";
const DOMAIN_LENGTH_MESSAGE: &str = "All labels combined may not exceed 255 characters.";
const NETWORK_MESSAGE: &str = "Please specify a valid network segment or IP address.";

/// `.\Class` or `Class`. Any other type, including `NetworkField`, is `None`.
pub fn validate(type_name: &str, value: &str, ctx: &Context<'_>) -> Option<Vec<String>> {
    let name = class_name(type_name)?;
    // Required is the base field's message. An empty stored value skips these callbacks.
    if value.is_empty() {
        return Some(Vec::new());
    }
    Some(match name {
        "HostnameField" => hostname_messages(value, ctx),
        "DomainIPField" => network_messages(value, false),
        "RangeAddressField" => network_messages(value, true),
        _ => unreachable!(),
    })
}

/// `setValue` for a string. Legacy `SimpleXMLElement` rewrites are not applied.
pub fn normalize(type_name: &str, value: &str, _ctx: &Context<'_>) -> Option<String> {
    let name = class_name(type_name)?;
    Some(match name {
        // Checked before trim, as in DomainIPField::setValue.
        "DomainIPField" if value == "!" => String::new(),
        "DomainIPField" | "RangeAddressField" => php_trim(value).to_ascii_lowercase(),
        // A plain string is stored unchanged. `<item>` flattening is XML-only.
        "HostnameField" => value.to_string(),
        _ => unreachable!(),
    })
}

fn class_name(type_name: &str) -> Option<&str> {
    let name = type_name.strip_prefix(".\\").unwrap_or(type_name);
    match name {
        "DomainIPField" | "HostnameField" | "RangeAddressField" => Some(name),
        _ => None,
    }
}

/// `HostnameField::getValidators` with the field's `IsDomain`, `IsWildcardAllowed`,
/// `AsList` and `FieldSeparator` setters (class defaults: off, off, off, `,`).
fn hostname_messages(value: &str, ctx: &Context<'_>) -> Vec<String> {
    let is_domain = ctx.flag("IsDomain");
    let wildcard = ctx.flag("IsWildcardAllowed");
    let items: Vec<&str> = if ctx.flag("AsList") {
        value.split(ctx.param("FieldSeparator").unwrap_or(",")).collect()
    } else {
        vec![value]
    };
    for item in items {
        if item.is_empty() {
            continue;
        }
        if item == "*" {
            // PHP returns here: the remaining items are not checked.
            return if wildcard { Vec::new() } else { vec![WILDCARD_MESSAGE.to_string()] };
        }
        if is_domain && item.len() > 255 {
            return vec![DOMAIN_LENGTH_MESSAGE.to_string()];
        }
        let labels: Vec<&str> = if is_domain { item.split('.').collect() } else { vec![item] };
        if !labels.into_iter().all(label_ok) {
            return vec![LABEL_MESSAGE.to_string()];
        }
    }
    Vec::new()
}

/// `(?![_-])[A-Za-z0-9_-]{1,63}` from `HostnameField::getValidators`.
fn label_ok(label: &str) -> bool {
    let mut chars = label.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_alphanumeric() {
        return false;
    }
    // At most 62 more characters after the first (63 in all).
    for (len, ch) in (1usize..).zip(chars) {
        if len == 63 || !(ch.is_ascii_alphanumeric() || ch == '-' || ch == '_') {
            return false;
        }
    }
    true
}

/// `NetworkField` defaults: mask optional, not strict, either family, keyword `any`.
/// `NetMaskAllowed=N` from the model XML is not on `Context`.
///
/// A range value that starts with `::` is valid only when `2000` + value is an IPv6
/// address, so a partial such as `::1` can sit under a network prefix.
fn network_messages(value: &str, partial_v6: bool) -> Vec<String> {
    if value == "any" {
        return Vec::new();
    }
    let ok = if partial_v6 && value.starts_with("::") {
        format!("2000{value}").parse::<Ipv6Addr>().is_ok()
    } else {
        crate::fields::network_ok(value, false, ",", false, true, false, "")
    };
    if ok {
        Vec::new()
    } else {
        vec![NETWORK_MESSAGE.to_string()]
    }
}

/// PHP `trim`: space, newline, carriage return, tab, vertical tab, and NUL.
fn php_trim(value: &str) -> &str {
    value.trim_matches(|ch: char| matches!(ch, ' ' | '\n' | '\r' | '\t' | '\u{000b}' | '\0'))
}

#[cfg(test)]
mod tests {
    use super::super::Context;
    use super::{normalize, validate, LABEL_MESSAGE, NETWORK_MESSAGE};

    fn ctx() -> Context<'static> {
        Context::default()
    }

    #[test]
    fn hostname_matches_the_php_label_regex() {
        let ok = [
            "router",
            "Mail-1",
            "a--b",
            "123host",
            "host-",
            "host_",
            "host_name",
            "a_b-c",
            "a",
            "9",
        ];
        for sample in ok {
            assert_eq!(
                validate("HostnameField", sample, &ctx()),
                Some(Vec::new()),
                "{sample}"
            );
            assert_eq!(
                validate(r".\HostnameField", sample, &ctx()),
                Some(Vec::new()),
                "{sample}"
            );
            assert_eq!(
                normalize(r".\HostnameField", sample, &ctx()),
                Some(sample.to_string())
            );
        }
        assert_eq!(
            validate(r".\HostnameField", &"a".repeat(63), &ctx()),
            Some(Vec::new())
        );

        let rejected = [
            "example.com",
            "192.0.2.1",
            "2001:db8::1",
            "-bad",
            "_bad",
            "has space",
            "a.b",
            &"a".repeat(64),
        ];
        for sample in rejected {
            assert_eq!(
                validate(r".\HostnameField", sample, &ctx()),
                Some(vec![LABEL_MESSAGE.to_string()]),
                "{sample}"
            );
        }
        assert_eq!(
            validate("HostnameField", "*", &ctx()),
            Some(vec!["Wildcards are not allowed.".into()])
        );
        assert_eq!(validate(r".\HostnameField", "", &ctx()), Some(Vec::new()));
        // No trim and no case fold. " host" is a label failure, unlike the base field.
        assert_eq!(
            normalize("HostnameField", " Host ", &ctx()),
            Some(" Host ".to_string())
        );
        assert_eq!(
            validate("HostnameField", " Host ", &ctx()),
            Some(vec![LABEL_MESSAGE.to_string()])
        );
    }

    #[test]
    fn hostname_honours_is_domain_wildcard_and_as_list_setters() {
        let domain = Context { params: &[("IsDomain", "Y")], ..Context::default() };
        for sample in ["example.com", "a.b", "lab.internal", "x_y.example.org"] {
            assert_eq!(validate(r".\HostnameField", sample, &domain), Some(Vec::new()), "{sample}");
        }
        for sample in ["example..com", "-a.example.com", "a b.example", "example.com."] {
            assert_eq!(validate(r".\HostnameField", sample, &domain), Some(vec![LABEL_MESSAGE.to_string()]), "{sample}");
        }
        assert_eq!(
            validate(r".\HostnameField", &format!("{}.com", "a.".repeat(127)), &domain),
            Some(vec!["All labels combined may not exceed 255 characters.".to_string()])
        );
        assert_eq!(validate(r".\HostnameField", "*", &domain), Some(vec!["Wildcards are not allowed.".to_string()]));
        let wildcard = Context { params: &[("IsDomain", " y "), ("IsWildcardAllowed", "Y")], ..Context::default() };
        assert_eq!(validate(r".\HostnameField", "*", &wildcard), Some(Vec::new()));
        // Without AsList a comma is part of the label; with it each item is checked.
        assert_eq!(validate(r".\HostnameField", "a.example,b.example", &domain), Some(vec![LABEL_MESSAGE.to_string()]));
        let list = Context { params: &[("IsDomain", "Y"), ("AsList", "Y")], ..Context::default() };
        assert_eq!(validate(r".\HostnameField", "a.example,b.example,", &list), Some(Vec::new()));
        assert_eq!(validate(r".\HostnameField", "a.example,-b", &list), Some(vec![LABEL_MESSAGE.to_string()]));
    }

    #[test]
    fn hostname_rejects_base_values_only_when_the_php_class_is_stricter() {
        let samples = [
            "router",
            "Mail-1",
            "a--b",
            "123host",
            "host-",
            "host_name",
            "example.com",
            "example.com.",
            "192.0.2.1",
            "2001:db8::1",
            "*",
            "-bad",
        ];
        for sample in samples {
            let base_ok =
                crate::fields::bad_hostname(sample, false, ",", &crate::fields::HostnameRules::HOST_OR_IP)
                    .is_none();
            let php_ok = super::label_ok(sample);
            let messages = validate("HostnameField", sample, &ctx()).unwrap();
            if sample == "*" {
                assert_eq!(messages, vec!["Wildcards are not allowed.".to_string()]);
                continue;
            }
            if php_ok {
                assert!(messages.is_empty(), "{sample} is a valid dnsmasq label");
            } else if base_ok {
                assert_eq!(messages, vec![LABEL_MESSAGE.to_string()], "{sample}");
            } else {
                assert!(!messages.is_empty(), "{sample}");
            }
        }
    }

    #[test]
    fn domain_ip_uses_network_field_defaults_and_clears_bang() {
        for sample in ["192.0.2.1", "2001:db8::1", "192.0.2.0/24", "::1/64", "any"] {
            assert_eq!(
                validate(r".\DomainIPField", sample, &ctx()),
                Some(Vec::new()),
                "{sample}"
            );
            assert_eq!(
                validate("DomainIPField", sample, &ctx()),
                Some(Vec::new()),
                "{sample}"
            );
        }
        assert_eq!(
            validate("DomainIPField", "not-an-ip", &ctx()),
            Some(vec![NETWORK_MESSAGE.to_string()])
        );
        assert_eq!(
            validate(r".\DomainIPField", "192.0.2.1/99", &ctx()),
            Some(vec![NETWORK_MESSAGE.to_string()])
        );
        assert_eq!(validate("DomainIPField", "", &ctx()), Some(Vec::new()));

        assert_eq!(normalize("DomainIPField", "!", &ctx()), Some(String::new()));
        assert_eq!(
            normalize(r".\DomainIPField", "\u{000b}2001:DB8::A\n", &ctx()),
            Some("2001:db8::a".to_string())
        );
        assert_eq!(
            normalize("DomainIPField", " ANY ", &ctx()),
            Some("any".to_string())
        );
        // Form feed is not in PHP's trim mask. "!" is compared before trim.
        assert_eq!(
            normalize("DomainIPField", "192.0.2.1\u{000c}", &ctx()),
            Some("192.0.2.1\u{000c}".to_string())
        );
        assert_eq!(
            normalize("DomainIPField", " ! ", &ctx()),
            Some("!".to_string())
        );
        // Legacy `address#port@source` is rewritten only for SimpleXMLElement,
        // and that path also writes sibling `port` and `srcip`.
        let legacy = "192.0.2.1#53@192.0.2.2";
        assert_eq!(
            normalize(r".\DomainIPField", legacy, &ctx()),
            Some(legacy.to_string())
        );
        assert_eq!(
            validate("DomainIPField", legacy, &ctx()),
            Some(vec![NETWORK_MESSAGE.to_string()])
        );
    }

    #[test]
    fn range_address_accepts_a_partial_when_a_prefix_makes_it_ipv6() {
        // `::1` is the partial the range model describes. `2000::1` is an address.
        for sample in [
            "::1",
            "::",
            "::1:2:3:4:5:6",
            "192.0.2.10",
            "2001:db8::1",
            "any",
        ] {
            assert_eq!(
                validate(r".\RangeAddressField", sample, &ctx()),
                Some(Vec::new()),
                "{sample}"
            );
            assert_eq!(
                validate("RangeAddressField", sample, &ctx()),
                Some(Vec::new())
            );
        }
        // Valid addresses that start with `::` but cannot take another prefix.
        // DomainIPField still accepts them through NetworkField.
        for sample in ["::1:2:3:4:5:6:7", "::1:2:3:4:5:255.255.255.255", "::1/64"] {
            assert_eq!(
                validate("RangeAddressField", sample, &ctx()),
                Some(vec![NETWORK_MESSAGE.to_string()]),
                "{sample}"
            );
            assert_eq!(
                validate("DomainIPField", sample, &ctx()),
                Some(Vec::new()),
                "{sample}"
            );
        }
        assert_eq!(
            validate(r".\RangeAddressField", "::g", &ctx()),
            Some(vec![NETWORK_MESSAGE.to_string()])
        );
        assert_eq!(validate("RangeAddressField", "", &ctx()), Some(Vec::new()));
        assert_eq!(
            normalize(r".\RangeAddressField", " 2001:DB8::1 ", &ctx()),
            Some("2001:db8::1".to_string())
        );
        assert_eq!(
            normalize("RangeAddressField", "!", &ctx()),
            Some("!".to_string())
        );
    }

    #[test]
    fn other_types_are_not_owned_here() {
        assert_eq!(validate("NetworkField", "192.0.2.1", &ctx()), None);
        assert_eq!(validate(r".\NetworkField", "::1", &ctx()), None);
        assert_eq!(validate("TextField", "host", &ctx()), None);
        assert_eq!(validate("", "", &ctx()), None);
        assert_eq!(normalize("NetworkField", "192.0.2.1", &ctx()), None);
        assert_eq!(normalize("TextField", "!", &ctx()), None);
        assert_eq!(normalize(r".\HostnameFieldExtra", "host", &ctx()), None);
    }
}
