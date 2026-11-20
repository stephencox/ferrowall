//! `Auth/API.php` and `Auth/FieldTypes/ApiKeyField.php`: API keys and their secrets.
//!
//! A user's `<apikeys>` holds one `key|crypt(secret, '$6$')` line per key. The older form, an
//! `<item>` with `<key>` and `<secret>` per key, is read the same way, as `ApiKeyField`
//! converts it on load.

use ferrowall_model::{Document, Element};

use super::{local, password, text, User};

/// A user's `<apikeys>` as `ApiKeyField` holds it: one `key|crypt` line per key.
pub fn stored_keys(user: &Element) -> String {
    user.child("apikeys")
        .map(|apikeys| {
            keys(apikeys)
                .into_iter()
                .map(|(key, hashed)| format!("{key}|{hashed}"))
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default()
}

/// The `(key, crypt)` pairs of one user's `<apikeys>`.
fn keys(apikeys: &Element) -> Vec<(String, String)> {
    let items: Vec<&Element> = apikeys
        .elements()
        .filter(|child| child.name == "item")
        .collect();
    if !items.is_empty() {
        return items
            .iter()
            .map(|item| (text(item, "key"), text(item, "secret")))
            .collect();
    }
    apikeys
        .text()
        .split('\n')
        .filter(|line| !line.is_empty())
        .filter_map(|line| {
            let parts: Vec<&str> = line.split('|').collect();
            (parts.len() == 2).then(|| (parts[0].to_string(), parts[1].to_string()))
        })
        .collect()
}

/// `API::_authenticate()`: the user holding `key` is not disabled or expired, and `secret`
/// verifies against the key's stored crypt.
pub fn authenticate(doc: &Document, key: &str, secret: &str) -> Option<User> {
    super::users(doc).find_map(|element| {
        let apikeys = element.child("apikeys")?;
        let (_, stored) = keys(apikeys)
            .into_iter()
            .find(|(candidate, _)| candidate == key)?;
        let user = User::from_element(element);
        (!user.disabled
            && !local::expired(&user.expires, &jiff::Zoned::now())
            && password::verify(secret, &stored))
        .then_some(user)
    })
}

/// `ApiKeyField::add()` over a user's stored `value`: a new key and secret (each 60 random
/// bytes in base64), and the value with `key|crypt(secret, '$6$')` appended.
pub fn new_key(value: &str) -> (String, String, String) {
    use base64::Engine;
    let random = || {
        let mut bytes = [0u8; 60];
        getrandom::fill(&mut bytes).expect("the system's random source");
        base64::engine::general_purpose::STANDARD.encode(bytes)
    };
    let (key, secret) = (random(), random());
    let hashed = password::sha512_crypt(&secret, "$6$");
    let line = ferrowall_model::fields::auth::api_keys::with(value, &key, &hashed);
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
        let (stored_key, hashed) = line.split_once('|').unwrap();
        assert_eq!(stored_key, key);
        assert!(hashed.starts_with("$6$$"), "{hashed}");
        assert!(crate::auth::password::verify(&secret, hashed));
        assert!(!crate::auth::password::verify("wrong", hashed));
        // A second key goes on its own line after the first.
        let (_, _, two) = new_key(&line);
        assert_eq!(two.lines().count(), 2);
        assert!(two.starts_with(&line));
    }
}
