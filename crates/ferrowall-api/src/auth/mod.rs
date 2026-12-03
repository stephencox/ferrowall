//! Twins of `library/OPNsense/Auth/`: password checks, the Local and API authenticators,
//! and the factory that tries a service's servers.

pub mod api;
pub mod authentication_factory;
pub mod group;
pub mod group_sync;
pub mod ldap;
pub mod local;
pub mod mschap;
pub mod password;
pub mod privileges;
pub mod radius;
pub mod totp;
pub mod user;
pub mod user_api_key;

/// The Auth module's API controllers.
pub fn routes(api: &mut crate::mvc::router::Endpoints) {
    group::routes(api);
    privileges::routes(api);
    user::routes(api);
    user_api_key::routes(api);
}

use std::time::{Duration, Instant};

use ferrowall_model::{Document, Element};

/// A user from `system/user`, as the authenticators and the ACL read one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct User {
    pub name: String,
    pub uid: String,
    /// The `priv` entries.
    pub privileges: Vec<String>,
    pub disabled: bool,
    /// `expires` as stored (`mm/dd/yyyy`), empty for none.
    pub expires: String,
    pub landing_page: Option<String>,
    /// Set at login when the password policy asks for a new password
    /// (`Local::shouldChangePassword()`).
    pub should_change_password: bool,
}

impl User {
    /// The user named exactly `name` (names are case-sensitive, as `Local::getUser()` compares).
    pub fn find(doc: &Document, name: &str) -> Option<User> {
        users(doc)
            .find(|user| text(user, "name") == name)
            .map(User::from_element)
    }

    pub(crate) fn from_element(user: &Element) -> User {
        User {
            name: text(user, "name"),
            uid: text(user, "uid"),
            privileges: user
                .elements()
                .filter(|child| child.name == "priv")
                .flat_map(|child| {
                    child
                        .text()
                        .split(',')
                        .map(str::to_string)
                        .collect::<Vec<_>>()
                })
                .filter(|privilege| !privilege.is_empty())
                .collect(),
            disabled: !php_empty(&text(user, "disabled")),
            expires: text(user, "expires"),
            landing_page: Some(text(user, "landing_page")).filter(|page| !page.is_empty()),
            should_change_password: false,
        }
    }
}

pub(crate) fn users(doc: &Document) -> impl Iterator<Item = &Element> {
    doc.root
        .child("system")
        .into_iter()
        .flat_map(|system| system.elements().filter(|child| child.name == "user"))
}

pub(crate) fn text(element: &Element, name: &str) -> String {
    element.child(name).map(Element::text).unwrap_or_default()
}

/// PHP's `empty()` of a string: `""` and `"0"`.
pub(crate) fn php_empty(text: &str) -> bool {
    text.is_empty() || text == "0"
}

/// `Base::authenticate()`'s padding: a failure is answered no earlier than two seconds after
/// the attempt started, so a wrong guess costs the same whatever made it wrong. The wait is a
/// timer, not a held thread.
pub async fn padded<T>(started: Instant, outcome: Option<T>) -> Option<T> {
    if outcome.is_none() {
        tokio::time::sleep_until((started + Duration::from_secs(2)).into()).await;
    }
    outcome
}
