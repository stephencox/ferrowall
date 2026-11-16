//! `Validators/Url.php`: `filter_var($value, FILTER_VALIDATE_URL)`. That is PHP's
//! `php_filter_validate_url()`: every character must survive `FILTER_SANITIZE_URL`, the
//! string must parse with `php_url_parse_ex()`, it needs a scheme, http and https need a
//! valid host name, other schemes a host unless they are mailto, news or file, and the user
//! and password may only hold the RFC 3986 userinfo characters.

use std::net::Ipv6Addr;

pub(super) fn validate(value: &str) -> bool {
    if !value.bytes().all(sanitize_keeps) {
        return false;
    }
    let Some(url) = parse(value.as_bytes()) else {
        return false;
    };
    let Some(scheme) = url.scheme else {
        return false;
    };
    if scheme.eq_ignore_ascii_case(b"http") || scheme.eq_ignore_ascii_case(b"https") {
        let Some(host) = url.host else {
            return false;
        };
        if host.len() > 2 && host[0] == b'[' && host[host.len() - 1] == b']' {
            let inner = std::str::from_utf8(&host[1..host.len() - 1]).unwrap_or_default();
            if inner.parse::<Ipv6Addr>().is_ok() {
                return true;
            }
        }
        if !valid_hostname(host) {
            return false;
        }
    }
    if url.host.is_none() && !matches!(scheme, b"mailto" | b"news" | b"file") {
        return false;
    }
    url.user.is_none_or(valid_userinfo) && url.pass.is_none_or(valid_userinfo)
}

/// The characters `FILTER_SANITIZE_URL` keeps.
fn sanitize_keeps(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || b"$-_.+!*'(),{}|\\^~[]`<>#%\";/?:@&=".contains(&byte)
}

/// `_php_filter_validate_domain()` with `FILTER_FLAG_HOSTNAME`.
fn valid_hostname(host: &[u8]) -> bool {
    let host = host.strip_suffix(b".").unwrap_or(host);
    if host.len() > 253
        || host
            .first()
            .is_none_or(|first| !first.is_ascii_alphanumeric())
    {
        return false;
    }
    host.split(|&byte| byte == b'.').all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && label.first().is_some_and(u8::is_ascii_alphanumeric)
            && label.last().is_some_and(u8::is_ascii_alphanumeric)
            && label
                .iter()
                .all(|&byte| byte.is_ascii_alphanumeric() || byte == b'-')
    })
}

/// `is_userinfo_valid()`.
fn valid_userinfo(text: &[u8]) -> bool {
    let mut at = 0;
    while at < text.len() {
        let byte = text[at];
        if byte.is_ascii_alphanumeric() || b"-._~!$&'()*+,;=:".contains(&byte) {
            at += 1;
        } else if byte == b'%'
            && at + 2 < text.len()
            && text[at + 1].is_ascii_digit()
            && text[at + 2].is_ascii_hexdigit()
        {
            at += 3;
        } else {
            return false;
        }
    }
    true
}

#[derive(Debug, Default)]
struct Url<'a> {
    scheme: Option<&'a [u8]>,
    user: Option<&'a [u8]>,
    pass: Option<&'a [u8]>,
    host: Option<&'a [u8]>,
}

/// The parts of `php_url_parse_ex()` that validation reads; `None` where PHP's
/// `parse_url()` returns false.
fn parse(text: &[u8]) -> Option<Url<'_>> {
    let mut url = Url::default();
    let colon = text.iter().position(|&byte| byte == b':');
    let start = match colon {
        Some(colon) if colon > 0 => {
            let scheme_ok = text[..colon]
                .iter()
                .all(|&byte| byte.is_ascii_alphanumeric() || b"+-.".contains(&byte));
            if !scheme_ok {
                let question = text
                    .iter()
                    .position(|&byte| byte == b'?')
                    .unwrap_or(text.len());
                if colon + 1 < text.len() && colon < question {
                    return parse_port(text, colon, url);
                } else if text.starts_with(b"//") {
                    return parse_host(text, 2, url, false);
                }
                return Some(url);
            }
            if colon + 1 == text.len() {
                url.scheme = Some(&text[..colon]);
                return Some(url);
            }
            if text[colon + 1] != b'/' {
                let digits = text[colon + 1..]
                    .iter()
                    .take_while(|byte| byte.is_ascii_digit())
                    .count();
                let after = colon + 1 + digits;
                if (after == text.len() || text[after] == b'/') && digits + 1 < 7 {
                    return parse_port(text, colon, url);
                }
                url.scheme = Some(&text[..colon]);
                return Some(url);
            }
            url.scheme = Some(&text[..colon]);
            if text.get(colon + 2) != Some(&b'/') {
                return Some(url);
            }
            if url
                .scheme
                .is_some_and(|scheme| scheme.eq_ignore_ascii_case(b"file"))
                && text.get(colon + 3) == Some(&b'/')
            {
                return Some(url);
            }
            colon + 3
        }
        Some(colon) => return parse_port(text, colon, url),
        None if text.starts_with(b"//") => 2,
        None => return Some(url),
    };
    parse_host(text, start, url, false)
}

/// The `parse_port:` branch: `host:port` without a scheme, or a leading colon.
fn parse_port<'a>(text: &'a [u8], colon: usize, url: Url<'a>) -> Option<Url<'a>> {
    let digits = text[colon + 1..]
        .iter()
        .take(6)
        .take_while(|byte| byte.is_ascii_digit())
        .count();
    let after = colon + 1 + digits;
    if digits > 0 && digits < 6 && (after == text.len() || text[after] == b'/') {
        let port: u32 = std::str::from_utf8(&text[colon + 1..after])
            .ok()?
            .parse()
            .ok()?;
        if port > 65535 {
            return None;
        }
        let start = if text.starts_with(b"//") { 2 } else { 0 };
        return parse_host(text, start, url, true);
    }
    if digits == 0 && after == text.len() {
        return None;
    }
    if text.starts_with(b"//") {
        return parse_host(text, 2, url, false);
    }
    Some(url)
}

/// The `parse_host:` label: `[user[:pass]@]host[:port]` up to the first `/`, `?` or `#`.
fn parse_host<'a>(
    text: &'a [u8],
    start: usize,
    mut url: Url<'a>,
    has_port: bool,
) -> Option<Url<'a>> {
    let rest = &text[start..];
    let end = rest
        .iter()
        .position(|byte| b"/?#".contains(byte))
        .unwrap_or(rest.len());
    let mut authority = &rest[..end];
    if let Some(at) = authority.iter().rposition(|&byte| byte == b'@') {
        let userinfo = &authority[..at];
        match userinfo.iter().position(|&byte| byte == b':') {
            Some(colon) => {
                url.user = Some(&userinfo[..colon]);
                url.pass = Some(&userinfo[colon + 1..]);
            }
            None => url.user = Some(userinfo),
        }
        authority = &authority[at + 1..];
    }
    let bracketed = authority.first() == Some(&b'[') && authority.last() == Some(&b']');
    let mut host = authority;
    if !bracketed {
        if let Some(colon) = authority.iter().rposition(|&byte| byte == b':') {
            if !has_port {
                let port = &authority[colon + 1..];
                if port.len() > 5 {
                    return None;
                }
                if !port.is_empty() && !port_ok(port) {
                    return None;
                }
            }
            host = &authority[..colon];
        }
    }
    if host.is_empty() {
        return None;
    }
    url.host = Some(host);
    Some(url)
}

/// `ZEND_STRTOL()` reads at least one digit and the value fits a port.
fn port_ok(port: &[u8]) -> bool {
    let digits = port.iter().take_while(|byte| byte.is_ascii_digit()).count();
    digits > 0
        && std::str::from_utf8(&port[..digits])
            .ok()
            .and_then(|digits| digits.parse::<u32>().ok())
            .is_some_and(|port| port <= 65535)
}
