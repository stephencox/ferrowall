//! `json_encode()`: `/` as `\/` unless `JSON_UNESCAPED_SLASHES`, non-ASCII as `\uXXXX`
//! (surrogate pairs above U+FFFF), and floats as PHP prints them with
//! `serialize_precision = -1`. Object keys keep their order, as PHP's arrays do.

use std::fmt::Write;

use serde_json::Value;

/// `json_encode($value)`, or with `JSON_UNESCAPED_SLASHES`.
pub fn encode(value: &Value, unescaped_slashes: bool) -> String {
    let mut out = String::new();
    encode_into(&mut out, value, unescaped_slashes);
    out
}

/// [`encode`], onto `out`.
pub fn encode_into(out: &mut String, value: &Value, unescaped_slashes: bool) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(flag) => out.push_str(if *flag { "true" } else { "false" }),
        Value::Number(number) => match number.as_f64() {
            Some(float) if number.is_f64() => out.push_str(&php_float(float)),
            _ => out.push_str(&number.to_string()),
        },
        Value::String(text) => encode_string(out, text, unescaped_slashes),
        Value::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                encode_into(out, item, unescaped_slashes);
            }
            out.push(']');
        }
        Value::Object(entries) => {
            out.push('{');
            for (index, (key, item)) in entries.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                encode_string(out, key, unescaped_slashes);
                out.push(':');
                encode_into(out, item, unescaped_slashes);
            }
            out.push('}');
        }
    }
}

pub fn encode_string(out: &mut String, text: &str, unescaped_slashes: bool) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '/' if !unescaped_slashes => out.push_str("\\/"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if u32::from(c) < 0x20 || !c.is_ascii() => {
                let mut units = [0u16; 2];
                for unit in c.encode_utf16(&mut units) {
                    let _ = write!(out, "\\u{unit:04x}");
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// A float as `json_encode()` writes it: the shortest digits that read back, in fixed
/// notation unless the exponent is below -4 or above 16, where it is `d.ddde±x` (at least
/// one digit after the point). A whole number has no `.0`.
fn php_float(value: f64) -> String {
    let sign = if value.is_sign_negative() { "-" } else { "" };
    let scientific = format!("{:e}", value.abs());
    let (mantissa, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let exponent: i32 = exponent.parse().unwrap_or(0);
    // The decimal point's place after the first digit, as zend_gcvt() counts it.
    let point = exponent + 1;
    if !(-3..=17).contains(&point) {
        let rest = if digits.len() > 1 { &digits[1..] } else { "0" };
        let exp_sign = if exponent < 0 { '-' } else { '+' };
        return format!("{sign}{}.{rest}e{exp_sign}{}", &digits[..1], exponent.abs());
    }
    let length = i32::try_from(digits.len()).unwrap_or(i32::MAX);
    let text = if point <= 0 {
        format!("0.{}{digits}", "0".repeat(point.unsigned_abs() as usize))
    } else if point >= length {
        format!("{digits}{}", "0".repeat((point - length) as usize))
    } else {
        let (whole, fraction) = digits.split_at(point as usize);
        format!("{whole}.{fraction}")
    };
    format!("{sign}{text}")
}
