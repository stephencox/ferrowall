use std::sync::OnceLock;

use regex::Regex;

use super::Context;

pub fn validate(type_name: &str, value: &str, ctx: &Context<'_>) -> Option<Vec<String>> {
    let kind = Kind::from_type_name(type_name)?;
    if value.is_empty() {
        return Some(Vec::new());
    }
    Some(kind.messages(value, ctx))
}

pub fn normalize(type_name: &str, value: &str, ctx: &Context<'_>) -> Option<String> {
    let kind = Kind::from_type_name(type_name)?;
    Some(kind.store(value, ctx))
}

#[derive(Clone, Copy)]
enum Kind {
    ApiKey,
    Expires,
    Gid,
    GroupMembership,
    Member,
    Priv,
    StoreB64,
    Uid,
    Username,
}

impl Kind {
    fn from_type_name(type_name: &str) -> Option<Self> {
        let name = type_name
            .rsplit(['\\', '.'])
            .find(|part| !part.is_empty())?;
        Some(match name {
            "ApiKeyField" => Self::ApiKey,
            "ExpiresField" => Self::Expires,
            "GidField" => Self::Gid,
            "GroupMembershipField" => Self::GroupMembership,
            "MemberField" => Self::Member,
            "PrivField" => Self::Priv,
            "StoreB64Field" => Self::StoreB64,
            "UidField" => Self::Uid,
            "UsernameField" => Self::Username,
            _ => return None,
        })
    }

    fn messages(self, value: &str, ctx: &Context<'_>) -> Vec<String> {
        match self {
            Self::Username => username_messages(value, ctx),
            Self::Expires => expires_messages(value),
            Self::Uid => id_messages(value, "Invalid user ID."),
            Self::Gid => id_messages(value, "Invalid group ID."),
            Self::StoreB64 | Self::ApiKey => Vec::new(),
            Self::Priv => {
                if value.is_empty() || ctx.privilege_names.is_empty() {
                    Vec::new()
                } else {
                    missing_options(value, |token| {
                        token.is_empty() || ctx.privilege_names.contains(&token)
                    })
                }
            }
            Self::GroupMembership => {
                // Post-load fill from group member lists is not applied here.
                if ctx.group_ids.is_empty() {
                    Vec::new()
                } else {
                    missing_options(value, |token| ctx.group_ids.contains(&token))
                }
            }
            Self::Member => {
                if ctx.user_ids.is_empty() {
                    Vec::new()
                } else {
                    missing_options(value, |token| {
                        ctx.user_ids.iter().any(|(uid, _)| *uid == token)
                    })
                }
            }
        }
    }

    fn store(self, value: &str, _ctx: &Context<'_>) -> String {
        match self {
            Self::Expires => normalize_expires(value),
            Self::StoreB64 => normalize_store_b64(value),
            // add() generates a key on the write path; do not invent one here.
            Self::ApiKey => value.to_string(),
            // Next free id from 2000 is the write path, not normalize.
            Self::Uid | Self::Gid => value.to_string(),
            Self::Username | Self::GroupMembership | Self::Member | Self::Priv => value.to_string(),
        }
    }
}

fn username_messages(value: &str, ctx: &Context<'_>) -> Vec<String> {
    let shell = ctx
        .siblings
        .iter()
        .find(|(name, _)| *name == "shell")
        .map(|(_, shell)| *shell)
        .unwrap_or("");
    let failed = if !shell.is_empty() {
        !whole_match(shell_user_pattern(), value)
    } else if value.contains('@') {
        !email_user_pattern().is_match(value)
    } else {
        !whole_match(plain_user_pattern(), value)
    };
    if failed {
        let message = if shell.is_empty() {
            "A username must contain alphanumeric characters or a valid email address."
        } else {
            "A username must contain a maximum of 32 alphanumeric characters."
        };
        vec![message.to_string()]
    } else {
        Vec::new()
    }
}

fn shell_user_pattern() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| Regex::new(r"(?i-u)^[a-z0-9.\-_]{1,32}$").expect("shell username"))
}

fn email_user_pattern() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        Regex::new(r"(?i-u)^[a-z0-9._%+-]+@[a-z0-9.-]+\.[a-z]{2,}$").expect("email username")
    })
}

fn plain_user_pattern() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| Regex::new(r"(?i-u)^[a-z0-9.\-_@]{1,320}$").expect("plain username"))
}

fn whole_match(pattern: &Regex, value: &str) -> bool {
    pattern
        .find(value)
        .is_some_and(|found| found.start() == 0 && found.as_str() == value)
}

fn expires_messages(value: &str) -> Vec<String> {
    if parse_calendar_date(value).is_some() {
        Vec::new()
    } else {
        vec!["Invalid expiration date format; use MM/DD/YYYY instead.".to_string()]
    }
}

fn normalize_expires(value: &str) -> String {
    match parse_calendar_date(value) {
        Some(date) => format!("{:02}/{:02}/{:04}", date.month, date.day, date.year),
        None => value.to_string(),
    }
}

struct CalendarDate {
    year: u16,
    month: u16,
    day: u16,
}

/// `m/d/Y`, `Y-m-d`, `Y/m/d`, and `d-m-Y`, each with a 4-digit year.
/// Impossible days are rejected (no PHP DateTime rollover). Relative strings
/// such as "+1 day", textual months, two-digit years, and time suffixes are
/// not rewritten.
fn parse_calendar_date(value: &str) -> Option<CalendarDate> {
    let value = trim_ws(value);
    if value.is_empty() || value.chars().any(char::is_whitespace) {
        return None;
    }
    let (year, month, day) = if value.contains('/') && !value.contains('-') {
        let (first, second, third) = split3(value, '/')?;
        if first.len() == 4 {
            (first, second, third)
        } else if third.len() == 4 {
            (third, first, second)
        } else {
            return None;
        }
    } else if value.contains('-') && !value.contains('/') {
        let (first, second, third) = split3(value, '-')?;
        if first.len() == 4 {
            (first, second, third)
        } else if third.len() == 4 {
            (third, second, first)
        } else {
            return None;
        }
    } else {
        return None;
    };
    let year = parse_width(year, 4)?;
    let month = parse_width(month, 2)?;
    let day = parse_width(day, 2)?;
    if !(1..=12).contains(&month) || day == 0 || day > days_in_month(year, month) {
        return None;
    }
    Some(CalendarDate { year, month, day })
}

fn split3(value: &str, sep: char) -> Option<(&str, &str, &str)> {
    let mut parts = value.split(sep);
    let first = parts.next()?;
    let second = parts.next()?;
    let third = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    Some((first, second, third))
}

fn parse_width(text: &str, max_len: usize) -> Option<u16> {
    if text.is_empty() || text.len() > max_len || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    if max_len == 4 && text.len() != 4 {
        return None;
    }
    text.parse().ok()
}

fn days_in_month(year: u16, month: u16) -> u16 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap(year) => 29,
        2 => 28,
        _ => 0,
    }
}

fn is_leap(year: u16) -> bool {
    let year = u32::from(year);
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// PHP `FILTER_VALIDATE_INT` plus `0..=65535`. Surrounding whitespace and a
/// leading `+` are accepted; leading zeros are not. `-0` is zero.
/// Next-free-id assignment starting at 2000 belongs to the write path.
fn id_messages(value: &str, message: &str) -> Vec<String> {
    if php_id_in_range(value) {
        Vec::new()
    } else {
        vec![message.to_string()]
    }
}

fn php_id_in_range(value: &str) -> bool {
    let trimmed = trim_ws(value);
    if trimmed.is_empty() {
        return false;
    }
    let (negative, digits) = if let Some(rest) = trimmed.strip_prefix('-') {
        (true, rest)
    } else if let Some(rest) = trimmed.strip_prefix('+') {
        (false, rest)
    } else {
        (false, trimmed)
    };
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return false;
    }
    if digits.len() > 1 && digits.starts_with('0') {
        return false;
    }
    if negative {
        return digits == "0";
    }
    digits.parse::<u32>().is_ok_and(|number| number <= 65535)
}

fn trim_ws(value: &str) -> &str {
    value.trim_matches(|ch: char| matches!(ch, ' ' | '\t' | '\n' | '\r' | '\u{000b}' | '\u{000c}'))
}

/// Model XML sets `Multiple` Y, so membership is always a comma-separated list.
fn missing_options(value: &str, allowed: impl Fn(&str) -> bool) -> Vec<String> {
    value
        .split(',')
        .filter(|token| !allowed(token))
        .map(|token| format!("Option [{token}] not in list."))
        .collect()
}

/// PHP `setValue` base64-encodes every non-empty write, while config load keeps
/// the stored text. A value that already round-trips as strict base64 is kept
/// so a loaded secret is not double-encoded; anything else is encoded.
fn normalize_store_b64(value: &str) -> String {
    if value.is_empty() || is_strict_base64(value) {
        value.to_string()
    } else {
        encode_base64(value.as_bytes())
    }
}

fn is_strict_base64(value: &str) -> bool {
    let stripped = value.replace('\n', "");
    match decode_base64(&stripped) {
        Some(decoded) => encode_base64(&decoded) == stripped,
        None => false,
    }
}

fn encode_base64(data: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    let mut index = 0;
    while index + 3 <= data.len() {
        let number =
            ((data[index] as u32) << 16) | ((data[index + 1] as u32) << 8) | data[index + 2] as u32;
        out.push(TABLE[((number >> 18) & 63) as usize] as char);
        out.push(TABLE[((number >> 12) & 63) as usize] as char);
        out.push(TABLE[((number >> 6) & 63) as usize] as char);
        out.push(TABLE[(number & 63) as usize] as char);
        index += 3;
    }
    if index < data.len() {
        let remaining = data.len() - index;
        let mut number = (data[index] as u32) << 16;
        if remaining == 2 {
            number |= (data[index + 1] as u32) << 8;
        }
        out.push(TABLE[((number >> 18) & 63) as usize] as char);
        out.push(TABLE[((number >> 12) & 63) as usize] as char);
        if remaining == 2 {
            out.push(TABLE[((number >> 6) & 63) as usize] as char);
            out.push('=');
        } else {
            out.push('=');
            out.push('=');
        }
    }
    out
}

fn decode_base64(input: &str) -> Option<Vec<u8>> {
    let bytes = input.as_bytes();
    if bytes.is_empty() || !bytes.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    for chunk in bytes.chunks(4) {
        let mut padding = 0;
        let mut number = 0u32;
        for (index, byte) in chunk.iter().copied().enumerate() {
            let value = match byte {
                b'=' => {
                    if index < 2 {
                        return None;
                    }
                    padding += 1;
                    0
                }
                _ if padding > 0 => return None,
                b'A'..=b'Z' => byte - b'A',
                b'a'..=b'z' => byte - b'a' + 26,
                b'0'..=b'9' => byte - b'0' + 52,
                b'+' => 62,
                b'/' => 63,
                _ => return None,
            };
            number = (number << 6) | u32::from(value);
        }
        if padding > 2 {
            return None;
        }
        out.push((number >> 16) as u8);
        if padding < 2 {
            out.push((number >> 8) as u8);
        }
        if padding < 1 {
            out.push(number as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bare() -> Context<'static> {
        Context::default()
    }

    #[test]
    fn username_shell_is_stricter_than_email() {
        let shell = Context {
            siblings: &[("comment", "hi"), ("shell", "/bin/sh")],
            ..Context::default()
        };
        let quiet = Context {
            siblings: &[("shell", "")],
            ..Context::default()
        };
        assert!(validate("UsernameField", "Ops-admin_1", &shell)
            .unwrap()
            .is_empty());
        assert_eq!(
            validate("UsernameField", "user@example.com", &shell).unwrap(),
            vec!["A username must contain a maximum of 32 alphanumeric characters."]
        );
        assert_eq!(
            validate("UsernameField", &"a".repeat(33), &shell).unwrap(),
            vec!["A username must contain a maximum of 32 alphanumeric characters."]
        );
        assert!(validate(r".\UsernameField", "user@example.com", &quiet)
            .unwrap()
            .is_empty());
        assert!(validate("UsernameField", "User@Example.COM", &bare())
            .unwrap()
            .is_empty());
        assert!(validate("UsernameField", "ops.admin", &bare())
            .unwrap()
            .is_empty());
        assert_eq!(
            validate("UsernameField", "not an email", &bare()).unwrap(),
            vec!["A username must contain alphanumeric characters or a valid email address."]
        );
        assert_eq!(
            validate("UsernameField", "bad@host", &quiet).unwrap(),
            vec!["A username must contain alphanumeric characters or a valid email address."]
        );
        assert!(validate("UsernameField", "", &shell).unwrap().is_empty());
        assert_eq!(
            normalize("UsernameField", "ops.admin", &bare()).unwrap(),
            "ops.admin"
        );
    }

    #[test]
    fn expires_rewrites_calendar_dates_only() {
        assert!(validate("ExpiresField", "", &bare()).unwrap().is_empty());
        assert_eq!(normalize("ExpiresField", "", &bare()).unwrap(), "");
        assert!(validate(r".\ExpiresField", "1/5/2024", &bare())
            .unwrap()
            .is_empty());
        assert_eq!(
            normalize("ExpiresField", "1/5/2024", &bare()).unwrap(),
            "01/05/2024"
        );
        assert_eq!(
            normalize("ExpiresField", "2024-01-15", &bare()).unwrap(),
            "01/15/2024"
        );
        assert_eq!(
            normalize("ExpiresField", "15-01-2024", &bare()).unwrap(),
            "01/15/2024"
        );
        assert_eq!(
            normalize("ExpiresField", "02/29/2024", &bare()).unwrap(),
            "02/29/2024"
        );
        assert_eq!(
            validate("ExpiresField", "02/29/2023", &bare()).unwrap(),
            vec!["Invalid expiration date format; use MM/DD/YYYY instead."]
        );
        assert_eq!(
            validate("ExpiresField", "not-a-date", &bare()).unwrap(),
            vec!["Invalid expiration date format; use MM/DD/YYYY instead."]
        );
        assert_eq!(
            normalize("ExpiresField", "+1 day", &bare()).unwrap(),
            "+1 day"
        );
        assert!(!validate("ExpiresField", "+1 day", &bare())
            .unwrap()
            .is_empty());
    }

    #[test]
    fn uid_and_gid_stay_in_range_without_assigning() {
        assert!(validate("UidField", "", &bare()).unwrap().is_empty());
        assert_eq!(normalize("UidField", "", &bare()).unwrap(), "");
        assert!(validate("UidField", "0", &bare()).unwrap().is_empty());
        assert!(validate("UidField", "65535", &bare()).unwrap().is_empty());
        assert!(validate("UidField", " 2000 ", &bare()).unwrap().is_empty());
        assert!(validate("GidField", "+12", &bare()).unwrap().is_empty());
        assert_eq!(normalize("UidField", "2000", &bare()).unwrap(), "2000");
        assert_eq!(normalize(r".\GidField", "2001", &bare()).unwrap(), "2001");
        assert_eq!(
            validate("UidField", "65536", &bare()).unwrap(),
            vec!["Invalid user ID."]
        );
        assert_eq!(
            validate("UidField", "-1", &bare()).unwrap(),
            vec!["Invalid user ID."]
        );
        assert_eq!(
            validate("UidField", "012", &bare()).unwrap(),
            vec!["Invalid user ID."]
        );
        assert_eq!(
            validate("GidField", "nope", &bare()).unwrap(),
            vec!["Invalid group ID."]
        );
    }

    #[test]
    fn store_b64_encodes_plain_text_and_keeps_strict() {
        assert_eq!(normalize("StoreB64Field", "", &bare()).unwrap(), "");
        assert_eq!(
            normalize("StoreB64Field", "hello", &bare()).unwrap(),
            "aGVsbG8="
        );
        assert_eq!(
            normalize(r".\StoreB64Field", "aGVsbG8=", &bare()).unwrap(),
            "aGVsbG8="
        );
        assert_eq!(normalize("StoreB64Field", "YQ==", &bare()).unwrap(), "YQ==");
        assert_eq!(
            normalize("StoreB64Field", "YQ==\n", &bare()).unwrap(),
            "YQ==\n"
        );
        let once = normalize("StoreB64Field", "YQ=", &bare()).unwrap();
        assert_ne!(once, "YQ=");
        assert_eq!(normalize("StoreB64Field", &once, &bare()).unwrap(), once);
        assert!(validate("StoreB64Field", "hello", &bare())
            .unwrap()
            .is_empty());
    }

    #[test]
    fn group_membership_requires_a_loaded_catalog() {
        assert!(validate("GroupMembershipField", "999,nope", &bare())
            .unwrap()
            .is_empty());
        let loaded = Context {
            group_ids: &["10", "20"],
            ..Context::default()
        };
        assert!(validate(r".\GroupMembershipField", "10,20", &loaded)
            .unwrap()
            .is_empty());
        assert_eq!(
            validate("GroupMembershipField", "10,21", &loaded).unwrap(),
            vec!["Option [21] not in list."]
        );
        assert_eq!(
            validate("GroupMembershipField", "10,", &loaded).unwrap(),
            vec!["Option [] not in list."]
        );
        assert!(validate("GroupMembershipField", "", &loaded)
            .unwrap()
            .is_empty());
        assert_eq!(
            normalize("GroupMembershipField", "10,21", &loaded).unwrap(),
            "10,21"
        );

        let users = Context {
            user_ids: &[("5", "alice")],
            ..Context::default()
        };
        assert!(validate("MemberField", "5", &users).unwrap().is_empty());
        assert_eq!(
            validate("MemberField", "alice", &users).unwrap(),
            vec!["Option [alice] not in list."]
        );
        assert!(validate("MemberField", "alice", &bare())
            .unwrap()
            .is_empty());
    }

    #[test]
    fn api_key_and_priv_have_no_local_catalog() {
        assert_eq!(normalize("ApiKeyField", "", &bare()).unwrap(), "");
        assert_eq!(
            normalize("ApiKeyField", "key|secret", &bare()).unwrap(),
            "key|secret"
        );
        assert!(validate("ApiKeyField", "not-a-key", &bare())
            .unwrap()
            .is_empty());
        assert!(validate("PrivField", "page-all,bogus", &bare())
            .unwrap()
            .is_empty());
        let privs = Context {
            privilege_names: &["page-all"],
            ..Context::default()
        };
        assert!(validate("PrivField", "page-all", &privs).unwrap().is_empty());
        assert_eq!(
            validate("PrivField", "page-all,bogus", &privs).unwrap(),
            vec!["Option [bogus] not in list.".to_string()]
        );
        assert_eq!(
            normalize("PrivField", "page-all", &bare()).unwrap(),
            "page-all"
        );
        assert!(validate("TextField", "x", &bare()).is_none());
        assert!(normalize("TextField", "x", &bare()).is_none());
    }
}
