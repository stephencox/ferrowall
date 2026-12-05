//! Twins of the `util.inc` and `guiconfig.inc` functions the legacy pages validate with.

use std::net::{Ipv4Addr, Ipv6Addr};

use ferrowall_model::gettext::Catalog;
use ferrowall_model::sprintf;
use serde_json::Value;

/// One label of a host name: letters, digits and `_`, and `-` inside.
fn label(text: &str, underscore: bool) -> bool {
    let ok = |byte: u8| byte.is_ascii_alphanumeric() || (underscore && byte == b'_');
    let bytes = text.as_bytes();
    match bytes {
        [] => false,
        [one] => ok(*one),
        [first, middle @ .., last] => {
            ok(*first) && ok(*last) && middle.iter().all(|byte| ok(*byte) || *byte == b'-')
        }
    }
}

/// `is_hostname()`: dot-separated labels of letters, digits, `_` and inner `-`.
pub fn is_hostname(text: &str) -> bool {
    text.split('.').all(|part| label(part, true))
}

/// `is_domain($domain, $allow_root)`: as a host name without `_`; `.` alone when allowed.
pub fn is_domain(text: &str, allow_root: bool) -> bool {
    text.split('.').all(|part| label(part, false)) || (allow_root && text == ".")
}

pub use ferrowall_model::filter_inc::{is_ipaddr, is_ipaddrv4, is_ipaddrv6};

/// `is_subnet()`: 4 or 6 for an address and prefix of that family.
pub fn subnet_family(text: &str) -> Option<u8> {
    let (address, bits) = text.split_once('/')?;
    if bits.is_empty() || bits.len() > 3 || !bits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let bits: u32 = bits.parse().ok()?;
    let v4_shape = (7..=15).contains(&address.len())
        && address
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte == b'.');
    let v6_shape = (2..=39).contains(&address.len())
        && address
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() || byte == b':');
    if v4_shape && is_ipaddrv4(address) && bits <= 32 {
        return Some(4);
    }
    if v6_shape && is_ipaddrv6(address) && bits <= 128 {
        return Some(6);
    }
    None
}

/// `ip_in_subnet()`.
pub fn ip_in_subnet(address: &str, subnet: &str) -> bool {
    let Some((network, bits)) = subnet.split_once('/') else {
        return false;
    };
    let bits: u32 = bits.trim().parse().unwrap_or(0);
    if is_ipaddrv6(address) {
        let (Ok(address), Ok(network)) = (address.parse::<Ipv6Addr>(), network.parse::<Ipv6Addr>())
        else {
            return false;
        };
        let mask = u128::MAX.checked_shl(128 - bits.min(128)).unwrap_or(0);
        return u128::from(address) & mask == u128::from(network) & mask;
    }
    if is_ipaddrv4(address) && is_ipaddrv4(network) && bits <= 32 {
        let (Ok(address), Ok(network)) = (address.parse::<Ipv4Addr>(), network.parse::<Ipv4Addr>())
        else {
            return false;
        };
        let mask = u32::MAX.checked_shl(32 - bits).unwrap_or(0);
        return u32::from(address) & mask == u32::from(network) & mask;
    }
    false
}

/// `gen_subnet()` and `gen_subnetv6()`: the network of an address and prefix length.
pub fn gen_subnet(address: &str, bits: u32) -> String {
    if let Ok(v4) = address.parse::<Ipv4Addr>() {
        let mask = u32::MAX.checked_shl(32 - bits.min(32)).unwrap_or(0);
        return Ipv4Addr::from(u32::from(v4) & mask).to_string();
    }
    if let Ok(v6) = address.parse::<Ipv6Addr>() {
        let mask = u128::MAX.checked_shl(128 - bits.min(128)).unwrap_or(0);
        return Ipv6Addr::from(u128::from(v6) & mask).to_string();
    }
    String::new()
}

/// `do_input_validation()`: control characters in any posted text, then each required
/// field that is empty, with the field's description (or its name).
pub fn do_input_validation(
    post: &Value,
    required: &[(&str, &str)],
    catalog: &Catalog,
    errors: &mut Vec<String>,
) {
    if let Value::Object(fields) = post {
        for (name, value) in fields {
            if let Value::String(text) = value {
                let bad = text
                    .bytes()
                    .any(|byte| matches!(byte, 0x00..=0x08 | 0x0b | 0x0c | 0x0e..=0x1f));
                if bad {
                    let descr = required
                        .iter()
                        .find(|(field, _)| field == name)
                        .map_or(name.as_str(), |(_, descr)| catalog.gettext(descr));
                    errors.push(sprintf(
                        catalog.gettext("The field %s contains invalid characters."),
                        &[descr],
                    ));
                }
            }
        }
    }
    for (field, descr) in required {
        if empty(post.get(*field)) {
            errors.push(sprintf(
                catalog.gettext("The field %s is required."),
                &[catalog.gettext(descr)],
            ));
        }
    }
}

/// PHP's `empty()` of a posted value.
pub fn empty(value: Option<&Value>) -> bool {
    crate::php::empty(value)
}

/// A posted value as the text PHP reads it.
pub fn text(post: &Value, name: &str) -> String {
    post.get(name).map(crate::php::string).unwrap_or_default()
}

/// A posted list (`name[]`): its items as text.
pub fn list(post: &Value, name: &str) -> Vec<String> {
    match post.get(name) {
        Some(Value::Array(items)) => items.iter().map(crate::php::string).collect(),
        Some(Value::String(text)) if !text.is_empty() => vec![text.clone()],
        _ => Vec::new(),
    }
}

/// guiconfig.inc's `$wlan_modes`: a wireless mode's label, untranslated as the pages show
/// it (an unknown mode shows nothing).
pub const WLAN_MODES: &[(&str, &str)] = &[
    ("bss", "Infrastructure (BSS)"),
    ("adhoc", "Ad-hoc (IBSS)"),
    ("hostap", "Access Point"),
];

pub fn wlan_mode(mode: &str) -> &'static str {
    WLAN_MODES
        .iter()
        .find(|(known, _)| *known == mode)
        .map_or("", |(_, label)| label)
}

/// PHP 8's `$text < $number`: as numbers when the string is numeric, else as strings.
pub fn below(text: &str, number: i64) -> bool {
    if ferrowall_model::is_numeric(text) {
        text.trim()
            .parse::<f64>()
            .is_ok_and(|value| value < number as f64)
    } else {
        text < number.to_string().as_str()
    }
}

/// PHP 8's `$text > $number`: as numbers when the string is numeric, else as strings.
pub fn above(text: &str, number: i64) -> bool {
    if ferrowall_model::is_numeric(text) {
        text.trim()
            .parse::<f64>()
            .is_ok_and(|value| value > number as f64)
    } else {
        text > number.to_string().as_str()
    }
}

/// `filter_var($text, FILTER_SANITIZE_NUMBER_INT) != $text`: whether keeping only the
/// digits, `+` and `-` changes the text, compared as PHP's `!=` compares two strings.
pub fn sanitized_differs(text: &str) -> bool {
    let kept: String = text
        .chars()
        .filter(|c| c.is_ascii_digit() || matches!(c, '+' | '-'))
        .collect();
    !crate::php::loose_eq(&kept, text)
}

/// `make_config_revision_entry()`: who saved (`<user>@<address>`), when (`%0.2f` of
/// `microtime(true)`) and `<script> made changes`.
pub fn make_config_revision_entry(visit: &super::legacy::Visit) -> Value {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |elapsed| elapsed.as_secs_f64());
    serde_json::json!({
        "username": visit.revision.username,
        "time": format!("{now:.2}"),
        "description": format!("{} made changes", visit.revision.uri),
    })
}

/// `is_subsystem_dirty($subsystem)`: a change saved but not yet applied
/// (`<subsystem>.dirty` in `tmp`, the GUI's /var/lib/php/tmp since 26.7.10).
pub fn is_subsystem_dirty(tmp: &std::path::Path, subsystem: &str) -> bool {
    tmp.join(format!("{subsystem}.dirty")).exists()
}

/// `mark_subsystem_dirty($subsystem)`: `touch()` of the marker.
pub fn mark_subsystem_dirty(tmp: &std::path::Path, subsystem: &str) -> std::io::Result<()> {
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(tmp.join(format!("{subsystem}.dirty")))
        .map(drop)
}

/// `clear_subsystem_dirty($subsystem)`: `@unlink()`, quiet when there is none.
pub fn clear_subsystem_dirty(tmp: &std::path::Path, subsystem: &str) {
    // As PHP's `@unlink()`: a marker already gone is the wanted state.
    let _ = std::fs::remove_file(tmp.join(format!("{subsystem}.dirty")));
}

/// `glob("/dev/cua?[0-9]{,.[0-9]}", GLOB_BRACE)` with each `/dev/` cut: the serial ports,
/// `cua?N` then `cua?N.N` (the brace's order, each sorted).
pub fn serial_ports(dev_dir: &std::path::Path) -> Vec<String> {
    let names: Vec<String> = std::fs::read_dir(dev_dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    let matches = |dotted: bool| {
        let mut found: Vec<String> = names
            .iter()
            .filter(|name| {
                let bytes = name.as_bytes();
                let tail = bytes.get(5..).unwrap_or_default();
                name.starts_with("cua")
                    && bytes.len() >= 5
                    && bytes[4].is_ascii_digit()
                    && if dotted {
                        tail.len() == 2 && tail[0] == b'.' && tail[1].is_ascii_digit()
                    } else {
                        tail.is_empty()
                    }
            })
            .cloned()
            .collect();
        found.sort();
        found
    };
    let mut ports = matches(false);
    ports.extend(matches(true));
    ports
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_subsystem_is_dirty_while_its_marker_exists() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(!is_subsystem_dirty(tmp.path(), "interfaces"));
        mark_subsystem_dirty(tmp.path(), "interfaces").unwrap();
        assert!(tmp.path().join("interfaces.dirty").exists());
        assert!(is_subsystem_dirty(tmp.path(), "interfaces"));
        clear_subsystem_dirty(tmp.path(), "interfaces");
        assert!(!is_subsystem_dirty(tmp.path(), "interfaces"));
        clear_subsystem_dirty(tmp.path(), "interfaces");
    }
}
