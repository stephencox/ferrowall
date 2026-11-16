//! `NetworkinsightController` and `DnsController::reverseLookup`.
//!
//! Path arguments are sanitized like `SanitizeFilter` (`alnum`, `int`,
//! `string`) and put in the configd event without further quoting, as PHP
//! builds it. `export` passes its arguments unsanitized, also as PHP does.

use std::cmp::Ordering;
use std::time::{Duration, Instant};

use axum::http::{header, HeaderValue};
use axum::response::{IntoResponse, Response};

use super::super::super::Request;
use super::{configd_text, php_loose_null};
use super::ordered::{self, J};
use crate::App;

const PROTOCOLS: &str = "/etc/protocols";
const SERVICES: &str = "/etc/services";

pub async fn answer(app: &App, request: &Request<'_>, action: &str) -> Option<Response> {
    let arg = |index: usize| request.arg(index);
    let response = match action {
        "timeserie" => {
            if !request.is_get {
                return Some(J::Arr(Vec::new()).into_response());
            }
            let event = format!(
                "netflow aggregate fetch {} {} {} {} {}",
                alnum(arg(0)),
                int(arg(2)),
                int(arg(3)),
                int(arg(4)),
                string(arg(5))
            );
            let reply = configd_text(app, &event).await;
            timeserie(&reply, &alnum(arg(0)), &string(arg(1)), &interfaces(app)).into_response()
        }
        "top" => {
            if !request.is_get {
                return Some(J::Arr(Vec::new()).into_response());
            }
            let filter = match (query(request, "filter_field"), query(request, "filter_value")) {
                (Some(fields), Some(values)) if !fields.is_empty() && !values.is_empty() => data_filter(&fields, &values),
                _ => String::new(),
            };
            let event = format!(
                "netflow aggregate top {} {} {} {} {} '{}' {}",
                alnum(arg(0)),
                int(arg(1)),
                int(arg(2)),
                string(arg(3)),
                string(arg(4)),
                filter,
                int(arg(5))
            );
            let reply = configd_text(app, &event).await;
            let protocols = protocols(&std::fs::read_to_string(PROTOCOLS).unwrap_or_default());
            let services = services(&std::fs::read_to_string(SERVICES).unwrap_or_default());
            top(&reply, &protocols, &services, &local_times).into_response()
        }
        "getmetadata" => {
            if !request.is_get {
                return Some(J::Arr(Vec::new()).into_response());
            }
            match ordered::decode(&configd_text(app, "netflow aggregate metadata json").await) {
                Some(metadata) if !php_loose_null(&metadata) => metadata.into_response(),
                _ => J::Arr(Vec::new()).into_response(),
            }
        }
        "getinterfaces" => interfaces(app).into_response(),
        "getprotocols" => protocols(&std::fs::read_to_string(PROTOCOLS).unwrap_or_default()).into_response(),
        "getservices" => services(&std::fs::read_to_string(SERVICES).unwrap_or_default()).into_response(),
        "export" => export(app, request).await,
        _ => return None,
    };
    Some(response)
}

// ---------- SanitizeFilter ----------

fn alnum(value: Option<&str>) -> String {
    value.unwrap_or("").chars().filter(char::is_ascii_alphanumeric).collect()
}

/// `(int) filter_var($value, FILTER_SANITIZE_NUMBER_INT)`.
fn int(value: Option<&str>) -> i64 {
    let kept: String = value.unwrap_or("").chars().filter(|ch| ch.is_ascii_digit() || *ch == '+' || *ch == '-').collect();
    let (negative, digits) = match kept.chars().next() {
        Some('-') => (true, &kept[1..]),
        Some('+') => (false, &kept[1..]),
        _ => (false, kept.as_str()),
    };
    let digits: String = digits.chars().take_while(char::is_ascii_digit).collect();
    let magnitude = digits.parse::<i64>().unwrap_or(if digits.is_empty() { 0 } else { i64::MAX });
    if negative {
        -magnitude
    } else {
        magnitude
    }
}

/// `htmlspecialchars($value, ENT_QUOTES | ENT_HTML401)`.
fn string(value: Option<&str>) -> String {
    let mut out = String::new();
    for ch in value.unwrap_or("").chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#039;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            other => out.push(other),
        }
    }
    out
}

// ---------- request parameters ----------

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => out.push(b' '),
            b'%' => {
                let hex = text.get(index + 1..index + 3).and_then(|hex| u8::from_str_radix(hex, 16).ok());
                match hex {
                    Some(byte) => {
                        out.push(byte);
                        index += 2;
                    }
                    None => out.push(b'%'),
                }
            }
            byte => out.push(byte),
        }
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Decoded `(key, value)` pairs of the query string.
fn query_pairs(request: &Request<'_>) -> Vec<(String, String)> {
    request
        .uri
        .query()
        .unwrap_or("")
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            (percent_decode(key), percent_decode(value))
        })
        .collect()
}

/// `$this->request->get($name)` for a scalar parameter.
fn query(request: &Request<'_>, name: &str) -> Option<String> {
    query_pairs(request).into_iter().filter(|(key, _)| key == name).map(|(_, value)| value).next_back()
}

// ---------- actions ----------

/// `getInterfacesAction`: device to description (or interface key), in config order.
fn interfaces(app: &App) -> J {
    let _guard = app.inner.gate.lock().expect("lock");
    let mut map = J::obj();
    if let Ok(document) = crate::load_config(app) {
        if let Some(interfaces) = document.root.child("interfaces") {
            for element in interfaces.element_children() {
                let text = |name: &str| element.child(name).map(|node| node.text()).unwrap_or_default();
                let descr = text("descr");
                let name = if descr.is_empty() { element.name.clone() } else { descr };
                map.set(&text("if"), J::Str(name));
            }
        }
    }
    map
}

/// `preg_split('/\s+/', $line)`.
fn split_ws(line: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut in_space = false;
    for (index, ch) in line.char_indices() {
        if ch.is_whitespace() {
            if !in_space {
                parts.push(&line[start..index]);
                in_space = true;
            }
        } else if in_space {
            start = index;
            in_space = false;
        }
    }
    parts.push(if in_space { "" } else { &line[start..] });
    parts
}

/// `getProtocolsAction`: number to name from `/etc/protocols`.
fn protocols(text: &str) -> J {
    let mut map = J::obj();
    for line in text.split('\n') {
        if line.len() > 1 && !line.starts_with('#') {
            let parts = split_ws(line);
            if parts.len() >= 4 {
                map.set(parts[1], J::str(parts[0]));
            }
        }
    }
    map
}

/// `getServicesAction`: port to service name from `/etc/services`.
fn services(text: &str) -> J {
    let mut map = J::obj();
    for line in text.split('\n') {
        if line.len() > 1 && !line.starts_with('#') {
            let parts = split_ws(line);
            if parts.len() >= 2 {
                let port = parts[1].trim().split('/').next().unwrap_or("");
                map.set(port, J::str(parts[0]));
            }
        }
    }
    map
}

/// PHP `ksort` on timestamps: numeric keys by value.
fn php_key_order(a: &str, b: &str) -> Ordering {
    match (a.parse::<i64>(), b.parse::<i64>()) {
        (Ok(x), Ok(y)) => x.cmp(&y),
        _ => a.cmp(b),
    }
}

/// `timeserieAction` after the configd call.
fn timeserie(reply: &str, provider: &str, measure: &str, interfaces: &J) -> J {
    let Some(graph) = ordered::decode(reply).filter(|value| !php_loose_null(value)) else {
        return J::Arr(Vec::new());
    };
    let mut slots = graph.entries();
    slots.sort_by(|a, b| php_key_order(&a.0, &b.0));
    let mut keys: Vec<String> = Vec::new();
    for (_, data) in &slots {
        for (key, _) in data.entries() {
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
    }
    let mut series: Vec<(String, Vec<J>)> = keys.iter().map(|key| (key.clone(), Vec::new())).collect();
    for (stamp, data) in &slots {
        for (key, values) in series.iter_mut() {
            let payload = data.get(key).filter(|payload| !payload.is_empty());
            let value = match payload {
                None => J::int(0),
                Some(payload) => {
                    let field = |name: &str| payload.get(name).cloned().unwrap_or(J::Null);
                    let ratio = |name: &str| field(name).php_number() / field("resolution").php_number();
                    match measure {
                        "octets" => field("octets"),
                        "packets" => field("packets"),
                        "octets_ps" => J::float(ratio("octets")),
                        "bps" => J::float(ratio("octets") * 8.0),
                        "packets_ps" => J::float(ratio("packets")),
                        _ => J::int(0),
                    }
                }
            };
            let time = J::str(stamp.clone()).php_number() as i64 * 1000;
            values.push(J::Arr(vec![J::int(time), value]));
        }
    }
    let mut result = Vec::new();
    for (key, values) in series {
        let mut record = J::obj();
        record.set("key", if ordered::is_int_key(&key) { J::int(key.parse().unwrap_or(0)) } else { J::Str(key.clone()) });
        record.set("values", J::Arr(values));
        if provider == "FlowInterfaceTotals" {
            let mut parts = key.split(',');
            let device = parts.next().unwrap_or("");
            if let Some(name) = interfaces.get(device).filter(|name| !name.is_empty()) {
                record.set("interface", name.clone());
            }
            record.set("direction", J::str(parts.next().unwrap_or("")));
        }
        result.push(record);
    }
    J::Arr(result)
}

/// `field1=value1,field2=value2`, as `topAction` joins the filter parameters.
fn data_filter(fields: &str, values: &str) -> String {
    let values: Vec<&str> = values.split(',').collect();
    let mut filter = String::new();
    for (index, field) in fields.split(',').enumerate() {
        if !filter.is_empty() {
            filter.push(',');
        }
        if let Some(value) = values.get(index) {
            filter.push_str(&format!("{field}={value}"));
        }
    }
    filter
}

/// `topAction` after the configd call: label ports by service and protocol
/// name, and format `last_seen` with `date('Y-m-d H:i:s')`.
fn top(reply: &str, protocols: &J, services: &J, times: &dyn Fn(&[i64]) -> Vec<String>) -> J {
    let Some(mut graph) = ordered::decode(reply).filter(J::is_array) else {
        return J::Arr(Vec::new());
    };
    let records: Vec<&mut J> = match &mut graph {
        J::Arr(items) => items.iter_mut().collect(),
        J::Obj(entries) => entries.iter_mut().map(|(_, value)| value).collect(),
        _ => Vec::new(),
    };
    let ported: Vec<&mut J> = records
        .into_iter()
        .filter(|record| record.isset("dst_port") || record.isset("service_port"))
        .collect();
    let stamps: Vec<i64> = ported
        .iter()
        .filter_map(|record| record.get("last_seen").filter(|seen| !seen.is_empty()).map(|seen| seen.php_number() as i64))
        .collect();
    let mut formatted = times(&stamps).into_iter();
    for record in ported {
        let port = if record.isset("dst_port") { record.get("dst_port") } else { record.get("service_port") };
        let port = port.map(J::php_string).unwrap_or_default();
        let protocol = match record.get("protocol").filter(|_| record.isset("protocol")).map(J::php_string) {
            Some(number) => protocols.get(&number).map(|name| format!(" ({})", name.php_string())).unwrap_or_default(),
            None => String::new(),
        };
        let label = services.get(&port).map(J::php_string).unwrap_or_else(|| port.clone());
        let seen = if record.get("last_seen").is_some_and(|seen| !seen.is_empty()) {
            formatted.next().unwrap_or_default()
        } else {
            String::new()
        };
        record.set("last_seen_str", J::Str(seen));
        record.set("label", J::Str(format!("{label}{protocol}")));
    }
    graph
}

/// `date('Y-m-d H:i:s', $ts)` in the firewall's time zone: FreeBSD
/// `date -r`, or UTC where that is not available.
fn local_times(stamps: &[i64]) -> Vec<String> {
    if stamps.is_empty() {
        return Vec::new();
    }
    let script = "for t in \"$@\"; do /bin/date -r \"$t\" '+%Y-%m-%d %H:%M:%S' || exit 1; done";
    let output = std::process::Command::new("/bin/sh")
        .arg("-c")
        .arg(script)
        .arg("sh")
        .args(stamps.iter().map(i64::to_string))
        .stderr(std::process::Stdio::null())
        .output();
    if let Ok(output) = output {
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        let lines: Vec<String> = text.lines().map(str::to_string).collect();
        if output.status.success() && lines.len() == stamps.len() {
            return lines;
        }
    }
    stamps.iter().map(|stamp| utc_time(*stamp)).collect()
}

fn utc_time(stamp: i64) -> String {
    let days = stamp.div_euclid(86_400);
    let seconds = stamp.rem_euclid(86_400);
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}", seconds / 3600, seconds % 3600 / 60, seconds % 60)
}

/// `exportAction`: the CSV from configd as a download named after the provider.
async fn export(app: &App, request: &Request<'_>) -> Response {
    let provider = request.arg(0).unwrap_or("");
    let disposition = HeaderValue::from_str(&format!("attachment; filename={provider}.csv"))
        .unwrap_or_else(|_| HeaderValue::from_static("attachment"));
    let resolution = request.arg(3).unwrap_or("");
    let body = if request.is_get && !provider.is_empty() && !resolution.is_empty() {
        let event = format!(
            "netflow aggregate export {provider} {} {} {resolution}",
            request.arg(1).unwrap_or(""),
            request.arg(2).unwrap_or("")
        );
        configd_text(app, &event).await
    } else {
        String::new()
    };
    (
        [(header::CONTENT_TYPE, HeaderValue::from_static("application/octet-stream")), (header::CONTENT_DISPOSITION, disposition)],
        body,
    )
        .into_response()
}

/// `DnsController::reverseLookupAction`: each valid address by
/// `gethostbyaddr` (here `getent hosts`), anything else as given.
pub async fn reverse_lookup(request: &Request<'_>) -> Response {
    // `address=x` is one address, `address[]=x&address[]=y` a list.
    let mut addresses: Option<Vec<String>> = None;
    for (key, value) in query_pairs(request) {
        if key == "address" {
            addresses = Some(vec![value]);
        } else if key.starts_with("address[") {
            addresses.get_or_insert_with(Vec::new).push(value);
        }
    }
    let Some(addresses) = addresses.filter(|_| request.is_get) else {
        return axum::http::StatusCode::OK.into_response();
    };
    let resolved = tokio::task::spawn_blocking(move || {
        let mut map = J::obj();
        for address in addresses {
            let name = if address.parse::<std::net::IpAddr>().is_ok() { gethostbyaddr(&address) } else { address.clone() };
            map.set(&address, J::Str(name));
        }
        map
    })
    .await
    .unwrap_or_else(|_| J::obj());
    resolved.into_response()
}

/// The first name `getent hosts` gives for `address`, or the address.
fn gethostbyaddr(address: &str) -> String {
    let child = std::process::Command::new("getent")
        .args(["hosts", address])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn();
    let Ok(mut child) = child else {
        return address.to_string();
    };
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return address.to_string();
            }
        }
    }
    let Ok(output) = child.wait_with_output() else {
        return address.to_string();
    };
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .map(str::to_string)
        .unwrap_or_else(|| address.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizers_match_php() {
        assert_eq!(alnum(Some("FlowInterface Totals;rm")), "FlowInterfaceTotalsrm");
        assert_eq!(int(Some("1794708759")), 1_794_708_759);
        assert_eq!(int(Some("12a3")), 123);
        assert_eq!(int(Some("-5x")), -5);
        assert_eq!(int(None), 0);
        assert_eq!(string(Some("if,direction")), "if,direction");
        assert_eq!(string(Some("a'b<c>")), "a&#039;b&lt;c&gt;");
        assert_eq!(percent_decode("if%2Cservice_port+x%zz"), "if,service_port x%zz");
        assert_eq!(data_filter("if,service_port", "vtnet0,443"), "if=vtnet0,service_port=443");
        assert_eq!(data_filter("if,src_addr", "vtnet0"), "if=vtnet0,");
        assert_eq!(utc_time(1_794_715_972), "2026-11-15 04:12:52");
        assert_eq!(utc_time(0), "1970-01-01 00:00:00");
    }

    #[test]
    fn protocols_and_services_parse_like_php() {
        let protocols_text = "# comment\nip\t0\tIP\t\t# internet protocol, pseudo protocol number\nhopopt\t0\tHOPOPT\nicmp\t1\tICMP\t\t# internet control message protocol\ntcp\t6\tTCP\t\t# transmission control protocol\n";
        assert_eq!(protocols(protocols_text).to_text(), r#"{"0":"ip","1":"icmp","6":"tcp"}"#);
        let services_text = "tcpmux\t\t1/tcp\t   # TCP Port Service Multiplexer\ndomain\t\t53/tcp\t   #Domain Name Server\ndomain\t\t53/udp\nhttp\t\t80/tcp\t   www www-http\n";
        assert_eq!(services(services_text).to_text(), r#"{"1":"tcpmux","53":"domain","80":"http"}"#);
        assert_eq!(protocols("").to_text(), "[]");
        assert_eq!(split_ws("a  b "), ["a", "b", ""]);
        assert_eq!(split_ws(" a"), ["", "a"]);
    }

    #[test]
    fn timeserie_zero_fills_and_names_interfaces() {
        // Guest reply with capture off: every slot empty, so PHP returns [].
        assert_eq!(timeserie(r#"{"1794600000":{},"1794600030":{}}"#, "FlowInterfaceTotals", "bps", &J::obj()).to_text(), "[]");
        assert_eq!(timeserie("", "FlowInterfaceTotals", "bps", &J::obj()).to_text(), "[]");
        let mut interfaces = J::obj();
        interfaces.set("vtnet0", J::str("lan"));
        let reply = r#"{"1794600030":{"vtnet0,out":{"octets":300,"packets":3,"resolution":30}},"1794600000":{"vtnet0,in":{"octets":601,"packets":7,"resolution":30},"vtnet9,in":{"octets":30,"packets":1,"resolution":30}}}"#;
        let result = timeserie(reply, "FlowInterfaceTotals", "bps", &interfaces);
        assert_eq!(
            result.to_text(),
            concat!(
                r#"[{"key":"vtnet0,in","values":[[1794600000000,160.26666666666668],[1794600030000,0]],"interface":"lan","direction":"in"},"#,
                r#"{"key":"vtnet9,in","values":[[1794600000000,8],[1794600030000,0]],"direction":"in"},"#,
                r#"{"key":"vtnet0,out","values":[[1794600000000,0],[1794600030000,80]],"interface":"lan","direction":"out"}]"#
            )
        );
        let octets = timeserie(reply, "FlowSourceAddrTotals", "octets", &interfaces);
        assert_eq!(octets.get("0").and_then(|record| record.get("values")).unwrap().to_text(), "[[1794600000000,601],[1794600030000,0]]");
        assert!(octets.get("0").unwrap().get("direction").is_none());
    }

    #[test]
    fn top_labels_ports_and_formats_last_seen() {
        let protocols = protocols("tcp\t6\tTCP\t\t# tcp\nudp\t17\tUDP\t\t# udp\n");
        let services = services("https\t\t443/tcp\nhttps\t\t443/udp\n");
        let reply = r#"[{"dst_port":443,"protocol":6,"total":5000,"last_seen":1794715972},{"dst_port":5353,"protocol":17,"total":10,"last_seen":0},{"src_addr":"10.0.2.2","total":4}]"#;
        let result = top(reply, &protocols, &services, &|stamps: &[i64]| stamps.iter().map(|stamp| utc_time(*stamp)).collect());
        assert_eq!(
            result.to_text(),
            concat!(
                r#"[{"dst_port":443,"protocol":6,"total":5000,"last_seen":1794715972,"last_seen_str":"2026-11-15 04:12:52","label":"https (tcp)"},"#,
                r#"{"dst_port":5353,"protocol":17,"total":10,"last_seen":0,"last_seen_str":"","label":"5353 (udp)"},"#,
                r#"{"src_addr":"10.0.2.2","total":4}]"#
            )
        );
        // Guest reply with capture off.
        assert_eq!(top("[]", &protocols, &services, &local_times).to_text(), "[]");
        assert_eq!(top("", &protocols, &services, &local_times).to_text(), "[]");
    }
}
