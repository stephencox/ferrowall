//! The few PHP conversions whose results end up in config.xml or its file names.

/// `intval()` of a string: leading whitespace, an optional sign and the digits that
/// follow; anything else gives 0. Out-of-range values saturate, as PHP's do.
pub(crate) fn intval(text: &str) -> i64 {
    let text = text.trim_start_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']);
    let (negative, digits) = match text.as_bytes().first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    let digits = &digits[..digits
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(digits.len())];
    let magnitude = digits.bytes().fold(0i64, |value, digit| {
        value
            .saturating_mul(10)
            .saturating_add(i64::from(digit - b'0'))
    });
    if negative {
        -magnitude
    } else {
        magnitude
    }
}

/// A float as PHP converts it to a string (`precision` = 14): 14 significant digits,
/// without trailing zeros.
pub(crate) fn float_to_string(value: f64) -> String {
    let magnitude = value.abs();
    let integer_digits = if magnitude < 1.0 {
        1
    } else {
        // A u64 holds any timestamp PHP writes; the digit count is at most 20.
        format!("{}", magnitude.trunc() as u64).len()
    };
    let decimals = 14usize.saturating_sub(integer_digits);
    let text = format!("{value:.decimals$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intval_reads_like_php() {
        assert_eq!(intval("3"), 3);
        assert_eq!(intval("  42abc"), 42);
        assert_eq!(intval("-7"), -7);
        assert_eq!(intval("abc"), 0);
        assert_eq!(intval(""), 0);
        assert_eq!(intval("99999999999999999999"), i64::MAX);
    }

    #[test]
    fn floats_print_with_fourteen_significant_digits() {
        assert_eq!(float_to_string(1794708895.744712), "1794708895.7447");
        assert_eq!(float_to_string(1794709165.9), "1794709165.9");
        assert_eq!(float_to_string(1794709165.0), "1794709165");
        assert_eq!(float_to_string(1794709165.00004), "1794709165");
    }
}
