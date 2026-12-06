//! `www/system_usermanager_passwordmg.php` (26.7.10): Lobby › Password, the signed-in user's
//! own password and language, and a new OTP seed for members of the groups
//! `system/user_allow_gen_token` names.
//!
//! The GET is the user's language (none for a user not in the config), the message the page
//! shows (`?savemsg=`, or the password policy's notice while the session must change its
//! password), the languages, and whether the OTP seed may be asked for. The POST is either
//! the seed request (a new 20-byte base32 seed written, its `otpauth://` URL answered) or the
//! save: the old password verified and the two new ones compared ("The passwords do not
//! match." for either), the policy checked (`Local::checkPolicy()`), then the language set or
//! dropped and the new password hashed as `local_user_set_password()` hashes it. The OS
//! account (`local_user_set()`) is synced by configd's `auth sync user`, as the user
//! manager's saves do. The saved message is in the language the request came in, as the
//! stock page words it before its redirect.

use ferrowall_model::{Element, Error};
use serde_json::{json, Value};

use super::legacy::{isset, set, unset, Page, Saved, Step, Visit, Write};

pub const PAGE: Page = Page {
    name: "system_usermanager_passwordmg.php",
    get,
    post,
    prefetch: &[],
    reads: false,
};

/// The user's entry in `system`, when they are a local user.
fn user<'a>(visit: &'a Visit, name: &str) -> Option<&'a Element> {
    visit
        .doc
        .root
        .child("system")?
        .children_named("user")
        .find(|user| user.child("name").map(Element::text).as_deref() == Some(name))
}

/// `local_user_get_groups()` names, sorted, filtered to existing groups as
/// `getUserGroups()` does.
fn user_groups(visit: &Visit, name: &str) -> Vec<String> {
    let Some(uid) = user(visit, name).map(|user| child_text(user, "uid")) else {
        return Vec::new();
    };
    let Some(system) = visit.doc.root.child("system") else {
        return Vec::new();
    };
    system
        .children_named("group")
        .filter(|group| {
            group
                .children_named("member")
                .any(|member| member.text().split(',').any(|listed| listed == uid))
        })
        .map(|group| child_text(group, "name"))
        .collect()
}

fn child_text(element: &Element, name: &str) -> String {
    element.child(name).map(Element::text).unwrap_or_default()
}

/// `$user_allow_gen_token`: `system/user_allow_gen_token` set and naming one of the user's
/// groups.
fn may_request_seed(visit: &Visit, name: &str) -> bool {
    let Some(system) = visit.doc.root.child("system") else {
        return false;
    };
    if !isset(system, "user_allow_gen_token") {
        return false;
    }
    let groups = user_groups(visit, name);
    child_text(system, "user_allow_gen_token")
        .split(',')
        .any(|group| groups.iter().any(|own| own == group))
}

fn get(visit: &Visit) -> Result<Value, Error> {
    let name = visit.user;
    let savemsg = match visit.query.get("savemsg") {
        Some(message) => Some(crate::php::htmlspecialchars(&crate::php::string(message))),
        None if visit.should_change_password => Some(
            visit
                .catalog
                .gettext(
                    "Your password does not match the selected security policies. Please provide a new one.",
                )
                .to_string(),
        ),
        None => None,
    };
    let language = user(visit, name).map(|user| child_text(user, "language"));
    let languages: Value = serde_json::from_str(&visit.configd("system list locales"))
        .ok()
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}));
    Ok(json!({
        "pconfig": {"language": language},
        "savemsg": savemsg,
        "languages": languages,
        "user_allow_gen_token": may_request_seed(visit, name),
    }))
}

/// A posted field as PHP reads `$pconfig[$key]`: missing is null.
fn field(post: &Value, key: &str) -> Option<String> {
    post.get(key)
        .filter(|value| !value.is_null())
        .map(crate::php::string)
}

/// The seed request: a new seed for a permitted local user, written; otherwise `failed`.
fn request_seed(visit: &mut Visit) -> Saved {
    let name = visit.user.to_string();
    if !(may_request_seed(visit, &name) && user(visit, &name).is_some()) {
        return Saved::Page {
            answer: json!({"status": "failed"}),
            write: None,
            steps: Vec::new(),
        };
    }
    let mut random = [0u8; 20];
    if getrandom::fill(&mut random).is_err() {
        return Saved::Page {
            answer: json!({"status": "failed"}),
            write: None,
            steps: Vec::new(),
        };
    }
    let seed = crate::auth::user::base32(&random);
    let hostname = visit
        .doc
        .root
        .child("system")
        .map(|system| child_text(system, "hostname"))
        .unwrap_or_default();
    if let Some(entry) = user_mut(visit, &name) {
        set(entry, "otp_seed", &seed);
    }
    let url = format!(
        "otpauth://totp/{name}@{}?secret={seed}&issuer=OPNsense&image=https://docs.opnsense.org/_static/favicon.png",
        crate::php::htmlspecialchars(&hostname)
    );
    Saved::Page {
        answer: json!({"otp_seed": seed, "otp_seed_url": url, "status": "ok"}),
        write: Some(Write::Default),
        steps: Vec::new(),
    }
}

fn user_mut<'a>(visit: &'a mut Visit, name: &str) -> Option<&'a mut Element> {
    visit
        .doc
        .root
        .child_mut("system")?
        .elements_mut()
        .find(|user| {
            user.name == "user" && user.child("name").map(Element::text).as_deref() == Some(name)
        })
}

fn post(visit: &mut Visit, post: &Value) -> Saved {
    if !crate::php::empty(post.get("request_otp_seed")) {
        return request_seed(visit);
    }
    let name = visit.user.to_string();
    let catalog = visit.catalog;
    let found = user(visit, &name).is_some();
    let (old, new, confirm) = (
        field(post, "passwordfld0"),
        field(post, "passwordfld1"),
        field(post, "passwordfld2"),
    );
    // `$pconfig['passwordfld1'] !== ''`: a missing field (null) counts as given.
    let changing = new.as_deref() != Some("") || confirm.as_deref() != Some("");
    let mut errors: Vec<String> = Vec::new();
    if changing {
        let stored = user(visit, &name)
            .map(|user| child_text(user, "password"))
            .unwrap_or_default();
        let (new_text, confirm_text) =
            (new.clone().unwrap_or_default(), confirm.unwrap_or_default());
        if !crate::php::loose_eq(&new_text, &confirm_text)
            || !crate::auth::password::verify(&old.clone().unwrap_or_default(), &stored)
        {
            errors.push(catalog.gettext("The passwords do not match.").into());
        }
        if !found {
            errors.push(
                catalog
                    .gettext("Sorry, you cannot change settings for a non-local user.")
                    .into(),
            );
        } else if errors.is_empty() {
            errors = crate::auth::local::check_policy(
                visit.doc,
                catalog,
                &name,
                &old.unwrap_or_default(),
                &new_text,
            );
        }
    }
    if !errors.is_empty() {
        return Saved::Invalid(errors);
    }
    let language = field(post, "language").unwrap_or_default();
    let compliance = crate::auth::user::compliance(visit.doc);
    let mut steps = Vec::new();
    let mut password_changed = false;
    // A user who isn't in the config has nothing to set here: PHP would write a stray
    // `<user>` holding only the language (`$userindex[$username]` is null).
    if let Some(entry) = user_mut(visit, &name) {
        if !crate::php::empty_text(&language) {
            set(entry, "language", &language);
        } else if isset(entry, "language") {
            unset(entry, "language");
        }
        if changing {
            let password = new.unwrap_or_default();
            set(
                entry,
                "password",
                &crate::auth::password::hash(&password, compliance),
            );
            set(entry, "pwd_changed_at", &crate::auth::user::microtime());
            steps.push(Step::configd("auth sync user", &[&name]));
            password_changed = true;
        }
    }
    let savemsg =
        ferrowall_model::sprintf(catalog.gettext("Saved settings for user \"%s\""), &[&name]);
    Saved::Page {
        answer: json!({
            "result": "saved",
            "savemsg": savemsg,
            "password_changed": password_changed,
        }),
        write: Some(Write::Default),
        steps,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_field_counts_as_given() {
        assert_eq!(field(&json!({}), "passwordfld1"), None);
        assert_eq!(
            field(&json!({"passwordfld1": ""}), "passwordfld1"),
            Some(String::new())
        );
    }
}
