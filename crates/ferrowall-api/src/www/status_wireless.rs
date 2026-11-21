//! `www/status_wireless.php`: a wireless interface's nearby access points (or ad-hoc peers)
//! and its associated stations, as the page reads them from `ifconfig <device> list scan`
//! and `list sta` (through the interfaces helper) and splits each line. Without `?if=` the
//! page sends the browser to `/index.php`; `rescanwifi` asks for a scan first, then reloads.

use ferrowall_model::interfaces_inc::get_real_interface;
use ferrowall_model::Error;
use regex::Regex;
use serde_json::{json, Value};

use super::legacy::{Page, Saved, Visit};
use super::legacy_util::text;
use crate::backend::configdp;

pub const PAGE: Page = Page {
    name: "status_wireless.php",
    get,
    post,
    prefetch: &[],
    reads: false,
};

/// `shell_safe('/sbin/ifconfig %s list <what> 2>&1', …, true)`: the lines, the header
/// dropped (`array_shift()`).
fn listed(visit: &Visit, device: &str, what: &str) -> Vec<String> {
    let answer = visit.configd(&configdp("ferrowall interfaces list", &[device, what]));
    let mut lines: Vec<String> = answer.trim_end().lines().map(str::to_string).collect();
    if !lines.is_empty() {
        lines.remove(0);
    }
    lines
}

/// A scan line: the SSID before the BSSID (`preg_split()` at the MAC, as the page's
/// pattern finds it), then the rest split at runs of spaces into six.
pub fn scan_row(line: &str) -> Vec<String> {
    // The page's class `[[0-9a-f]` also takes "[" (upstream-php-bugs #24).
    let pair = r"[0-9a-f][\[0-9a-f]";
    let found = Regex::new(&format!("(?i){pair}(?::{pair}){{5}}"))
        .ok()
        .and_then(|mac| mac.find(line).map(|found| (found.start(), found.end())));
    let (ssid, bssid, rest) = match found {
        Some((start, end)) => (&line[..start], &line[start..end], &line[end..]),
        None => (line, "", ""),
    };
    let parts = collapse_spaces(rest, 6).unwrap_or_default();
    let at = |index: usize| parts.get(index).cloned().unwrap_or_default();
    vec![
        ssid.to_string(),
        bssid.to_string(),
        at(1),
        at(2),
        at(3),
        at(4),
        at(5),
    ]
}

/// `preg_split("/[ ]+/", $text, $limit)`.
fn collapse_spaces(text: &str, limit: usize) -> Option<Vec<String>> {
    let spaces = Regex::new("[ ]+").ok()?;
    Some(spaces.splitn(text, limit).map(str::to_string).collect())
}

/// A station line, split at runs of spaces.
pub fn station_row(line: &str) -> Vec<String> {
    collapse_spaces(line, usize::MAX).unwrap_or_default()
}

fn get(visit: &Visit) -> Result<Value, Error> {
    let name = text(&visit.query, "if");
    // "if no interface is provided this invoke is invalid"
    if name.is_empty() {
        return Ok(json!({ "redirect": "/index.php" }));
    }
    let device = get_real_interface(visit.doc, &name, "all");
    if !text(&visit.query, "rescanwifi").is_empty() {
        visit.configd(&configdp("ferrowall interfaces scan", &[&device]));
        return Ok(
            json!({ "redirect": format!("/status_wireless.php?if={}", crate::php::urlencode(&name)) }),
        );
    }
    let scan: Vec<Vec<String>> = listed(visit, &device, "scan")
        .iter()
        .map(|line| scan_row(line))
        .collect();
    let stations: Vec<Vec<String>> = listed(visit, &device, "sta")
        .iter()
        .map(|line| station_row(line))
        .collect();
    Ok(json!({ "if": name, "scan": scan, "stations": stations }))
}

/// The page has no save: its form only carries the interface.
fn post(_: &mut Visit, _: &Value) -> Saved {
    Saved::Page {
        answer: json!({ "result": "unchanged" }),
        write: None,
        steps: Vec::new(),
    }
}
