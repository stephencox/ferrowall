//! `Auth/API.php` and `Auth/FieldTypes/ApiKeyField.php`: API keys and their secrets.
//!
//! A user's `<apikeys>` holds one `key|crypt(secret, '$6$')|created|description` line per
//! key (older releases wrote `key|crypt` only). The oldest form, an `<item>` with `<key>` and
//! `<secret>` per key, is read the same way, as `ApiKeyField` converts it on load.

use ferrowall_model::fields::auth::api_keys;
use ferrowall_model::{Document, Element};

use super::{local, password, text, User};

/// A user's `<apikeys>` as `ApiKeyField` holds it once loaded.
pub fn stored_keys(user: &Element) -> String {
    let Some(apikeys) = user.child("apikeys") else {
        return String::new();
    };
    let items: Vec<&Element> = apikeys
        .elements()
        .filter(|child| child.name == "item")
        .collect();
    if items.is_empty() {
        return apikeys.text();
    }
    items
        .iter()
        .map(|item| format!("{}|{}", text(item, "key"), text(item, "secret")))
        .collect::<Vec<_>>()
        .join("\n")
}

/// `API::_authenticate()`: the user holding `key` is not disabled or expired, and `secret`
/// verifies against the key's stored crypt.
pub fn authenticate(doc: &Document, key: &str, secret: &str) -> Option<User> {
    super::users(doc).find_map(|element| {
        let stored = api_keys::get(&stored_keys(element), key)?;
        let user = User::from_element(element);
        (!user.disabled
            && !local::expired(&user.expires, &jiff::Zoned::now())
            && password::verify(secret, &stored.secret))
        .then_some(user)
    })
}

/// `ApiKeyField::add()` over a user's stored `value`: a new key and secret (each 60 random
/// bytes in base64), and the value with the key, `crypt(secret, '$6$')` and the time added.
pub fn new_key(value: &str) -> (String, String, String) {
    use base64::Engine;
    let random = || {
        let mut bytes = [0u8; 60];
        getrandom::fill(&mut bytes).expect("the system's random source");
        base64::engine::general_purpose::STANDARD.encode(bytes)
    };
    let (key, secret) = (random(), random());
    let hashed = password::sha512_crypt(&secret, "$6$");
    let created = jiff::Timestamp::now().as_second().to_string();
    let line = api_keys::with(value, &key, &hashed, &created);
    (key, secret, line)
}

#[cfg(test)]
mod new_key_tests {
    use super::new_key;

    #[test]
    fn an_api_secret_is_stored_as_sha512_crypt_and_verifies() {
        let (key, secret, line) = new_key("");
        assert_eq!(key.len(), 80, "base64 of 60 bytes");
        assert_eq!(secret.len(), 80);
        // key|secret|created|descr (26.7.10).
        let fields: Vec<&str> = line.split('|').collect();
        assert_eq!(fields.len(), 4, "{line}");
        let (stored_key, hashed) = (fields[0], fields[1]);
        assert_eq!(stored_key, key);
        assert!(hashed.starts_with("$6$$"), "{hashed}");
        assert!(fields[2].parse::<i64>().is_ok(), "{line}");
        assert_eq!(fields[3], "");
        assert!(crate::auth::password::verify(&secret, hashed));
        assert!(!crate::auth::password::verify("wrong", hashed));
        // A second key goes on its own line after the first.
        let (_, _, two) = new_key(&line);
        assert_eq!(two.lines().count(), 2);
        assert!(two.starts_with(&line));
    }
}
