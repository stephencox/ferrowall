//! Helpers for the legacy `.php` System pages (General, Administration,
//! Miscellaneous): PHP's form semantics (`empty()`, `isset()`, checkbox and
//! multi-select posts), the `util.inc` validators, `$config` writes as
//! `Config::fromArray` serialises them, and the local commands the PHP
//! `system_*_configure()` functions run.

use std::net::{Ipv4Addr, Ipv6Addr};
use std::process::Command;

use opn_model::{Document, Element};
use serde_json::Value;

/// PHP `empty()` of a posted value.
pub(super) fn php_empty(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => true,
        Some(Value::Bool(flag)) => !flag,
        Some(Value::String(text)) => text.is_empty() || text == "0",
        Some(Value::Number(number)) => number.as_f64() == Some(0.0),
        Some(Value::Array(items)) => items.is_empty(),
        Some(Value::Object(map)) => map.is_empty(),
    }
}

/// A posted scalar as PHP sees it (`$_POST['x'] ?? ''`).
pub(super) fn text(body: &Value, key: &str) -> String {
    match body.get(key) {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => text.clone(),
        Some(Value::Bool(flag)) => if *flag { "1".into() } else { String::new() },
        Some(other) => super::value_text(other),
    }
}

/// A posted multi-select (`name[]`): a JSON array, or one value.
pub(super) fn list(body: &Value, key: &str) -> Vec<String> {
    match body.get(key) {
        Some(Value::Array(items)) => items.iter().map(super::value_text).collect(),
        None | Some(Value::Null) => Vec::new(),
        Some(Value::String(text)) if text.is_empty() => Vec::new(),
        Some(other) => vec![super::value_text(other)],
    }
}

/// `is_hostname()` (util.inc): labels of letters, digits, `_` and `-`.
pub(super) fn is_hostname(value: &str) -> bool {
    labels_ok(value, true)
}

/// `is_domain($domain, $allow_root)` (util.inc).
pub(super) fn is_domain(value: &str, allow_root: bool) -> bool {
    labels_ok(value, false) || (allow_root && value == ".")
}

fn labels_ok(value: &str, underscore: bool) -> bool {
    let inner = |c: char| c.is_ascii_alphanumeric() || (underscore && c == '_');
    !value.is_empty()
        && value.split('.').all(|label| {
            let chars: Vec<char> = label.chars().collect();
            match chars.as_slice() {
                [] => false,
                [only] => inner(*only),
                [first, middle @ .., last] => inner(*first) && inner(*last) && middle.iter().all(|c| inner(*c) || *c == '-'),
            }
        })
}

/// `is_ipaddrv4()`: `ip2long`/`long2ip` round trip (no leading zeros).
pub(super) fn is_ipv4(value: &str) -> bool {
    value.parse::<Ipv4Addr>().is_ok_and(|address| address.to_string() == value)
}

/// `is_ipaddrv6()`: a scope id is allowed on link-local addresses.
pub(super) fn is_ipv6(value: &str) -> bool {
    let address = match value.split_once('%') {
        Some((address, _)) if address.to_ascii_lowercase().starts_with("fe80") => address,
        _ => value,
    };
    address.contains(':') && !address.contains('/') && address.parse::<Ipv6Addr>().is_ok()
}

pub(super) fn is_ip(value: &str) -> bool {
    is_ipv4(value) || is_ipv6(value)
}

/// `is_port()` = `Util::isPort($port, false)`: 1-65535 or a known service name.
pub(super) fn is_port(value: &str) -> bool {
    if value.parse::<u32>().is_ok_and(|port| (1..=65535).contains(&port)) && !value.starts_with('+') {
        return true;
    }
    !value.is_empty()
        && !value.contains(':')
        && std::fs::read_to_string("/etc/services").is_ok_and(|services| {
            services.lines().any(|line| {
                let line = line.split('#').next().unwrap_or("");
                let mut words = line.split_whitespace();
                let name = words.next();
                let proto = words.next().unwrap_or("");
                (proto.ends_with("/tcp") || proto.ends_with("/udp")) && (name == Some(value) || words.any(|alias| alias == value))
            })
        })
}

/// PHP `is_numeric()`: optional surrounding whitespace, sign, digits, a
/// decimal point and an exponent.
pub(super) fn is_numeric(value: &str) -> bool {
    let trimmed = value.trim();
    !trimmed.is_empty()
        && trimmed.chars().all(|c| c.is_ascii_digit() || matches!(c, '+' | '-' | '.' | 'e' | 'E'))
        && trimmed.chars().any(|c| c.is_ascii_digit())
        && trimmed.parse::<f64>().is_ok_and(f64::is_finite)
}

/// `$config[...]` reads: `isset()` is "the element exists" (an empty element is `""`).
pub(super) fn child_text(parent: Option<&Element>, name: &str) -> Option<String> {
    parent.and_then(|parent| parent.child(name)).map(Element::text)
}

pub(super) fn isset(parent: Option<&Element>, name: &str) -> bool {
    parent.and_then(|parent| parent.child(name)).is_some()
}

/// `$config[...] = $value` (a string, or `null`, written as an empty element).
pub(super) fn put(parent: &mut Element, name: &str, value: &str) {
    let element = parent.child_mut(name);
    if value.is_empty() {
        let attrs = std::mem::take(&mut element.attrs);
        *element = Element::new(name);
        element.attrs = attrs;
    } else {
        element.set_text(value);
    }
}

/// `unset($config[...])`.
pub(super) fn remove(parent: &mut Element, name: &str) {
    parent.retain_elements(|element| element.name != name);
}

/// `if (!empty($v)) { $config[x] = true; } elseif (isset($config[x])) { unset(...); }`
pub(super) fn flag(parent: &mut Element, name: &str, on: bool) {
    if on {
        put(parent, name, "1");
    } else {
        remove(parent, name);
    }
}

/// `if (!empty($v)) { $config[x] = $v; } elseif (isset(...)) { unset(...); }`
pub(super) fn put_or_remove(parent: &mut Element, name: &str, value: &str, keep: bool) {
    if keep {
        put(parent, name, value);
    } else {
        remove(parent, name);
    }
}

/// `$config[x] = [...]` with a list: one element per value (or one empty
/// element for an empty list), in the place of the first old element.
pub(super) fn put_list(parent: &mut Element, name: &str, values: &[String]) {
    // The node of the first old element, found by value equality.
    let position = parent.child(name).cloned().and_then(|first| {
        *parent.append_element(name) = first;
        let probe = parent.children.pop();
        parent.children.iter().position(|node| Some(node) == probe.as_ref())
    });
    let mut fresh = Vec::new();
    let empty = [String::new()];
    let values: &[String] = if values.is_empty() { &empty } else { values };
    for value in values {
        let element = parent.append_element(name);
        if !value.is_empty() {
            element.set_text(value);
        }
        if let Some(node) = parent.children.pop() {
            fresh.push(node);
        }
    }
    remove(parent, name);
    let at = position.unwrap_or(parent.children.len()).min(parent.children.len());
    parent.children.splice(at..at, fresh);
}

/// `legacy_config_get_interfaces(['virtual' => false] (+ 'enable' => true))`:
/// (name, description) sorted by description with `strnatcmp`.
pub(super) fn config_interfaces(document: &Document, enabled_only: bool) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    if let Some(interfaces) = document.root.child("interfaces") {
        for interface in interfaces.element_children() {
            if interface.child("virtual").is_some_and(|node| !node.text().is_empty() && node.text() != "0") {
                continue;
            }
            if enabled_only && interface.child("enable").is_none() {
                continue;
            }
            let descr = interface.child("descr").map(Element::text).filter(|text| !text.is_empty()).unwrap_or_else(|| interface.name.to_uppercase());
            out.push((interface.name.clone(), descr));
        }
    }
    out.sort_by(|left, right| crate::natural_cmp(&left.1, &right.1));
    out
}

/// PHP `base64_decode()` (non-strict: characters outside the alphabet are skipped).
pub(super) fn base64_decode(text: &str) -> Vec<u8> {
    let value = |c: u8| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    let mut out = Vec::new();
    let mut buffer = 0u32;
    let mut bits = 0;
    for c in text.bytes().take_while(|c| *c != b'=') {
        let Some(v) = value(c) else { continue };
        buffer = (buffer << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    out
}

/// True on an OPNsense userland, where the PHP `system_*_configure()`
/// commands exist; elsewhere (a development host) they are not run.
pub(super) fn userland() -> bool {
    std::path::Path::new("/usr/local/opnsense/version/core").exists()
}

thread_local! {
    /// Commands recorded instead of run under `cargo test`.
    static EXECUTED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn record(line: String) {
    EXECUTED.with(|seen| seen.borrow_mut().push(line));
}

/// Run a local command the PHP page runs (`mwexecf`): no shell, arguments
/// as given, only on an OPNsense userland. Tests record the command line.
pub(super) fn exec(program: &str, args: &[&str]) -> String {
    if cfg!(test) {
        record(std::iter::once(program).chain(args.iter().copied()).collect::<Vec<_>>().join(" "));
        return String::new();
    }
    if !userland() {
        return String::new();
    }
    Command::new(program).args(args).output().map(|out| String::from_utf8_lossy(&out.stdout).into_owned()).unwrap_or_default()
}

/// A file copy the PHP page does (`copy()`), recorded in tests.
pub(super) fn copy(from: &str, to: &str) {
    if cfg!(test) {
        record(format!("copy {from} {to}"));
    } else if userland() {
        let _ = std::fs::copy(from, to);
    }
}

/// The commands recorded so far on this thread (tests).
#[cfg(test)]
pub(super) fn take_executed() -> Vec<String> {
    EXECUTED.with(|seen| std::mem::take(&mut *seen.borrow_mut()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn base64_like_php() {
        assert_eq!(base64_decode("aGVsbG8="), b"hello");
        assert_eq!(base64_decode("aGVs\nbG8"), b"hello");
    }

    #[test]
    fn php_validators() {
        assert!(is_hostname("lab-gate_1") && is_hostname("a.b") && !is_hostname("-x") && !is_hostname("a..b") && !is_hostname(""));
        assert!(is_domain("internal", false) && is_domain("home.arpa", false) && !is_domain("lab_x", false) && !is_domain(".", false) && is_domain(".", true));
        assert!(is_ipv4("192.0.2.1") && !is_ipv4("192.0.2.01") && !is_ipv4("192.0.2"));
        assert!(is_ipv6("2001:db8::1") && is_ipv6("fe80::1%vtnet0") && !is_ipv6("2001:db8::/64") && !is_ipv6("::1%lo0"));
        assert!(is_port("443") && !is_port("0") && !is_port("70000") && !is_port("80:90"));
        assert!(is_numeric("12") && is_numeric("1.5") && is_numeric(" 7") && !is_numeric("x") && !is_numeric(""));
        assert!(php_empty(Some(&json!("0"))) && php_empty(Some(&json!(""))) && !php_empty(Some(&json!("yes"))) && php_empty(None) && !php_empty(Some(&json!(true))));
    }

    #[test]
    fn lists_keep_their_place_and_leave_one_empty_element() {
        let mut document = Document::parse("<opnsense><system><hostname>a</hostname><dnsserver>192.0.2.1</dnsserver><dnsserver>192.0.2.2</dnsserver><domain>b</domain></system></opnsense>").unwrap();
        let system = document.root.child_mut("system");
        put_list(system, "dnsserver", &["198.51.100.1".to_string()]);
        let xml = document.to_xml().unwrap();
        assert!(xml.contains("<hostname>a</hostname>"));
        let at = xml.find("<dnsserver>198.51.100.1</dnsserver>").unwrap();
        assert!(at < xml.find("<domain>").unwrap(), "{xml}");
        let system = document.root.child_mut("system");
        put_list(system, "dnsserver", &[]);
        assert!(document.to_xml().unwrap().contains("<dnsserver/>"));
    }
}
