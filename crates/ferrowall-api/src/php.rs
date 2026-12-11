//! PHP behaviour the diagnostics controllers rely on, for values decoded from configd's JSON.

use serde_json::{Map, Value};

/// A PHP float as `json_encode()` writes it without `JSON_PRESERVE_ZERO_FRACTION`: a whole
/// number as an integer.
pub fn float(value: f64) -> Value {
    if value.is_finite() && value.fract() == 0.0 {
        if let Ok(whole) = format!("{value:.0}").parse::<i64>() {
            return Value::from(whole);
        }
    }
    serde_json::Number::from_f64(value).map_or(Value::Null, Value::Number)
}

/// `sprintf('%d', $value)`: truncated toward zero.
pub fn whole(value: f64) -> String {
    let text = format!("{:.0}", value.trunc());
    if text == "-0" {
        "0".into()
    } else {
        text
    }
}

/// An associative array as `json_encode()` writes it: `[]` when it has no entries.
pub fn array(entries: Map<String, Value>) -> Value {
    if entries.is_empty() {
        Value::Array(Vec::new())
    } else {
        Value::Object(entries)
    }
}

/// What `json_encode(json_decode($text, true))` writes: an object without keys, or with the
/// keys 0, 1, ... in order, is a PHP list and comes back as one.
pub fn assoc(value: Value) -> Value {
    match value {
        Value::Object(map) => {
            let listed = map
                .keys()
                .enumerate()
                .all(|(at, key)| *key == at.to_string());
            if listed {
                Value::Array(map.into_iter().map(|(_, item)| assoc(item)).collect())
            } else {
                Value::Object(
                    map.into_iter()
                        .map(|(key, item)| (key, assoc(item)))
                        .collect(),
                )
            }
        }
        Value::Array(list) => Value::Array(list.into_iter().map(assoc).collect()),
        other => other,
    }
}

/// A PHP array key as `json_encode()` writes it back as a value: a canonical decimal integer
/// (`zend_symtable_update()` makes it an integer key) as a number, anything else as text.
pub fn key_value(key: &str) -> Value {
    match key.parse::<i64>() {
        Ok(number) if number.to_string() == key => Value::from(number),
        _ => Value::String(key.to_string()),
    }
}

/// `(string)$value`.
pub fn string(value: &Value) -> String {
    match value {
        Value::Null | Value::Bool(false) => String::new(),
        Value::Bool(true) => "1".into(),
        Value::Number(number) => number.to_string(),
        Value::String(text) => text.clone(),
        Value::Array(_) | Value::Object(_) => "Array".into(),
    }
}

/// A value in arithmetic: its number, or a string's leading number (0 when none).
pub fn number(value: Option<&Value>) -> f64 {
    match value {
        Some(Value::Number(number)) => number.as_f64().unwrap_or(0.0),
        Some(Value::Bool(true)) => 1.0,
        Some(Value::String(text)) => {
            let text = text.trim_start();
            let end = text
                .char_indices()
                .take_while(|(at, c)| {
                    c.is_ascii_digit()
                        || matches!(c, '.' | 'e' | 'E')
                        || (*at == 0 && matches!(c, '-' | '+'))
                })
                .map(|(at, c)| at + c.len_utf8())
                .last()
                .unwrap_or(0);
            (0..=end)
                .rev()
                .find_map(|cut| text[..cut].parse::<f64>().ok())
                .unwrap_or(0.0)
        }
        _ => 0.0,
    }
}

/// PHP's `empty()`.
pub fn empty(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null | Value::Bool(false)) => true,
        Some(Value::Bool(true)) => false,
        Some(Value::Number(number)) => number.as_f64() == Some(0.0),
        Some(Value::String(text)) => text.is_empty() || text == "0",
        Some(Value::Array(list)) => list.is_empty(),
        Some(Value::Object(map)) => map.is_empty(),
    }
}

/// PHP's `empty()` of a string.
/// PHP's `trim()`: spaces, tabs, newlines, carriage returns, NUL and vertical tabs.
pub fn trim(text: &str) -> &str {
    text.trim_matches([' ', '\t', '\n', '\r', '\0', '\x0B'])
}

pub fn empty_text(text: &str) -> bool {
    text.is_empty() || text == "0"
}

/// `SanitizeFilter`'s `alnum`: only the ASCII letters and digits kept.
pub fn sanitize_alnum(text: &str) -> String {
    text.chars().filter(char::is_ascii_alphanumeric).collect()
}

/// `(int)filter_var($text, FILTER_SANITIZE_NUMBER_INT)`: the digits, `+` and `-` kept, and
/// the leading integer of those.
pub fn sanitized_int(text: &str) -> i64 {
    let kept: String = text
        .chars()
        .filter(|c| c.is_ascii_digit() || matches!(c, '+' | '-'))
        .collect();
    let mut digits = String::new();
    for (at, c) in kept.chars().enumerate() {
        if c.is_ascii_digit() || (at == 0 && matches!(c, '+' | '-')) {
            digits.push(c);
        } else {
            break;
        }
    }
    digits.parse().unwrap_or(0)
}

/// `number_format($value)`: rounded, with a comma between thousands.
pub fn number_format(value: f64) -> String {
    let rounded = format!("{:.0}", value.round());
    let (sign, digits) = match rounded.strip_prefix('-') {
        Some(digits) if digits != "0" => ("-", digits),
        Some(digits) => ("", digits),
        None => ("", rounded.as_str()),
    };
    let mut out = sign.to_string();
    for (at, c) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// `strip_tags()`: what lies between `<` and `>` goes; a `<` followed by whitespace is text.
pub fn strip_tags(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    let mut in_tag = false;
    while let Some(c) = chars.next() {
        if in_tag {
            if c == '>' {
                in_tag = false;
            }
        } else if c == '<' && chars.peek().is_some_and(|next| !next.is_whitespace()) {
            in_tag = true;
        } else {
            out.push(c);
        }
    }
    out
}

/// `date("D M j G:i:s T Y", $timestamp)` in `zone`.
pub fn date(timestamp: i64, zone: &jiff::tz::TimeZone) -> String {
    jiff::Timestamp::from_second(timestamp)
        .map(|at| {
            at.to_zoned(zone.clone())
                .strftime("%a %b %-d %-H:%M:%S %Z %Y")
                .to_string()
        })
        .unwrap_or_default()
}

/// `date($format, $timestamp)` in `zone`, for the format letters the pages' translations
/// use (`d j m n y Y H G i s`) and ISO 8601's (`c`, `P`); any other character is kept, a
/// backslash escaping the next.
pub fn date_format(format: &str, timestamp: i64, zone: &jiff::tz::TimeZone) -> String {
    let Ok(at) = jiff::Timestamp::from_second(timestamp) else {
        return String::new();
    };
    let at = at.to_zoned(zone.clone());
    let mut out = String::new();
    let mut chars = format.chars();
    while let Some(c) = chars.next() {
        match c {
            'd' => out.push_str(&format!("{:02}", at.day())),
            'j' => out.push_str(&at.day().to_string()),
            'm' => out.push_str(&format!("{:02}", at.month())),
            'n' => out.push_str(&at.month().to_string()),
            'y' => out.push_str(&format!("{:02}", at.year() % 100)),
            'Y' => out.push_str(&at.year().to_string()),
            'H' => out.push_str(&format!("{:02}", at.hour())),
            'G' => out.push_str(&at.hour().to_string()),
            'i' => out.push_str(&format!("{:02}", at.minute())),
            's' => out.push_str(&format!("{:02}", at.second())),
            'P' => {
                let seconds = at.offset().seconds();
                let sign = if seconds < 0 { '-' } else { '+' };
                let minutes = seconds.unsigned_abs() / 60;
                out.push_str(&format!("{sign}{:02}:{:02}", minutes / 60, minutes % 60));
            }
            'c' => out.push_str(&date_format("Y-m-d\\TH:i:sP", timestamp, zone)),
            '\\' => out.extend(chars.next()),
            other => out.push(other),
        }
    }
    out
}

pub use ferrowall_model::legacy_config::timezone as config_timezone;

/// `json_encode()` of a string with PHP's default flags: `/` escaped, and every character
/// beyond ASCII as `\uXXXX` (UTF-16).
pub fn json_string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '/' => out.push_str("\\/"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_ascii() && !c.is_ascii_control() => out.push(c),
            c => {
                let mut units = [0u16; 2];
                for unit in c.encode_utf16(&mut units) {
                    out.push_str(&format!("\\u{unit:04x}"));
                }
            }
        }
    }
    out.push('"');
    out
}

/// PHP 8's `==` between two strings: numerically when both are numeric.
pub fn loose_eq(a: &str, b: &str) -> bool {
    let numeric = |text: &str| {
        let trimmed = text.trim_start_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']);
        let trimmed = trimmed.trim_end_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']);
        if trimmed.is_empty() || trimmed.starts_with(|c: char| c.is_ascii_alphabetic()) {
            None
        } else {
            trimmed
                .parse::<f64>()
                .ok()
                .filter(|number| number.is_finite())
        }
    };
    match (numeric(a), numeric(b)) {
        (Some(x), Some(y)) => x == y,
        _ => a == b,
    }
}

/// `base64_decode($text)` (not strict): characters outside the alphabet are skipped,
/// padding is optional; `None` where PHP gives `false` (one character left over).
pub fn base64_decode(text: &str) -> Option<Vec<u8>> {
    use base64::engine::{general_purpose::GeneralPurpose, DecodePaddingMode};
    use base64::Engine;
    let kept: String = text
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '+' || *c == '/')
        .collect();
    if kept.len() % 4 == 1 {
        return None;
    }
    let engine = GeneralPurpose::new(
        &base64::alphabet::STANDARD,
        base64::engine::GeneralPurposeConfig::new()
            .with_decode_padding_mode(DecodePaddingMode::RequireNone)
            .with_decode_allow_trailing_bits(true),
    );
    engine.decode(kept).ok()
}

/// `uniqid()`: the time as 8 + 5 hex digits.
pub fn uniqid() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    format!("{:08x}{:05x}", now.as_secs(), now.subsec_micros())
}

/// `urlencode()`: letters, digits and `-_.` as they are, a space as `+`, every other byte
/// as `%XX`.
pub fn urlencode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' => {
                out.push(char::from(byte))
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// `htmlspecialchars($text, ENT_QUOTES | ENT_HTML401)`.
pub fn htmlspecialchars(text: &str) -> String {
    escape(text, true)
}

/// `htmlspecialchars($text, ENT_NOQUOTES | ENT_HTML401)`: quotes kept as they are.
pub fn htmlspecialchars_noquotes(text: &str) -> String {
    escape(text, false)
}

fn escape(text: &str, quotes: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '"' if quotes => out.push_str("&quot;"),
            '\'' if quotes => out.push_str("&#039;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(c),
        }
    }
    out
}

/// A PHP array key: an integer, or any other string.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Key {
    Int(i64),
    Text(String),
}

/// A decoded JSON value as the PHP array `json_decode($json, true)` and `(array)` give: an
/// object's keys (integer ones as integers), a list's positions, a scalar as one item.
fn as_php_array(value: &Value) -> Vec<(Key, Value)> {
    match value {
        Value::Object(entries) => entries
            .iter()
            .map(|(key, value)| {
                let key = key
                    .parse::<i64>()
                    .ok()
                    .filter(|number| number.to_string() == *key)
                    .map_or_else(|| Key::Text(key.clone()), Key::Int);
                (key, value.clone())
            })
            .collect(),
        Value::Array(items) => items
            .iter()
            .enumerate()
            .map(|(at, value)| {
                (
                    Key::Int(i64::try_from(at).unwrap_or(i64::MAX)),
                    value.clone(),
                )
            })
            .collect(),
        Value::Null => Vec::new(),
        other => vec![(Key::Int(0), other.clone())],
    }
}

/// A PHP array as `json_encode()` writes it: a list when its keys are 0, 1, 2…, else an
/// object.
fn from_php_array(entries: Vec<(Key, Value)>) -> Value {
    let listed = entries
        .iter()
        .enumerate()
        .all(|(at, (key, _))| *key == Key::Int(i64::try_from(at).unwrap_or(i64::MAX)));
    if listed {
        return Value::Array(entries.into_iter().map(|(_, value)| value).collect());
    }
    Value::Object(
        entries
            .into_iter()
            .map(|(key, value)| match key {
                Key::Int(number) => (number.to_string(), value),
                Key::Text(text) => (text, value),
            })
            .collect(),
    )
}

/// `array_merge_recursive($first, $second)`: integer keys renumbered and appended, a string
/// key both have merged again (two scalars becoming a list of both).
pub fn array_merge_recursive(first: &Value, second: &Value) -> Value {
    from_php_array(merge_entries(as_php_array(first), as_php_array(second)))
}

fn merge_entries(first: Vec<(Key, Value)>, second: Vec<(Key, Value)>) -> Vec<(Key, Value)> {
    let mut next = 0i64;
    let mut merged: Vec<(Key, Value)> = Vec::new();
    for (key, value) in first.into_iter().chain(second) {
        match key {
            Key::Int(_) => {
                merged.push((Key::Int(next), value));
                next += 1;
            }
            Key::Text(text) => {
                match merged
                    .iter_mut()
                    .find(|(found, _)| *found == Key::Text(text.clone()))
                {
                    Some((_, existing)) => {
                        let combined = merge_entries(as_php_array(existing), as_php_array(&value));
                        *existing = from_php_array(combined);
                    }
                    None => merged.push((Key::Text(text), value)),
                }
            }
        }
    }
    merged
}

/// `json_encode(simplexml_load_string($xml, 'SimpleXMLElement', LIBXML_NOCDATA))`: the root
/// as an object, `false` (`simplexml_load_string()` failing) for what doesn't parse.
pub fn simplexml_json(xml: &str) -> Value {
    match ferrowall_model::Document::parse(xml) {
        Ok(document) => simplexml_object(&document.root),
        Err(_) => Value::Bool(false),
    }
}

/// An element's own text: its text and CDATA children joined.
fn simplexml_text(element: &ferrowall_model::Element) -> String {
    element
        .children
        .iter()
        .filter_map(|node| match node {
            ferrowall_model::Node::Text(text) | ferrowall_model::Node::CData(text) => {
                Some(text.as_str())
            }
            _ => None,
        })
        .collect()
}

/// An element as SimpleXML's properties: `@attributes` first, then each child name once,
/// a list when it repeats; a leaf child is its text (its attributes dropped), an empty leaf
/// `{}`. An element with neither children nor attributes but text is `{"0": text}`.
fn simplexml_object(element: &ferrowall_model::Element) -> Value {
    let mut object = Map::new();
    if !element.attributes.is_empty() {
        let attributes: Map<String, Value> = element
            .attributes
            .iter()
            .map(|(name, value)| (name.clone(), Value::String(value.clone())))
            .collect();
        object.insert("@attributes".into(), Value::Object(attributes));
    }
    let children: Vec<&ferrowall_model::Element> = element.elements().collect();
    if children.is_empty() {
        let text = simplexml_text(element);
        if element.attributes.is_empty() && !text.trim().is_empty() {
            object.insert("0".into(), Value::String(text));
        }
        return Value::Object(object);
    }
    for child in &children {
        if object.contains_key(&child.name) {
            continue;
        }
        let same: Vec<Value> = children
            .iter()
            .filter(|other| other.name == child.name)
            .map(|other| simplexml_child(other))
            .collect();
        let value = if same.len() == 1 {
            same.into_iter().next().unwrap_or(Value::Null)
        } else {
            Value::Array(same)
        };
        object.insert(child.name.clone(), value);
    }
    Value::Object(object)
}

/// A child element's value: a leaf with text is the text, anything else an object.
fn simplexml_child(element: &ferrowall_model::Element) -> Value {
    let leaf = element.elements().next().is_none();
    let text = simplexml_text(element);
    if leaf && !text.trim().is_empty() {
        Value::String(text)
    } else {
        simplexml_object(element)
    }
}

/// The image types the dashboard and General settings take, as `getimagesize()` names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageType {
    Gif,
    Jpeg,
    Png,
}

impl ImageType {
    /// `image_type_to_mime_type()`.
    pub fn mime(self) -> &'static str {
        match self {
            ImageType::Gif => "image/gif",
            ImageType::Jpeg => "image/jpeg",
            ImageType::Png => "image/png",
        }
    }
}

/// `getimagesizefromstring($data)[2]` when it is a GIF, JPEG or PNG: the signature (`GIF`,
/// `\xff\xd8\xff`, the PNG one) and then what `php_handle_gif/jpeg/png()` read the size from,
/// failing as they do on data that ends first. Other types are `None`, as is anything the
/// dashboard and General settings refuse.
pub fn image_type(data: &[u8]) -> Option<ImageType> {
    if data.starts_with(b"GIF") {
        // Three version bytes skipped, then five read.
        return (data.len() >= 11).then_some(ImageType::Gif);
    }
    if data.starts_with(&[0xff, 0xd8, 0xff]) {
        return jpeg_has_frame(&data[3..]).then_some(ImageType::Jpeg);
    }
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        // Eight bytes skipped (the IHDR chunk's length and type), then nine read.
        return (data.len() >= 25).then_some(ImageType::Png);
    }
    None
}

/// `php_handle_jpeg()` without the extended info: whether a start-of-frame marker comes
/// before start of scan, end of image, a segment shorter than its length field, or the end.
/// `rest` follows the signature, whose last `0xff` starts the first marker.
fn jpeg_has_frame(rest: &[u8]) -> bool {
    let mut at = 0;
    let mut first = true;
    loop {
        // php_next_marker(): bytes up to an 0xff skipped (but not before the first), the
        // 0xff padding swallowed, then the marker.
        if !first {
            match rest[at..].iter().position(|&byte| byte == 0xff) {
                Some(found) => at += found + 1,
                None => return false,
            }
        }
        first = false;
        while rest.get(at) == Some(&0xff) {
            at += 1;
        }
        let Some(&marker) = rest.get(at) else {
            return false;
        };
        at += 1;
        match marker {
            0xc0..=0xcf if ![0xc4, 0xc8, 0xcc].contains(&marker) => return true,
            0xd9 | 0xda => return false,
            _ => {
                // php_skip_variable(): the length (short reads as nothing), under 2 stops.
                let length = match (rest.get(at), rest.get(at + 1)) {
                    (Some(&high), Some(&low)) => usize::from(u16::from_be_bytes([high, low])),
                    (Some(&high), None) => usize::from(high) << 8,
                    _ => 0,
                };
                if length < 2 {
                    return false;
                }
                at = (at + length).min(rest.len());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{array, base64_decode, date_format, image_type, ImageType};
    use serde_json::{json, Map};

    #[test]
    fn date_c_reads_as_php() {
        // date('c', 1767225660): ISO 8601 with the zone's offset.
        let utc = jiff::tz::TimeZone::UTC;
        assert_eq!(
            date_format("c", 1767225660, &utc),
            "2026-01-01T00:01:00+00:00"
        );
        let auckland = jiff::tz::TimeZone::get("Pacific/Auckland").unwrap();
        assert_eq!(
            date_format("c", 1767225660, &auckland),
            "2026-01-01T13:01:00+13:00"
        );
        let new_york = jiff::tz::TimeZone::get("America/New_York").unwrap();
        assert_eq!(date_format("P", 1767225660, &new_york), "-05:00");
        let kolkata = jiff::tz::TimeZone::get("Asia/Kolkata").unwrap();
        assert_eq!(date_format("\\c P", 1767225660, &kolkata), "c +05:30");
    }

    #[test]
    fn an_empty_array_is_encoded_as_a_list() {
        // json_encode([]) is "[]"; with keys it is an object.
        assert_eq!(array(Map::new()), json!([]));
        let mut keyed = Map::new();
        keyed.insert("1".into(), json!("a"));
        assert_eq!(array(keyed), json!({"1": "a"}));
    }

    #[test]
    fn base64_decode_skips_what_is_not_base64_as_php_does() {
        // Stored certificates are wrapped and may carry spaces.
        assert_eq!(
            base64_decode("aGVs\nbG8g\r\n d29y bGQ="),
            Some(b"hello world".to_vec())
        );
        assert_eq!(base64_decode("aGVsbG8"), Some(b"hello".to_vec()));
        assert_eq!(
            base64_decode("aGVsbG8g!d29ybGQ"),
            Some(b"hello world".to_vec())
        );
        // One character left over is not a byte: PHP's false.
        assert_eq!(base64_decode("aGVsb"), None);
    }

    #[test]
    fn image_types_read_as_getimagesizefromstring_does() {
        use base64::Engine;
        let png = base64::engine::general_purpose::STANDARD
            .decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==")
            .unwrap();
        assert_eq!(image_type(&png), Some(ImageType::Png));
        assert_eq!(ImageType::Png.mime(), "image/png");
        // The signature and the 17 bytes the size is read from: 25 in all.
        assert_eq!(image_type(&png[..25]), Some(ImageType::Png));
        assert_eq!(image_type(&png[..24]), None);
        assert_eq!(image_type(&png[..20]), None);
        // "GIF" and the 8 bytes after it.
        assert_eq!(
            image_type(b"GIFxx\x01\x00\x01\x00\x00\x00"),
            Some(ImageType::Gif)
        );
        assert_eq!(image_type(b"GIF89a\x01\x00"), None);
        // A JPEG's start of frame, found past an APP0 segment and padding.
        let jpeg = [
            0xff, 0xd8, 0xff, 0xe0, 0x00, 0x04, 0x00, 0x00, 0xff, 0xff, 0xc0, 0x00, 0x11,
        ];
        assert_eq!(image_type(&jpeg), Some(ImageType::Jpeg));
        // Stray bytes before a marker are skipped (PHP warns).
        let stray = [0xff, 0xd8, 0xff, 0xe0, 0x00, 0x02, 0x12, 0x34, 0xff, 0xc2];
        assert_eq!(image_type(&stray), Some(ImageType::Jpeg));
        // Start of scan or end of image first: no size.
        assert_eq!(image_type(&[0xff, 0xd8, 0xff, 0xda, 0x00]), None);
        // A segment length under 2.
        assert_eq!(
            image_type(&[0xff, 0xd8, 0xff, 0xe1, 0x00, 0x01, 0xff, 0xc0]),
            None
        );
        assert_eq!(
            image_type(b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>"),
            None
        );
        assert_eq!(image_type(b"GI"), None);
    }
}
