//! `Auth/Local.php`: the local user database in `config.xml`.

use ferrowall_model::Document;
use jiff::{civil::Date, Span, Zoned};

use super::{password, php_empty, text, User};

/// `Local::_authenticate()`: the user exists, is not disabled, has not expired, and the
/// password verifies.
pub fn authenticate(doc: &Document, user: &str, password: &str) -> Option<User> {
    let user = User::find(doc, user)?;
    let stored = super::users(doc)
        .find(|element| text(element, "name") == user.name)
        .map(|element| text(element, "password"))
        .unwrap_or_default();
    (!user.disabled
        && !expired(&user.expires, &Zoned::now())
        && password::verify(password, &stored))
    .then_some(user)
}

/// `strtotime("-1 day") > strtotime(date("m/d/Y", strtotime($expires)))`: an account works
/// through the whole day it expires on. An `expires` that `strtotime()` can't read is
/// `date()` of `false`, 01/01/1970, so long expired.
pub(crate) fn expired(expires: &str, now: &Zoned) -> bool {
    if php_empty(expires) {
        return false;
    }
    let date = parse_date(expires).unwrap_or(Date::constant(1970, 1, 1));
    let Ok(midnight) = date.to_zoned(now.time_zone().clone()) else {
        return true;
    };
    now.checked_sub(Span::new().days(1))
        .is_ok_and(|day_ago| day_ago.timestamp() > midnight.timestamp())
}

/// The forms `strtotime()` reads that OPNsense writes: `mm/dd/yyyy`, and `yyyy-mm-dd`.
fn parse_date(text: &str) -> Option<Date> {
    let text = text.trim();
    let numbers = |separator: char| -> Option<Vec<i16>> {
        let parts: Vec<i16> = text
            .split(separator)
            .map(|part| part.parse().ok())
            .collect::<Option<_>>()?;
        (parts.len() == 3).then_some(parts)
    };
    if let Some(parts) = numbers('/') {
        return Date::new(
            parts[2],
            i8::try_from(parts[0]).ok()?,
            i8::try_from(parts[1]).ok()?,
        )
        .ok();
    }
    let parts = numbers('-')?;
    Date::new(
        parts[0],
        i8::try_from(parts[1]).ok()?,
        i8::try_from(parts[2]).ok()?,
    )
    .ok()
}

/// `Local::checkPolicy()`: the password policy's messages for a new password in `catalog`'s
/// language (each is gettext()'s, the length put in after), empty when it passes or no
/// policy is set.
pub fn check_policy(
    doc: &Document,
    catalog: &ferrowall_model::gettext::Catalog,
    user: &str,
    old_password: &str,
    new_password: &str,
) -> Vec<String> {
    let webgui = |name: &str| {
        doc.root
            .child("system")
            .and_then(|system| system.child("webgui"))
            .map(|webgui| text(webgui, name))
            .unwrap_or_default()
    };
    let mut result = Vec::new();
    if php_empty(&webgui("enable_password_policy_constraints")) {
        return result;
    }
    let length = webgui("password_policy_length");
    if !php_empty(&length) && new_password.len() < length.trim().parse::<usize>().unwrap_or(0) {
        let length = length.trim().parse::<usize>().unwrap_or(0).to_string();
        result.push(ferrowall_model::sprintf(
            catalog.gettext("Password must have at least %d characters"),
            &[&length],
        ));
    }
    if !php_empty(&webgui("password_policy_complexity")) {
        let has = |test: fn(&char) -> bool| new_password.chars().any(|c| test(&c));
        let groups = [
            has(char::is_ascii_uppercase),
            has(char::is_ascii_lowercase),
            has(char::is_ascii_digit),
            has(|c| "!@#$%^&*()-_=+{};:,<.>".contains(*c)),
        ];
        if old_password == new_password {
            result.push(
                catalog
                    .gettext("Current password equals new password")
                    .to_string(),
            );
        }
        if groups.iter().filter(|&&present| present).count() < 3 {
            result.push(
                catalog
                    .gettext("Password should contain at least 3 of the 4 different character groups (lowercase, uppercase, number, special)")
                    .to_string(),
            );
        } else if new_password.contains(user) {
            result.push(
                catalog
                    .gettext("The username may not be a part of the password")
                    .to_string(),
            );
        }
    }
    result
}

/// `Local::shouldChangePassword()`: with the password policy on, a password older than its
/// duration, or (in compliance mode) one not hashed with SHA-512; and a password the policy
/// would refuse.
pub fn should_change_password(doc: &Document, user: &str, password: Option<&str>) -> bool {
    let system = doc.root.child("system");
    let webgui = |name: &str| {
        system
            .and_then(|system| system.child("webgui"))
            .map(|webgui| text(webgui, name))
            .unwrap_or_default()
    };
    if !php_empty(&webgui("enable_password_policy_constraints")) {
        if let Some(element) = super::users(doc).find(|element| text(element, "name") == user) {
            let duration = webgui("password_policy_duration");
            if !php_empty(&duration) {
                let changed: f64 = text(element, "pwd_changed_at")
                    .trim()
                    .parse()
                    .unwrap_or(0.0);
                let now = jiff::Timestamp::now().as_millisecond() as f64 / 1000.0;
                let days = (now - changed).abs() / 60.0 / 60.0 / 24.0;
                if days >= duration.trim().parse::<f64>().unwrap_or(0.0) {
                    return true;
                }
            }
            if !php_empty(&webgui("password_policy_compliance"))
                && !text(element, "password").starts_with("$6$")
            {
                return true;
            }
        }
    }
    password.is_some_and(|password| {
        // Only whether it refuses counts here: the messages' language doesn't.
        !check_policy(
            doc,
            &ferrowall_model::gettext::Catalog::default(),
            user,
            &format!("~{password}"),
            password,
        )
        .is_empty()
    })
}
