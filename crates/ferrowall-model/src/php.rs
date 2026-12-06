//! The few PHP conversions whose results end up in config.xml or its file names.

/// `intval()` of a string, as PHP 8 reads one: after leading whitespace, the longest numeric
/// prefix (an optional sign, digits with an optional fraction, an optional exponent with
/// digits of its own), truncated toward zero; anything else gives 0. Out-of-range values
/// saturate, as PHP's do.
pub fn intval(text: &str) -> i64 {
    let text = text.trim_start_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']);
    let bytes = text.as_bytes();
    let digits_from = |at: usize| {
        bytes[at..]
            .iter()
            .take_while(|byte| byte.is_ascii_digit())
            .count()
    };
    let mut end = usize::from(matches!(bytes.first(), Some(b'-' | b'+')));
    let whole = digits_from(end);
    end += whole;
    let mut decimal = false;
    if bytes.get(end) == Some(&b'.') {
        let fraction = digits_from(end + 1);
        if whole + fraction > 0 {
            end += 1 + fraction;
            decimal = true;
        }
    }
    if whole == 0 && !decimal {
        return 0;
    }
    if matches!(bytes.get(end), Some(b'e' | b'E')) {
        let signed = usize::from(matches!(bytes.get(end + 1), Some(b'-' | b'+')));
        let exponent = digits_from(end + 1 + signed);
        if exponent > 0 {
            end += 1 + signed + exponent;
            decimal = true;
        }
    }
    let prefix = &text[..end];
    if !decimal {
        // An integer string: its digits, saturating where they overflow either way.
        let negative = prefix.starts_with('-');
        return prefix
            .trim_start_matches(['-', '+'])
            .bytes()
            .fold(0i64, |value, digit| {
                let digit = i64::from(digit - b'0');
                if negative {
                    value.saturating_mul(10).saturating_sub(digit)
                } else {
                    value.saturating_mul(10).saturating_add(digit)
                }
            });
    }
    // A float string: truncated toward zero, capped to the integer range.
    let value: f64 = prefix.parse().unwrap_or(0.0);
    if value.is_nan() {
        0
    } else if value >= i64::MAX as f64 {
        i64::MAX
    } else if value <= i64::MIN as f64 {
        i64::MIN
    } else {
        value.trunc() as i64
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

/// `(float)` of a string: leading whitespace, then the longest number at the start (an
/// optional sign, digits with an optional fraction, an optional exponent); 0 without one.
pub(crate) fn floatval(text: &str) -> f64 {
    let text = text.trim_start_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']);
    let bytes = text.as_bytes();
    let digits_from = |mut at: usize| {
        while bytes.get(at).is_some_and(u8::is_ascii_digit) {
            at += 1;
        }
        at
    };
    let mut end = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));
    let whole_end = digits_from(end);
    let mut has_digits = whole_end > end;
    end = whole_end;
    if bytes.get(end) == Some(&b'.') {
        let fraction_end = digits_from(end + 1);
        if fraction_end > end + 1 || has_digits {
            has_digits |= fraction_end > end + 1;
            end = fraction_end;
        }
    }
    if !has_digits {
        return 0.0;
    }
    if matches!(bytes.get(end), Some(b'e' | b'E')) {
        let sign = usize::from(matches!(bytes.get(end + 1), Some(b'+' | b'-')));
        let exponent_end = digits_from(end + 1 + sign);
        if exponent_end > end + 1 + sign {
            end = exponent_end;
        }
    }
    text[..end].parse().unwrap_or(0.0)
}

/// `is_numeric()`: optional surrounding whitespace, a sign, digits with an optional
/// fraction, and an optional exponent.
pub fn is_numeric(text: &str) -> bool {
    numeric_value(text).is_some()
}

/// The number a numeric string holds, as PHP reads it for comparisons.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Number {
    Int(i64),
    Float(f64),
}

pub(crate) fn numeric_value(text: &str) -> Option<Number> {
    const SPACE: [char; 6] = [' ', '\t', '\n', '\r', '\x0b', '\x0c'];
    let body = text.trim_start_matches(SPACE).trim_end_matches(SPACE);
    let digits = body.strip_prefix(['+', '-']).unwrap_or(body);
    let (mantissa, exponent) = match digits.find(['e', 'E']) {
        Some(at) => (&digits[..at], Some(&digits[at + 1..])),
        None => (digits, None),
    };
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let all_digits = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
    let mantissa_ok =
        all_digits(whole) && all_digits(fraction) && !(whole.is_empty() && fraction.is_empty());
    let exponent_ok = exponent.is_none_or(|exponent| {
        let exponent = exponent.strip_prefix(['+', '-']).unwrap_or(exponent);
        !exponent.is_empty() && all_digits(exponent)
    });
    if !mantissa_ok || !exponent_ok {
        return None;
    }
    if !mantissa.contains('.') && exponent.is_none() {
        if let Ok(int) = body.parse::<i64>() {
            return Some(Number::Int(int));
        }
    }
    body.parse::<f64>().ok().map(Number::Float)
}

impl Number {
    fn as_f64(self) -> f64 {
        match self {
            Number::Int(int) => int as f64,
            Number::Float(float) => float,
        }
    }
}

impl PartialOrd for Number {
    fn partial_cmp(&self, other: &Number) -> Option<std::cmp::Ordering> {
        match (self, other) {
            (Number::Int(a), Number::Int(b)) => a.partial_cmp(b),
            _ => self.as_f64().partial_cmp(&other.as_f64()),
        }
    }
}

/// PHP's `==` between two strings: numerically when both are numeric strings, byte for
/// byte otherwise.
pub(crate) fn loose_eq(a: &[u8], b: &[u8]) -> bool {
    if a == b {
        return true;
    }
    match (
        std::str::from_utf8(a).ok().and_then(numeric_value),
        std::str::from_utf8(b).ok().and_then(numeric_value),
    ) {
        (Some(a), Some(b)) => a.partial_cmp(&b) == Some(std::cmp::Ordering::Equal),
        _ => false,
    }
}

/// `filter_var($value, FILTER_VALIDATE_INT) !== false`: surrounding whitespace trimmed,
/// an optional sign, no leading zeros, within the range of an int.
pub(crate) fn filter_int(text: &str) -> bool {
    let body = text.trim_matches([' ', '\t', '\n', '\r', '\x0b', '\0']);
    let digits = body.strip_prefix(['+', '-']).unwrap_or(body);
    let canonical = digits == "0"
        || (digits.starts_with(|c: char| ('1'..='9').contains(&c))
            && digits.bytes().all(|byte| byte.is_ascii_digit()));
    canonical && body.parse::<i64>().is_ok()
}

/// `strnatcasecmp()`: [`strnatcmp`], ignoring case.
pub fn strnatcasecmp(a: &str, b: &str) -> std::cmp::Ordering {
    natural_order(a, b, true)
}

/// `strnatcmp()`: natural order. Runs of digits compare by value, or left-aligned when
/// either starts with a zero; leading zeros at the very start and runs of whitespace are
/// skipped. Like the C code, reading past the end gives a NUL byte.
pub fn strnatcmp(a: &str, b: &str) -> std::cmp::Ordering {
    natural_order(a, b, false)
}

/// `strnatcmp_ex()`, folding to upper case when `fold_case`.
fn natural_order(a: &str, b: &str, fold_case: bool) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.is_empty() || b.is_empty() {
        return a.len().cmp(&b.len());
    }
    let at = |s: &[u8], i: usize| s.get(i).copied().unwrap_or(0);
    let (mut i, mut j) = (0usize, 0usize);
    let mut leading = true;
    loop {
        let mut ca = at(a, i);
        let mut cb = at(b, j);
        while leading && ca == b'0' && i + 1 < a.len() && a[i + 1].is_ascii_digit() {
            i += 1;
            ca = a[i];
        }
        while leading && cb == b'0' && j + 1 < b.len() && b[j + 1].is_ascii_digit() {
            j += 1;
            cb = b[j];
        }
        leading = false;
        while is_c_space(ca) {
            i += 1;
            ca = at(a, i);
        }
        while is_c_space(cb) {
            j += 1;
            cb = at(b, j);
        }
        if ca.is_ascii_digit() && cb.is_ascii_digit() {
            let result = if ca == b'0' || cb == b'0' {
                compare_left(a, &mut i, b, &mut j)
            } else {
                compare_right(a, &mut i, b, &mut j)
            };
            if result != Ordering::Equal {
                return result;
            }
            match (i >= a.len(), j >= b.len()) {
                (true, true) => return Ordering::Equal,
                (true, false) => return Ordering::Less,
                (false, true) => return Ordering::Greater,
                (false, false) => {
                    ca = a[i];
                    cb = b[j];
                }
            }
        }
        let (ca, cb) = if fold_case {
            (ca.to_ascii_uppercase(), cb.to_ascii_uppercase())
        } else {
            (ca, cb)
        };
        if ca != cb {
            return ca.cmp(&cb);
        }
        i += 1;
        j += 1;
        match (i >= a.len(), j >= b.len()) {
            (true, true) => return Ordering::Equal,
            (true, false) => return Ordering::Less,
            (false, true) => return Ordering::Greater,
            (false, false) => {}
        }
    }
}

fn is_c_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\x0b' | b'\x0c' | b'\r')
}

/// Two right-aligned numbers: the longer run wins; at equal length the first differing digit.
fn compare_right(a: &[u8], i: &mut usize, b: &[u8], j: &mut usize) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let mut bias = Ordering::Equal;
    loop {
        let da = a.get(*i).is_some_and(u8::is_ascii_digit);
        let db = b.get(*j).is_some_and(u8::is_ascii_digit);
        match (da, db) {
            (false, false) => return bias,
            (false, true) => return Ordering::Less,
            (true, false) => return Ordering::Greater,
            (true, true) => {
                if bias == Ordering::Equal {
                    bias = a[*i].cmp(&b[*j]);
                }
            }
        }
        *i += 1;
        *j += 1;
    }
}

/// Two left-aligned numbers (one starts with zero): the first differing digit wins.
fn compare_left(a: &[u8], i: &mut usize, b: &[u8], j: &mut usize) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    loop {
        let da = a.get(*i).is_some_and(u8::is_ascii_digit);
        let db = b.get(*j).is_some_and(u8::is_ascii_digit);
        match (da, db) {
            (false, false) => return Ordering::Equal,
            (false, true) => return Ordering::Less,
            (true, false) => return Ordering::Greater,
            (true, true) if a[*i] != b[*j] => return a[*i].cmp(&b[*j]),
            (true, true) => {}
        }
        *i += 1;
        *j += 1;
    }
}

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// `base64_decode($value, true)`: whitespace is skipped, any other byte outside the
/// alphabet fails, and so does misplaced padding (more than two `=`, or not completing a
/// group).
pub fn base64_decode_strict(text: &str) -> Option<Vec<u8>> {
    let mut sextets = Vec::with_capacity(text.len());
    let mut padding = 0usize;
    for byte in text.bytes() {
        match byte {
            b' ' | b'\t' | b'\r' | b'\n' => {}
            b'=' => padding += 1,
            _ if padding > 0 => return None,
            _ => sextets.push(sextet(byte)?),
        }
    }
    let incomplete = sextets.len() % 4;
    if incomplete == 1
        || (padding > 0 && (padding > 2 || !(sextets.len() + padding).is_multiple_of(4)))
    {
        return None;
    }
    Some(decode_sextets(&sextets))
}

/// `base64_decode($value)`: every byte outside the alphabet is ignored.
pub(crate) fn base64_decode(text: &str) -> Vec<u8> {
    let sextets: Vec<u8> = text
        .bytes()
        .take_while(|&byte| byte != b'=')
        .filter_map(sextet)
        .collect();
    decode_sextets(&sextets)
}

pub(crate) fn base64_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n =
            chunk.iter().fold(0u32, |n, &byte| n << 8 | u32::from(byte)) << (8 * (3 - chunk.len()));
        for k in 0..4 {
            if k <= chunk.len() {
                out.push(char::from(BASE64[(n >> (18 - 6 * k) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn sextet(byte: u8) -> Option<u8> {
    BASE64.iter().position(|&c| c == byte).map(|at| at as u8)
}

fn decode_sextets(sextets: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(sextets.len() * 3 / 4);
    for chunk in sextets.chunks(4) {
        let n = chunk.iter().fold(0u32, |n, &s| n << 6 | u32::from(s)) << (6 * (4 - chunk.len()));
        let bytes = (chunk.len() * 6) / 8;
        for k in 0..bytes {
            out.push((n >> (16 - 8 * k)) as u8);
        }
    }
    out
}

/// `BaseField::generateUUID()`: a random version 4 UUID.
pub fn generate_uuid() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// `uniqid('', true)`: the time as 8 + 5 hex digits, then a random number below 10 with
/// eight decimals.
pub(crate) fn uniqid() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let random = (uuid::Uuid::new_v4().as_u128() >> 64) as f64 / u64::MAX as f64 * 10.0;
    format!(
        "{:08x}{:05x}{random:.8}",
        now.as_secs(),
        now.subsec_micros()
    )
}

/// A PCRE pattern as PHP writes it (`/^[a-z]+$/i`), compiled for `preg_match()`. Without
/// the `u` flag PCRE matches bytes, so `.` is one byte and classes are ASCII only.
#[derive(Debug, Clone)]
pub enum Pattern {
    Bytes(regex::bytes::Regex),
    Unicode(regex::Regex),
    /// Patterns with lookaround, which only a backtracking engine runs. These match
    /// characters, not bytes, whatever the flags.
    Backtracking(fancy_regex::Regex),
}

impl Pattern {
    pub(crate) fn new(pattern: &str) -> Result<Pattern, String> {
        let pattern = pattern.trim_start();
        let open = pattern.chars().next().ok_or("empty regular expression")?;
        if open.is_ascii_alphanumeric() || open == '\\' {
            return Err(format!(
                "delimiter must not be alphanumeric or backslash: {pattern}"
            ));
        }
        let close = match open {
            '(' => ')',
            '[' => ']',
            '{' => '}',
            '<' => '>',
            other => other,
        };
        let body_and_flags = &pattern[open.len_utf8()..];
        let end = body_and_flags
            .rfind(close)
            .ok_or_else(|| format!("no ending delimiter '{close}' found: {pattern}"))?;
        let (body, flags) = (
            &body_and_flags[..end],
            &body_and_flags[end + close.len_utf8()..],
        );
        let mut inline = String::new();
        let mut unicode = false;
        for flag in flags.trim_end().chars() {
            match flag {
                'i' | 'm' | 's' | 'x' | 'U' => inline.push(flag),
                'u' => unicode = true,
                'D' => {}
                other => {
                    return Err(format!(
                        "unsupported regular expression flag '{other}': {pattern}"
                    ))
                }
            }
        }
        let prefix = if inline.is_empty() {
            String::new()
        } else {
            format!("(?{inline})")
        };
        let compiled = if unicode {
            regex::Regex::new(&format!("{prefix}{body}")).map(Pattern::Unicode)
        } else {
            regex::bytes::Regex::new(&format!("(?-u){prefix}{body}")).map(Pattern::Bytes)
        };
        compiled.or_else(|_| {
            fancy_regex::Regex::new(&format!("{prefix}{body}"))
                .map(Pattern::Backtracking)
                .map_err(|err| format!("{pattern}: {err}"))
        })
    }

    /// The text of the first match, as `$matches[0]`.
    pub(crate) fn first_match<'a>(&self, subject: &'a str) -> Option<&'a [u8]> {
        match self {
            Pattern::Bytes(regex) => regex
                .find(subject.as_bytes())
                .map(|found| &subject.as_bytes()[found.range()]),
            Pattern::Unicode(regex) => regex.find(subject).map(|found| found.as_str().as_bytes()),
            Pattern::Backtracking(regex) => regex
                .find(subject)
                .ok()
                .flatten()
                .map(|found| found.as_str().as_bytes()),
        }
    }
}

/// `ctype_digit()`: a non-empty string of ASCII digits.
pub(crate) fn ctype_digit(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

/// `ctype_xdigit()`: every byte a hex digit, and at least one.
pub(crate) fn ctype_xdigit(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// `preg_split('/\s+/', $text)`: empty pieces at either end are kept, as PHP keeps them.
pub(crate) fn split_whitespace_runs(text: &str) -> Vec<&str> {
    static RUNS: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"[ \t\n\r\x0b\x0c]+").expect("the pattern is valid")
    });
    RUNS.split(text).collect()
}

/// `filter_var($value, FILTER_VALIDATE_IP, ...)` with `FILTER_FLAG_IPV4`, `FILTER_FLAG_IPV6`
/// or both.
pub(crate) fn filter_ip(text: &str, v4: bool, v6: bool) -> bool {
    (v4 && text.parse::<std::net::Ipv4Addr>().is_ok())
        || (v6 && text.parse::<std::net::Ipv6Addr>().is_ok())
}

/// `filter_var($value, FILTER_VALIDATE_MAC)`: six pairs of hex digits joined by `:` or
/// `-`, or three groups of four joined by `.`.
pub(crate) fn filter_mac(text: &str) -> bool {
    let bytes = text.as_bytes();
    let (tokens, length, separator) = match (bytes.len(), bytes.get(2)) {
        (14, _) => (3, 4, b'.'),
        (17, Some(b'-')) => (6, 2, b'-'),
        (17, Some(b':')) => (6, 2, b':'),
        _ => return false,
    };
    (0..tokens).all(|token| {
        let offset = token * (length + 1);
        let separated = token == tokens - 1 || bytes[offset + length] == separator;
        separated
            && bytes[offset..offset + length]
                .iter()
                .all(u8::is_ascii_hexdigit)
    })
}

/// `filter_var($value, FILTER_VALIDATE_DOMAIN)`, with `FILTER_FLAG_HOSTNAME` when
/// `hostname` is set. A port of `_php_filter_validate_domain()`: a trailing dot is ignored,
/// at most 253 bytes and labels of at most 63; host names also need letters, digits and
/// hyphens, with a letter or digit on either side of each dot.
pub(crate) fn filter_domain(text: &str, hostname: bool) -> bool {
    let all = text.as_bytes();
    if all.is_empty() {
        return false;
    }
    let bytes = all.strip_suffix(b".").unwrap_or(all);
    let at = |index: usize| all.get(index).copied().unwrap_or(0);
    if bytes.len() > 253 || at(0) == b'.' || (hostname && !at(0).is_ascii_alphanumeric()) {
        return false;
    }
    let mut label = 1;
    for (index, &byte) in bytes.iter().enumerate() {
        if byte == b'.' {
            let before = if index == 0 { 0 } else { at(index - 1) };
            if at(index + 1) == b'.'
                || (hostname
                    && (!before.is_ascii_alphanumeric() || !at(index + 1).is_ascii_alphanumeric()))
            {
                return false;
            }
            label = 1;
        } else {
            if label > 63 || (hostname && byte != b'-' && !byte.is_ascii_alphanumeric()) {
                return false;
            }
            label += 1;
        }
    }
    true
}

/// PHP's `$text > 0` for a string: numerically when it is numeric, otherwise as strings
/// against `"0"`.
pub(crate) fn greater_than_zero(text: &str) -> bool {
    match numeric_value(text) {
        Some(number) => number > Number::Int(0),
        None => text > "0",
    }
}

/// `empty()` of a string: `""` and `"0"`.
pub(crate) fn empty(text: &str) -> bool {
    text.is_empty() || text == "0"
}

/// `empty($element->name)` in SimpleXML: no such child, or one without children whose text
/// is empty under `empty()`.
pub(crate) fn empty_child(element: &crate::Element, name: &str) -> bool {
    element
        .child(name)
        .is_none_or(|child| child.elements().next().is_none() && empty(&child.text()))
}

/// `htmlspecialchars()` with PHP 8's defaults (`ENT_QUOTES`).
pub(crate) fn htmlspecialchars(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#039;"),
            c => out.push(c),
        }
    }
    out
}

/// PHP's comparison of two array keys, as `ksort()` uses it: numerically when both are
/// numeric, byte for byte otherwise.
pub fn compare_keys(a: &str, b: &str) -> std::cmp::Ordering {
    match (numeric_value(a), numeric_value(b)) {
        (Some(a), Some(b)) => a.partial_cmp(&b).unwrap_or(std::cmp::Ordering::Equal),
        _ => a.cmp(b),
    }
}

/// `Util::isSubnet()`: `address/bits` with at most 32 bits for IPv4 and 128 for IPv6.
pub(crate) fn is_subnet(network: &str) -> bool {
    let parts: Vec<&str> = network.split('/').collect();
    let [address, bits] = parts.as_slice() else {
        return false;
    };
    if !filter_ip(address, true, true) || !ctype_digit(bits) {
        return false;
    }
    let limit = if address.contains(':') { 128 } else { 32 };
    intval(bits) <= limit
}

/// `Util::isSubnetStrict()`: a valid subnet with no host bits set.
pub(crate) fn is_subnet_strict(network: &str) -> bool {
    let Some((address, mask)) = network.split_once('/') else {
        return false;
    };
    let Ok(address) = address.parse::<std::net::IpAddr>() else {
        return false;
    };
    if !ctype_digit(mask) {
        return false;
    }
    let mask = intval(mask);
    match address {
        std::net::IpAddr::V4(address) if mask <= 32 => {
            let bits = u32::from(address);
            mask == 32 || bits & (u32::MAX >> mask) == 0
        }
        std::net::IpAddr::V6(address) if mask <= 128 => {
            let bits = u128::from(address);
            mask == 128 || bits & (u128::MAX >> mask) == 0
        }
        _ => false,
    }
}

/// `Util::isIpAddress()`: `filter_var($address, FILTER_VALIDATE_IP)`.
pub(crate) fn is_ip_address(address: &str) -> bool {
    filter_ip(address, true, true)
}

/// `Util::isLinkLocal()`: an IPv6 link-local address, by its first group (`fe80::/10`).
pub fn is_link_local(address: &str) -> bool {
    let bytes = address.as_bytes();
    bytes.len() >= 5
        && bytes[..2].eq_ignore_ascii_case(b"fe")
        && matches!(bytes[2].to_ascii_lowercase(), b'8' | b'9' | b'a' | b'b')
        && bytes[3].is_ascii_hexdigit()
        && bytes[4] == b':'
}

/// `microtime(true)`: seconds with microsecond resolution.
pub(crate) fn microtime() -> f64 {
    let since = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    since.as_secs() as f64 + f64::from(since.subsec_micros()) / 1_000_000.0
}

/// `sprintf()` for formats whose only conversions are `%s` and `%d` (the argument's integer,
/// as `intval()` reads it), filled in order; a conversion without an argument is left as it
/// is.
pub fn sprintf(format: &str, args: &[&str]) -> String {
    let mut out = String::new();
    let mut args = args.iter();
    let mut rest = format;
    while let Some(at) = rest.find('%') {
        out.push_str(&rest[..at]);
        let conversion = rest[at + 1..].chars().next();
        match (conversion, matches!(conversion, Some('s' | 'd'))) {
            (Some(kind), true) => {
                match args.next() {
                    Some(arg) if kind == 'd' => out.push_str(&intval(arg).to_string()),
                    Some(arg) => out.push_str(arg),
                    None => {
                        out.push('%');
                        out.push(kind);
                    }
                }
                rest = &rest[at + 2..];
            }
            _ => {
                out.push('%');
                rest = &rest[at + 1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// `md5()`: the digest as lowercase hex.
pub fn md5(text: &str) -> String {
    use md5::Digest;
    md5::Md5::digest(text.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// `serialize()` of a PHP value held as JSON: an object's integer-like keys (`"12"`, not
/// `"07"`) as integers, as PHP's arrays keep them; a list's positions as its keys.
pub fn serialize(value: &serde_json::Value) -> String {
    use serde_json::Value;
    match value {
        Value::Null => "N;".to_string(),
        Value::Bool(flag) => format!("b:{};", u8::from(*flag)),
        Value::Number(number) => match number.as_i64() {
            Some(int) => format!("i:{int};"),
            None => format!("d:{};", number.as_f64().unwrap_or(0.0)),
        },
        Value::String(text) => format!("s:{}:\"{text}\";", text.len()),
        Value::Array(items) => {
            let entries: String = items
                .iter()
                .enumerate()
                .map(|(at, item)| format!("i:{at};{}", serialize(item)))
                .collect();
            format!("a:{}:{{{entries}}}", items.len())
        }
        Value::Object(entries) => {
            let body: String = entries
                .iter()
                .map(|(key, item)| {
                    let key = match array_key(key) {
                        Some(int) => format!("i:{int};"),
                        None => format!("s:{}:\"{key}\";", key.len()),
                    };
                    format!("{key}{}", serialize(item))
                })
                .collect();
            format!("a:{}:{{{body}}}", entries.len())
        }
    }
}

/// A key PHP stores as an integer: decimal, no leading zero or plus, in range.
fn array_key(key: &str) -> Option<i64> {
    key.parse::<i64>().ok().filter(|int| int.to_string() == key)
}

/// `unserialize($text, ['allowed_classes' => false])` of what [`serialize`] writes: an array
/// with the keys 0, 1, 2… in order as a list, any other as an object. Anything else, a
/// trailing remainder included, is `None`, where PHP gives `false`.
pub fn unserialize(text: &str) -> Option<serde_json::Value> {
    let mut reader = Unserializer {
        bytes: text.as_bytes(),
        at: 0,
    };
    let value = reader.value()?;
    (reader.at == reader.bytes.len()).then_some(value)
}

struct Unserializer<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Unserializer<'_> {
    fn expect(&mut self, wanted: &[u8]) -> Option<()> {
        let end = self.at.checked_add(wanted.len())?;
        (self.bytes.get(self.at..end)? == wanted).then(|| self.at = end)
    }

    /// The text up to `stop`, which is consumed.
    fn until(&mut self, stop: u8) -> Option<&str> {
        let rest = self.bytes.get(self.at..)?;
        let length = rest.iter().position(|byte| *byte == stop)?;
        let found = std::str::from_utf8(&rest[..length]).ok()?;
        self.at += length + 1;
        Some(found)
    }

    fn string(&mut self) -> Option<String> {
        let length: usize = self.until(b':')?.parse().ok()?;
        self.expect(b"\"")?;
        let end = self.at.checked_add(length)?;
        let text = std::str::from_utf8(self.bytes.get(self.at..end)?).ok()?;
        self.at = end;
        self.expect(b"\";")?;
        Some(text.to_string())
    }

    fn value(&mut self) -> Option<serde_json::Value> {
        use serde_json::Value;
        let kind = *self.bytes.get(self.at)?;
        self.at += 1;
        if kind == b'N' {
            self.expect(b";")?;
            return Some(Value::Null);
        }
        self.expect(b":")?;
        match kind {
            b'b' => match self.until(b';')? {
                "0" => Some(Value::Bool(false)),
                "1" => Some(Value::Bool(true)),
                _ => None,
            },
            b'i' => Some(Value::from(self.until(b';')?.parse::<i64>().ok()?)),
            b'd' => {
                serde_json::Number::from_f64(self.until(b';')?.parse().ok()?).map(Value::Number)
            }
            b's' => self.string().map(Value::String),
            b'a' => self.array(),
            _ => None,
        }
    }

    fn array(&mut self) -> Option<serde_json::Value> {
        use serde_json::{Map, Value};
        let count: usize = self.until(b':')?.parse().ok()?;
        self.expect(b"{")?;
        let mut entries = Map::new();
        let mut list = true;
        for position in 0..count {
            let key = match self.value()? {
                Value::Number(int) if int.is_i64() => int.to_string(),
                Value::String(text) => text,
                _ => return None,
            };
            list &= key == position.to_string();
            let value = self.value()?;
            entries.insert(key, value);
        }
        self.expect(b"}")?;
        Some(if list && count > 0 {
            Value::Array(entries.into_iter().map(|(_, value)| value).collect())
        } else {
            Value::Object(entries)
        })
    }
}

#[cfg(test)]
mod tests {
    /// `intval()` of a string, as PHP 8.5.8 on the 26.7 throwaway answered each (a numeric
    /// prefix read whole, its fraction and exponent included, then truncated and capped).
    #[test]
    fn intval_reads_a_numeric_prefix_as_php_does() {
        for (text, expected) in [
            ("1e1", 10),
            ("2e1", 20),
            ("1.5e1", 15),
            ("-1e1", -10),
            ("1e1abc", 10),
            ("1.9", 1),
            ("-1.9", -1),
            (" 12abc", 12),
            ("1e", 1),
            ("1e+2", 100),
            ("1E2", 100),
            (".5", 0),
            ("0x1A", 0),
            ("+7", 7),
            ("9223372036854775807", i64::MAX),
            ("9223372036854775808", i64::MAX),
            ("1e100", i64::MAX),
            ("-1e100", i64::MIN),
            ("abc", 0),
            ("", 0),
            ("  -3e2x", -300),
            ("1.5e-1", 0),
            ("1e19", i64::MAX),
            ("-9223372036854775808", i64::MIN),
            ("-9223372036854775809", i64::MIN),
            ("-12", -12),
        ] {
            assert_eq!(super::intval(text), expected, "{text:?}");
        }
    }

    use super::*;

    #[test]
    fn domains_and_macs_validate_like_filter_var() {
        assert!(filter_domain("host.example.com", true));
        assert!(filter_domain("example.com.", true));
        assert!(!filter_domain("bad_host", true));
        assert!(filter_domain("_srv._tcp.example.com", false));
        assert!(!filter_domain("a..b", false));
        assert!(!filter_domain(&format!("{}.com", "x".repeat(64)), false));
        assert!(filter_mac("00:11:22:33:44:55"));
        assert!(filter_mac("0011.2233.4455"));
        assert!(!filter_mac("00:11-22:33:44:55"));
    }

    #[test]
    fn whitespace_runs_split_like_preg_split() {
        assert_eq!(
            split_whitespace_runs("tcp\t6\tTCP # x"),
            ["tcp", "6", "TCP", "#", "x"]
        );
        assert_eq!(split_whitespace_runs(" a  b "), ["", "a", "b", ""]);
        assert_eq!(split_whitespace_runs(""), [""]);
    }

    #[test]
    fn numeric_strings_read_like_php() {
        for numeric in [
            "1", " 5", "5 ", "+5", "-0", "1.5", ".5", "1.", "1e3", "1E-3", "1.5\n",
        ] {
            assert!(is_numeric(numeric), "{numeric:?}");
        }
        for text in ["", ".", "abc", "1,5", "0x1A", "1e", "e1", "- 1", "1 2"] {
            assert!(!is_numeric(text), "{text:?}");
        }
        assert!(numeric_value("10") > numeric_value("9.5"));
        assert!(loose_eq(b"1.0", b"1"));
        assert!(!loose_eq(b"abc", b"ABC"));
    }

    #[test]
    fn filter_int_reads_like_filter_var() {
        for int in ["0", "-0", "+5", " 5", "5 ", "9223372036854775807"] {
            assert!(filter_int(int), "{int:?}");
        }
        for text in ["007", "5.5", "abc", "", "9223372036854775808", "1e3"] {
            assert!(!filter_int(text), "{text:?}");
        }
    }

    #[test]
    fn base64_round_trips() {
        assert_eq!(base64_encode(b"hello"), "aGVsbG8=");
        assert_eq!(base64_decode_strict("aGVs\nbG8=").unwrap(), b"hello");
        assert_eq!(base64_decode_strict("!!!!"), None);
        assert_eq!(base64_decode_strict("aGVs===="), None);
        assert_eq!(base64_decode_strict("aGVsbA=="), Some(b"hell".to_vec()));
        assert_eq!(base64_decode("eyJhIjoxfQ=="), br#"{"a":1}"#);
    }

    #[test]
    fn patterns_take_php_delimiters_and_flags() {
        let pattern = Pattern::new("/^abc$/i").unwrap();
        assert_eq!(pattern.first_match("ABC"), Some(&b"ABC"[..]));
        assert!(Pattern::new("#^a/b$#")
            .unwrap()
            .first_match("a/b")
            .is_some());
        assert!(Pattern::new("{^x+$}").unwrap().first_match("xx").is_some());
        // Without u, `.` is one byte.
        assert!(Pattern::new("/^.{1,3}$/")
            .unwrap()
            .first_match("äöü")
            .is_none());
        assert!(Pattern::new("/^.{1,3}$/u")
            .unwrap()
            .first_match("äöü")
            .is_some());
        assert!(Pattern::new("abc").is_err());
        // Lookahead, as InterfaceField filters use it.
        let not_dhcp = Pattern::new("/^((?!dhcp).)*$/").unwrap();
        assert!(not_dhcp.first_match("10.0.0.1").is_some());
        assert!(not_dhcp.first_match("dhcp").is_none());
    }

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

    #[test]
    fn strnatcmp_orders_by_case_where_strnatcasecmp_ignores_it() {
        use std::cmp::Ordering;
        assert_eq!(strnatcmp("a", "B"), Ordering::Greater);
        assert_eq!(strnatcasecmp("a", "B"), Ordering::Less);
        assert_eq!(strnatcmp("opt2", "opt10"), Ordering::Less);
        assert_eq!(strnatcmp("LAN", "LAN"), Ordering::Equal);
    }

    #[test]
    fn serialize_writes_phps_format() {
        use serde_json::json;
        assert_eq!(serialize(&json!(null)), "N;");
        assert_eq!(serialize(&json!(true)), "b:1;");
        assert_eq!(serialize(&json!(false)), "b:0;");
        assert_eq!(serialize(&json!(-7)), "i:-7;");
        assert_eq!(serialize(&json!("fé")), "s:3:\"fé\";");
        assert_eq!(serialize(&json!([])), "a:0:{}");
        assert_eq!(
            serialize(&json!({"opt1": {"if": "vtnet1", "0": "x"}, "12": ["a"]})),
            "a:2:{s:4:\"opt1\";a:2:{s:2:\"if\";s:6:\"vtnet1\";i:0;s:1:\"x\";}i:12;a:1:{i:0;s:1:\"a\";}}"
        );
    }

    #[test]
    fn unserialize_reads_what_serialize_writes() {
        use serde_json::json;
        let value = json!({"lan": {"if": "vtnet0", "enable": true, "media": ""}, "ppps": [{"if": "pppoe0"}], "07": null, "n": 3});
        assert_eq!(unserialize(&serialize(&value)), Some(value));
        assert_eq!(unserialize("a:1:{i:3;s:1:\"x\";}"), Some(json!({"3": "x"})));
        assert_eq!(unserialize("s:3:\"fé\";"), Some(json!("fé")));
        for broken in [
            "",
            "s:9:\"short\";",
            "a:2:{i:0;N;}",
            "b:2;",
            "N;trailing",
            "O:8:\"stdClass\":0:{}",
        ] {
            assert_eq!(unserialize(broken), None, "{broken:?}");
        }
    }
}
