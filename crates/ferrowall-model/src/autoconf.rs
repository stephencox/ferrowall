//! `library/OPNsense/Interface/Autoconf.php`: what an interface's DHCP or SLAAC client left
//! in `/tmp` (`<if>[:slaac]_<type>[v6]`): its router, nameservers, prefix and search domain.

use std::path::Path;

use serde_json::{Map, Value};

/// `get($if, $type, $ipproto)`: the first such file's content, trimmed, or `None` without one.
pub fn get(tmp: &Path, device: &str, kind: &str, family: &str) -> Option<String> {
    let suffix = if family == "inet6" { "v6" } else { "" };
    ["", ":slaac"].iter().find_map(|slaac| {
        std::fs::read_to_string(tmp.join(format!("{device}{slaac}_{kind}{suffix}")))
            .ok()
            .map(|found| found.trim().to_string())
    })
}

/// `all($if)`: each kind found, with what each family's file holds (IPv4's first).
pub fn all(tmp: &Path, device: &str) -> Map<String, Value> {
    let mut result = Map::new();
    for family in ["inet", "inet6"] {
        for kind in ["nameserver", "prefix", "router", "searchdomain"] {
            if let Some(content) = get(tmp, device, kind, family) {
                let entry = result
                    .entry(kind)
                    .or_insert_with(|| Value::Array(Vec::new()));
                if let Value::Array(found) = entry {
                    found.push(Value::String(content));
                }
            }
        }
    }
    result
}
