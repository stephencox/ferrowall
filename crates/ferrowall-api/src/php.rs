//! PHP behaviour the diagnostics controllers rely on, for values decoded from configd's JSON.

use serde_json::Value;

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
