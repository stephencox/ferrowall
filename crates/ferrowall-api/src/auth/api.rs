//! `Auth/API.php` and `Auth/FieldTypes/ApiKeyField.php`: API keys and their secrets.
//!
//! A user's `<apikeys>` holds one `key|crypt(secret, '$6$')` line per key. The older form, an
//! `<item>` with `<key>` and `<secret>` per key, is read the same way, as `ApiKeyField`
//! converts it on load.

use ferrowall_model::{Document, Element};

use super::{local, password, text, User};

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
