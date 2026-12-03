//! What the interface pages share: an array entry's text, a posted list position, and the
//! system's wireless radios (`net.wlan.devices`), which count as hardware.

use serde_json::Value;

use super::legacy::Visit;
use super::legacy_util::text;

const RADIOS: &str = "system sysctl values net.wlan.devices";

/// An entry's field as text (`(string)$entry[$key]`), nothing when it is missing.
pub(super) fn field(entry: &Value, key: &str) -> String {
    entry.get(key).map(crate::php::string).unwrap_or_default()
}

/// `isset($a_list[$id])` for a posted id: the position, as PHP's integer key.
pub(super) fn posted_id(post: &Value, count: usize) -> Option<usize> {
    let id = text(post, "id");
    id.parse::<usize>()
        .ok()
        .filter(|index| index.to_string() == id && *index < count)
}

/// The wireless radios, as `get_interface_list()` reads `net.wlan.devices`.
pub(super) fn radios(visit: &Visit) -> Vec<String> {
    let answer: Value = serde_json::from_str(&visit.configd(RADIOS)).unwrap_or(Value::Null);
    let devices = answer
        .get("net.wlan.devices")
        .map(crate::php::string)
        .unwrap_or_default();
    if devices.is_empty() {
        return Vec::new();
    }
    devices.split(' ').map(str::to_string).collect()
}
