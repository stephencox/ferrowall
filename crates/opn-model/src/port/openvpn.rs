use super::Context;

/// `.\OpenVPNServerField`, `.\RemoteHostField`, and `.\VPNIdField`.
/// The `.\` prefix is optional. `InstanceField` is an array type and is not owned.
pub fn validate(type_name: &str, value: &str, _ctx: &Context<'_>) -> Option<Vec<String>> {
    let kind = kind_of(type_name)?;
    // PHP skips these callbacks when the stored value is null or `""`.
    // `"" == null` in PHP. Required-field messages come from the base field.
    if value.is_empty() {
        return Some(Vec::new());
    }
    Some(match kind {
        // Legacy `openvpn.openvpn-server` vpnids and server-role instance
        // uuids. Context has no server catalog, so membership is skipped.
        // The gap is the missing catalog. `Multiple` Y has nothing to check.
        Kind::Server => Vec::new(),
        Kind::Remote => remote_messages(value),
        Kind::VpnId => vpn_id_messages(value),
    })
}

pub fn normalize(type_name: &str, value: &str, _ctx: &Context<'_>) -> Option<String> {
    kind_of(type_name)?;
    // `VPNIdField::setValue("")` assigns the next free id from `usedVPNIds()`.
    // Context has no id catalog, so that write is not applied.
    // `OpenVPNServerField::normalizeValue()` would drop unknown keys and
    // reorder to the sorted option list. The server catalog is missing.
    // `RemoteHostField` stores the text unchanged.
    Some(value.to_string())
}

enum Kind {
    Server,
    Remote,
    VpnId,
}

fn kind_of(type_name: &str) -> Option<Kind> {
    let name = type_name.strip_prefix(".\\").unwrap_or(type_name);
    Some(match name {
        "OpenVPNServerField" => Kind::Server,
        "RemoteHostField" => Kind::Remote,
        "VPNIdField" => Kind::VpnId,
        _ => return None,
    })
}

/// `RemoteHostField` callback. A comma-separated list, with no trim.
/// More than one `:` uses the bracket form: split on `]`, then PHP `ltrim`
/// of `[` and `:`. That strips a leading `::`, so `::1` is checked as `1`
/// and `[::1]:1194` is host `1` plus a port. One colon splits on `:`.
/// Only the host and the first port part are checked. A bad host hides the
/// port error (`elseif`).
fn remote_messages(value: &str) -> Vec<String> {
    let mut messages = Vec::new();
    for remote in value.split(',') {
        let parts = remote_parts(remote);
        let host = parts.first().map(String::as_str).unwrap_or("");
        if !host_ok(host) {
            messages.push(format!("hostname {host} is not a valid hostname."));
        } else if parts.get(1).is_some_and(|port| !port_in_range(port)) {
            messages.push(format!("port {} not valid.", parts[1]));
        }
    }
    messages
}

fn remote_parts(remote: &str) -> Vec<String> {
    if remote.matches(':').count() > 1 {
        remote
            .split(']')
            .map(|part| part.trim_start_matches(['[', ':']).to_string())
            .collect()
    } else {
        remote.split(':').map(str::to_string).collect()
    }
}

/// `FILTER_VALIDATE_DOMAIN` with `FILTER_FLAG_HOSTNAME`, or `FILTER_VALIDATE_IP`
/// for IPv4 or IPv6. `bad_hostname` allows an address, which is that union
/// for a single item.
fn host_ok(host: &str) -> bool {
    crate::fields::bad_hostname(host, false, "", &crate::fields::HostnameRules::HOST_OR_IP).is_none()
}

/// `FILTER_VALIDATE_INT` with `min_range` 1 and `max_range` 65535.
fn port_in_range(value: &str) -> bool {
    php_filter_int(value).is_some_and(|port| (1..=65535).contains(&port))
}

const INTEGER_MESSAGE: &str = "Invalid integer value.";

/// `IntegerField` validators, in registration order: `MinMaxValidator`, then
/// `IntegerValidator`. Both use the default message. `OpenVPN.xml` sets
/// `MinimumValue` to 1 and leaves the maximum at `PHP_INT_MAX`.
/// The uniqueness callback compares `usedVPNIds()`. Context has no id
/// catalog, so that check is skipped. The gap is the missing catalog.
fn vpn_id_messages(value: &str) -> Vec<String> {
    let mut messages = Vec::new();
    if !crate::fields::numeric_ok(value, 1.0, i64::MAX as f64) {
        messages.push(INTEGER_MESSAGE.to_string());
    }
    if php_filter_int(value).is_none() {
        messages.push(INTEGER_MESSAGE.to_string());
    }
    messages
}

/// PHP `FILTER_VALIDATE_INT` on a 64-bit build.
/// Trimmed whitespace is space, tab, LF, VT, and CR. Form feed is not
/// trimmed (unlike `is_numeric`). An optional sign is allowed. Leading
/// zeros are rejected, except `0`, `+0`, and `-0`. The result must fit in
/// `i64`. `-0` is zero.
fn php_filter_int(value: &str) -> Option<i64> {
    let trimmed =
        value.trim_matches(|ch: char| matches!(ch, ' ' | '\t' | '\n' | '\r' | '\u{000b}'));
    if trimmed.is_empty() {
        return None;
    }
    let (negative, digits) = if let Some(rest) = trimmed.strip_prefix('+') {
        (false, rest)
    } else if let Some(rest) = trimmed.strip_prefix('-') {
        (true, rest)
    } else {
        (false, trimmed)
    };
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    if digits.len() > 1 && digits.starts_with('0') {
        return None;
    }
    let magnitude: u64 = digits.parse().ok()?;
    if negative {
        if magnitude == 0 {
            return Some(0);
        }
        if magnitude > i64::MAX as u64 + 1 {
            return None;
        }
        if magnitude == i64::MAX as u64 + 1 {
            return Some(i64::MIN);
        }
        return Some(-(magnitude as i64));
    }
    if magnitude > i64::MAX as u64 {
        return None;
    }
    Some(magnitude as i64)
}

#[cfg(test)]
mod tests {
    use super::super::Context;
    use super::{normalize, validate};

    fn ctx() -> Context<'static> {
        Context::default()
    }

    #[test]
    fn remote_host_accepts_names_addresses_and_ports() {
        let ctx = ctx();
        for value in [
            "vpn.example.com",
            "vpn.example.com:1194",
            "VPN.Example.COM:1194",
            "1.2.3.4",
            "1.2.3.4:443",
            "1.2.3.4:443,vpn.example.com:1194",
            "1.2.3.4:65535",
            "[2001:db8::1]:1194",
            "2001:db8::1",
            "2001:DB8::1",
            // `ltrim` of `[` and `:` turns `[::1` into host `1`.
            "[::1]:1194",
            "::1",
            "localhost",
            "0",
            "0:1194",
            // Numeric labels are a hostname even when they are not an address.
            "999.999.999.999:1",
            "1.2.3:1194",
            "example.com.",
            "example.com.:1194",
            "vpn.example.com: 1194",
            "vpn.example.com:+1194",
            "host:  443  ",
            "host:\n1194",
            "host:\u{000b}1194",
            // Extra `]` part is ignored after a valid host and port.
            "[2001:db8::1]:1194]",
            "a.b:443,c.d:80",
        ] {
            assert_eq!(
                validate(r".\RemoteHostField", value, &ctx),
                Some(vec![]),
                "{value:?}"
            );
            assert_eq!(
                normalize("RemoteHostField", value, &ctx),
                Some(value.to_string()),
                "{value:?}"
            );
        }
        assert_eq!(validate("RemoteHostField", "", &ctx), Some(vec![]));
    }

    #[test]
    fn remote_host_reports_the_php_host_or_port_error() {
        let ctx = ctx();
        let cases = [
            ("vpn.example.com:0", vec!["port 0 not valid."]),
            ("vpn.example.com:65536", vec!["port 65536 not valid."]),
            ("vpn.example.com:01194", vec!["port 01194 not valid."]),
            ("host:-1", vec!["port -1 not valid."]),
            ("host:+0", vec!["port +0 not valid."]),
            ("host:1.5", vec!["port 1.5 not valid."]),
            ("host:", vec!["port  not valid."]),
            ("[2001:db8::1]", vec!["port  not valid."]),
            ("[2001:db8::1]:", vec!["port  not valid."]),
            ("[2001:db8::1]:99999", vec!["port 99999 not valid."]),
            ("[[2001:db8::1]]:1194", vec!["port  not valid."]),
            (
                "[2001:db8::1]:1194:extra",
                vec!["port 1194:extra not valid."],
            ),
            ("[2001:db8::1] :1194", vec!["port  :1194 not valid."]),
            ("host:\u{000c}1194", vec!["port \u{000c}1194 not valid."]),
            (
                "bad host:1194",
                vec!["hostname bad host is not a valid hostname."],
            ),
            (
                "not a host",
                vec!["hostname not a host is not a valid hostname."],
            ),
            (
                "my_host:1194",
                vec!["hostname my_host is not a valid hostname."],
            ),
            ("a..b:1194", vec!["hostname a..b is not a valid hostname."]),
            (
                "vpn.example.com:1194,",
                vec!["hostname  is not a valid hostname."],
            ),
            (
                ",vpn.example.com",
                vec!["hostname  is not a valid hostname."],
            ),
            (
                "vpn.example.com:1194:extra",
                vec!["hostname vpn.example.com:1194:extra is not a valid hostname."],
            ),
            (
                "fe80::1%eth0",
                vec!["hostname fe80::1%eth0 is not a valid hostname."],
            ),
            (
                "::ffff:192.0.2.1",
                vec!["hostname ffff:192.0.2.1 is not a valid hostname."],
            ),
            (
                "[::ffff:192.0.2.1]:1194",
                vec!["hostname ffff:192.0.2.1 is not a valid hostname."],
            ),
            ("::1:1194", vec!["hostname 1:1194 is not a valid hostname."]),
            (
                " 1.2.3.4:1194",
                vec!["hostname  1.2.3.4 is not a valid hostname."],
            ),
            (
                "host:1194, [2001:db8::1]:443",
                vec!["hostname  [2001:db8::1 is not a valid hostname."],
            ),
            ("[]:1194", vec!["hostname [] is not a valid hostname."]),
            (":", vec!["hostname  is not a valid hostname."]),
            ("::", vec!["hostname  is not a valid hostname."]),
            (
                "example.com:1194,bad_host:80",
                vec!["hostname bad_host is not a valid hostname."],
            ),
        ];
        for (value, expected) in cases {
            assert_eq!(
                validate(r".\RemoteHostField", value, &ctx),
                Some(expected.into_iter().map(str::to_string).collect()),
                "{value:?}"
            );
            assert_eq!(
                normalize(r".\RemoteHostField", value, &ctx),
                Some(value.to_string())
            );
        }
        assert_eq!(
            validate("RemoteHostField", "a,b:0,c:99999,:1", &ctx),
            Some(vec![
                "port 0 not valid.".to_string(),
                "port 99999 not valid.".to_string(),
                "hostname  is not a valid hostname.".to_string(),
            ])
        );
    }

    #[test]
    fn vpn_id_integer_grammar_uses_the_model_minimum() {
        let ctx = ctx();
        for value in [
            "1",
            "2",
            "+1",
            " 1 ",
            "\u{000b}2",
            "999999",
            "9223372036854775807",
            "+9223372036854775807",
        ] {
            assert_eq!(
                validate(r".\VPNIdField", value, &ctx),
                Some(vec![]),
                "{value:?}"
            );
            assert_eq!(
                normalize("VPNIdField", value, &ctx),
                Some(value.to_string())
            );
        }
        // Empty is not a required-message, and the next free id is not assigned.
        assert_eq!(validate("VPNIdField", "", &ctx), Some(vec![]));
        assert_eq!(normalize(r".\VPNIdField", "", &ctx), Some(String::new()));

        let message = "Invalid integer value.";
        // MinMax only: a real integer below 1.
        for value in ["0", "-1", "+0", "-0"] {
            assert_eq!(
                validate("VPNIdField", value, &ctx),
                Some(vec![message.to_string()]),
                "{value:?}"
            );
        }
        // IntegerValidator only: numeric, inside the range, but not an int.
        // `9223372036854775808` passes MinMax because PHP compares it as a float
        // against `PHP_INT_MAX`, which is the same float.
        for value in [
            "1.5",
            "1.0",
            "01",
            "1e2",
            "1.",
            "9223372036854775808",
            "\u{000c}1",
        ] {
            assert_eq!(
                validate(r".\VPNIdField", value, &ctx),
                Some(vec![message.to_string()]),
                "{value:?}"
            );
        }
        // Both validators. `00` is numeric 0, so it also fails the minimum.
        for value in ["nope", "00", "1_0", " "] {
            assert_eq!(
                validate("VPNIdField", value, &ctx),
                Some(vec![message.to_string(), message.to_string()]),
                "{value:?}"
            );
        }
        // usedVPNIds() is not in Context. A grammatically valid id is not
        // rejected as a duplicate. The gap is the missing catalog.
        assert_eq!(validate("VPNIdField", "1", &ctx), Some(vec![]));
    }

    #[test]
    fn server_membership_is_skipped_without_a_catalog() {
        let ctx = ctx();
        let multiple = Context {
            multiple: true,
            ..Context::default()
        };
        for value in ["", "1", "2,3", "6a0c1c3e-1b2d-4e5f-8a9b-0c1d2e3f4a5b"] {
            assert_eq!(
                validate(r".\OpenVPNServerField", value, &ctx),
                Some(vec![]),
                "{value:?}"
            );
            assert_eq!(
                validate("OpenVPNServerField", value, &multiple),
                Some(vec![]),
                "{value:?}"
            );
            assert_eq!(
                normalize(r".\OpenVPNServerField", value, &ctx),
                Some(value.to_string())
            );
        }
    }

    #[test]
    fn other_types_are_not_owned_here() {
        let ctx = ctx();
        for type_name in ["InstanceField", r".\TextField", "TextField", "vpnidfield"] {
            assert_eq!(validate(type_name, "1", &ctx), None, "{type_name}");
            assert_eq!(normalize(type_name, "1", &ctx), None, "{type_name}");
        }
    }
}
