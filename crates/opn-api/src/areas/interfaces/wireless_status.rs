//! `/status_wireless.php?if=<if>` (Interfaces: Wireless: `<descr>` Status, the entry the
//! Interfaces menu adds per wireless interface) as JSON.
//!
//! - `GET  /api/interfaces/wireless_status/get/<if>`: both tables, parsed as the page parses
//!   `/sbin/ifconfig <dev> list scan` and `/sbin/ifconfig <dev> list sta` (stderr merged, the
//!   header line skipped, so an error line shows up as a row exactly like PHP shows it).
//! - `POST /api/interfaces/wireless_status/rescan/<if>`: `?rescanwifi=1`, i.e.
//!   `/sbin/ifconfig <dev> scan` and the page's one second sleep.
//!
//! `<dev>` is `get_real_interface(<if>)`.

use axum::response::Response;
use serde_json::{json, Value};

use super::php;
use crate::areas::Request;
use crate::App;

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    let name = request.arg(0).unwrap_or("").to_string();
    match request.action {
        "get" | "rescan" if name.is_empty() => Some(php::ok(json!({"result": "failed", "redirect": "/index.php"}))),
        "get" => {
            let document = crate::load_config(app).ok()?;
            let device = super::ifpage::real_interface_both(&document, &name).remove(0);
            let (scan, sta) = tokio::task::spawn_blocking(move || (ifconfig(&device, "scan"), ifconfig(&device, "sta"))).await.ok()?;
            Some(php::ok(json!({"if": name, "scan": parse_scan(&scan), "sta": parse_sta(&sta)})))
        }
        "rescan" if !request.is_get => {
            let document = crate::load_config(app).ok()?;
            let device = super::ifpage::real_interface_both(&document, &name).remove(0);
            tokio::task::spawn_blocking(move || {
                let _ = std::process::Command::new("/sbin/ifconfig").args([device.as_str(), "scan"]).output();
                std::thread::sleep(std::time::Duration::from_secs(1));
            })
            .await
            .ok()?;
            Some(php::ok(json!({"status": "ok"})))
        }
        "rescan" => Some(php::ok(json!({"status": "failed"}))),
        _ => None,
    }
}

/// `shell_safe('/sbin/ifconfig %s list %s 2>&1', ..., true)`: the output lines.
fn ifconfig(device: &str, what: &str) -> String {
    match std::process::Command::new("/sbin/ifconfig").args([device, "list", what]).output() {
        Ok(output) => format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr)),
        Err(_) => String::new(),
    }
}

/// shell_safe(..., true) splits the trimmed output into lines.
fn lines(output: &str) -> Vec<&str> {
    let trimmed = output.trim_end_matches(['\n', '\r']);
    if trimmed.is_empty() {
        return Vec::new();
    }
    trimmed.split('\n').collect()
}

/// A MAC address as the page's pattern `([0-9a-f][[0-9a-f]\:…)` matches it (each pair is
/// one hex digit followed by a hex digit or `[`).
fn find_mac(line: &str) -> Option<(usize, usize)> {
    let bytes = line.as_bytes();
    let hex = |b: u8| b.is_ascii_hexdigit();
    let second = |b: u8| b.is_ascii_hexdigit() || b == b'[';
    (0..bytes.len().saturating_sub(16)).find_map(|start| {
        let chunk = &bytes[start..start + 17];
        let ok = (0..6).all(|pair| {
            let at = pair * 3;
            hex(chunk[at]) && second(chunk[at + 1]) && (pair == 5 || chunk[at + 2] == b':')
        });
        ok.then_some((start, start + 17))
    })
}

/// PHP `preg_split('/[ ]+/', $text, $limit)`.
fn split_spaces(text: &str, limit: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while out.len() + 1 < limit {
        match rest.find(' ') {
            Some(at) => {
                out.push(rest[..at].to_string());
                rest = rest[at..].trim_start_matches(' ');
            }
            None => break,
        }
    }
    out.push(rest.to_string());
    out
}

/// "Nearby access points or ad-hoc peers": SSID is everything before the BSSID.
pub fn parse_scan(output: &str) -> Vec<Value> {
    lines(output)
        .into_iter()
        .skip(1)
        .map(|line| {
            let (ssid, bssid, rest) = match find_mac(line) {
                Some((start, end)) => (&line[..start], &line[start..end], Some(&line[end..])),
                None => (line, "", None),
            };
            let fields = rest.map(|rest| split_spaces(rest, 6)).unwrap_or_default();
            let at = |index: usize| fields.get(index).cloned().unwrap_or_default();
            json!({"ssid": ssid, "bssid": bssid, "chan": at(1), "rate": at(2), "rssi": at(3), "int": at(4), "caps": at(5)})
        })
        .collect()
}

/// "Associated or ad-hoc peers": ten space separated columns.
pub fn parse_sta(output: &str) -> Vec<Value> {
    lines(output)
        .into_iter()
        .skip(1)
        .map(|line| {
            let fields = split_spaces(line, usize::MAX);
            let at = |index: usize| fields.get(index).cloned().unwrap_or_default();
            json!({"addr": at(0), "aid": at(1), "chan": at(2), "rate": at(3), "rssi": at(4), "idle": at(5), "txseq": at(6), "rxseq": at(7), "caps": at(8), "erp": at(9)})
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // `ifconfig wlan0 list scan` / `list sta` on FreeBSD 14 (ath(4) station and hostap); the
    // guest has no wlan device, so these are the shapes the page parses.
    const SCAN: &str = "SSID/MESH ID                      BSSID              CHAN RATE    S:N     INT CAPS\n\
home-net                          a4:2b:b0:12:34:56    6   54M  -62:-96   100 EPS  RSN HTCAP WME\n\
Guest Wifi                        a4:2b:b0:12:34:57   36   54M  -71:-96   100 EP   RSN WPS\n\
                                  0e:18:d6:aa:bb:cc   11   54M  -80:-96   100 EPS  RSN\n";
    const STA: &str = "ADDR               AID CHAN RATE RSSI IDLE  TXSEQ  RXSEQ CAPS FLAG\n\
00:11:22:33:44:55    1    6  54M 31.0    0   1234  56789 EPS  AEPW RSN WME\n";

    #[test]
    fn scan_rows_split_like_status_wireless_php() {
        let rows = parse_scan(SCAN);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0]["ssid"], format!("home-net{}", " ".repeat(26)));
        assert_eq!(rows[0]["bssid"], "a4:2b:b0:12:34:56");
        assert_eq!((rows[0]["chan"].as_str(), rows[0]["rate"].as_str(), rows[0]["rssi"].as_str(), rows[0]["int"].as_str()), (Some("6"), Some("54M"), Some("-62:-96"), Some("100")));
        // The last field keeps the rest of the line (limit 6).
        assert_eq!(rows[0]["caps"], "EPS  RSN HTCAP WME");
        assert_eq!(rows[1]["ssid"], format!("Guest Wifi{}", " ".repeat(24)));
        assert_eq!(rows[2]["ssid"].as_str().unwrap().trim(), "", "hidden SSID");
    }

    #[test]
    fn station_rows_and_error_lines() {
        let rows = parse_sta(STA);
        assert_eq!(rows.len(), 1);
        assert_eq!((rows[0]["addr"].as_str(), rows[0]["aid"].as_str(), rows[0]["rssi"].as_str(), rows[0]["caps"].as_str(), rows[0]["erp"].as_str()), (Some("00:11:22:33:44:55"), Some("1"), Some("31.0"), Some("EPS"), Some("AEPW")));
        // On a non-wireless device the only line is the error, which is the skipped header.
        assert!(parse_scan("ifconfig: unable to get scan results\n").is_empty());
        assert!(parse_sta("").is_empty());
    }
}
