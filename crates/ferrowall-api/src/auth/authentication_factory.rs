//! `Auth/AuthenticationFactory.php` and `Auth/Services/WebGui.php`: a service's servers,
//! tried in turn, with the audit log lines PHP writes.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use tokio::sync::Semaphore;

use ferrowall_model::syslog::{self, Facility, Severity};
use ferrowall_model::{Document, Element};

use super::group_sync;
use super::ldap::Ldap;
use super::radius::Radius;
use super::totp::Totp;
use super::{local, padded, text, User};
use crate::backend::Configd;
use ferrowall_model::syslog::log;

pub const LOCAL_DATABASE: &str = "Local Database";
const LOCAL_CLASS: &str = r"OPNsense\Auth\Local";

/// A service that signs users in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Service {
    WebGui,
}

impl Service {
    fn name(self) -> &'static str {
        match self {
            Service::WebGui => "WebGui",
        }
    }

    fn class(self) -> &'static str {
        match self {
            Service::WebGui => r"OPNsense\Auth\Services\WebGui",
        }
    }

    /// `checkConstraints()` (26.7.10): the web GUI refuses `installer` while its scope is
    /// `system`.
    fn constraints_hold(self, doc: &Document, user: &str) -> bool {
        match self {
            Service::WebGui => {
                user != "installer"
                    || !doc
                        .root
                        .child("system")
                        .into_iter()
                        .flat_map(Element::elements)
                        .find(|node| {
                            node.name == "user"
                                && node.child("name").map(Element::text).as_deref() == Some(user)
                        })
                        .is_some_and(|node| {
                            node.child("scope").map(Element::text).as_deref() == Some("system")
                        })
            }
        }
    }

    /// `WebGui::supportedAuthenticators()`: `system/webgui/authmode`, or the local database.
    fn servers(self, doc: &Document) -> Vec<String> {
        let authmode = doc
            .root
            .child("system")
            .and_then(|system| system.child("webgui"))
            .map(|webgui| text(webgui, "authmode"))
            .unwrap_or_default();
        if authmode.is_empty() {
            vec![LOCAL_DATABASE.to_string()]
        } else {
            authmode.split(',').map(str::to_string).collect()
        }
    }
}

/// What a server name stands for (`AuthenticationFactory::get()`): one of the connectors,
/// set up from its `system/authserver` (`setProperties()`).
#[derive(Debug, Clone)]
pub enum Server {
    Local,
    LocalTotp(Totp),
    Ldap(Ldap),
    LdapTotp(Ldap, Totp),
    Radius(Radius),
    /// A type ferrowall can't use yet: the captive portal's vouchers.
    Unavailable(String),
    Unknown,
}

impl Server {
    /// The connector's class, as the audit log names it.
    pub fn class(&self) -> &'static str {
        match self {
            Server::Local | Server::Unavailable(_) | Server::Unknown => LOCAL_CLASS,
            Server::LocalTotp(_) => r"OPNsense\Auth\LocalTOTP",
            Server::Ldap(_) => r"OPNsense\Auth\LDAP",
            Server::LdapTotp(..) => r"OPNsense\Auth\LDAPTOTP",
            Server::Radius(_) => r"OPNsense\Auth\Radius",
        }
    }
}

/// The server named `name`.
pub fn server(doc: &Document, name: &str) -> Server {
    if name == LOCAL_DATABASE {
        return Server::Local;
    }
    let configured = doc.root.child("system").and_then(|system| {
        system.elements().find(|child| {
            child.name == "authserver"
                && text(child, "name") == name
                && !text(child, "type").is_empty()
        })
    });
    let Some(authserver) = configured else {
        return Server::Unknown;
    };
    match text(authserver, "type").as_str() {
        "local" => Server::Local,
        "totp" => Server::LocalTotp(Totp::from_server(authserver)),
        "ldap" => Server::Ldap(Ldap::from_server(authserver)),
        "ldap-totp" => {
            Server::LdapTotp(Ldap::from_server(authserver), Totp::from_server(authserver))
        }
        "radius" => Server::Radius(Radius::from_server(authserver)),
        other => Server::Unavailable(other.to_string()),
    }
}

/// Where a sign-in's group sync writes (`setGroupMembership()`): the config and configd.
#[derive(Debug, Clone)]
pub struct System {
    pub config_path: PathBuf,
    pub configd: Configd,
    /// Who the sync's config save is by (`Config::getRevisionContext()` for the caller).
    pub revision: ferrowall_model::Revision,
}

/// One server's answer for a user: the local user it signs in as (when it passed), and the
/// connector's `getLastAuthProperties()` and `getLastAuthErrors()`.
#[derive(Debug, Default)]
pub struct Checked {
    pub user: Option<User>,
    pub properties: serde_json::Map<String, serde_json::Value>,
    pub errors: serde_json::Map<String, serde_json::Value>,
}

/// The local user a directory user signs in as: their account when they have one (found
/// case-insensitively when the server says so), else their name alone.
fn signed_in(doc: &Document, name: &str, case_insensitive: bool) -> User {
    group_sync::local_user(doc, name, case_insensitive).map_or_else(
        || User {
            name: name.to_string(),
            uid: String::new(),
            privileges: Vec::new(),
            disabled: false,
            expires: String::new(),
            landing_page: None,
            should_change_password: false,
        },
        User::from_element,
    )
}

/// `TOTP::_authenticate()`'s first half: the password after a valid token, from the user's
/// seed (found as the connector finds users).
fn after_token<'a>(
    doc: &Document,
    totp: &Totp,
    user: &str,
    typed: &'a str,
    case_insensitive: bool,
) -> Option<&'a str> {
    let seed =
        group_sync::local_user(doc, user, case_insensitive).map(|found| text(found, "otp_seed"))?;
    totp.password_after_token(&seed, typed, jiff::Timestamp::now().as_second())
}

fn ldap_check(
    doc: &Document,
    ldap: &Ldap,
    user: &str,
    password: &str,
    system: Option<&System>,
) -> Checked {
    let answer = ldap.authenticate(user, password);
    let mut checked = Checked {
        user: None,
        properties: answer.properties,
        errors: answer.errors,
    };
    if !answer.bound {
        return checked;
    }
    let groups = |list: &str| -> Vec<String> {
        if super::php_empty(list) {
            Vec::new()
        } else {
            list.to_lowercase().split(',').map(String::from).collect()
        }
    };
    let mut fresh = None;
    if let Some(system) = system {
        if ldap.syncs_groups() {
            let defaults = groups(&ldap.sync_default_groups);
            let scope = if ldap.sync_memberof {
                groups(&ldap.sync_memberof_groups)
            } else {
                defaults.clone()
            };
            let memberof = ldap.sync_memberof_values(&answer.memberof);
            let target = group_sync::Target {
                config_path: &system.config_path,
                configd: &system.configd,
                revision: &system.revision,
            };
            let _ = group_sync::set_group_membership(
                &target,
                &group_sync::Sync {
                    user,
                    memberof: &memberof,
                    scope: &scope,
                    create_user: ldap.sync_create_local_users,
                    default_groups: &defaults,
                    case_insensitive: ldap.case_insensitive,
                },
            );
            fresh = ferrowall_model::Config::open(&system.config_path)
                .ok()
                .map(|config| config.document);
        }
    }
    checked.user = Some(signed_in(
        fresh.as_ref().unwrap_or(doc),
        user,
        ldap.case_insensitive,
    ));
    checked
}

fn radius_check(
    doc: &Document,
    radius: &Radius,
    user: &str,
    password: &str,
    system: Option<&System>,
) -> Checked {
    let answer = radius.authenticate(user, password);
    let mut checked = Checked {
        properties: answer.properties,
        ..Checked::default()
    };
    if let Some(error) = answer.error {
        log(
            Facility::Auth,
            Severity::Error,
            "audit",
            &format!("RadiusError: {error}"),
        );
        checked
            .errors
            .insert("error".into(), serde_json::json!(error));
    }
    if !answer.accepted {
        return checked;
    }
    let mut fresh = None;
    if let Some(system) = system {
        if radius.sync_memberof || radius.sync_create_local_users {
            let class = checked
                .properties
                .get("class")
                .map(crate::php::string)
                .unwrap_or_default();
            let scope = if radius.sync_memberof {
                radius.sync_memberof_groups.clone()
            } else {
                radius.sync_default_groups.clone()
            };
            let target = group_sync::Target {
                config_path: &system.config_path,
                configd: &system.configd,
                revision: &system.revision,
            };
            let _ = group_sync::set_group_membership(
                &target,
                &group_sync::Sync {
                    user,
                    memberof: &class,
                    scope: &scope,
                    create_user: radius.sync_create_local_users,
                    default_groups: &radius.sync_default_groups,
                    case_insensitive: false,
                },
            );
            fresh = ferrowall_model::Config::open(&system.config_path)
                .ok()
                .map(|config| config.document);
        }
    }
    checked.user = Some(signed_in(fresh.as_ref().unwrap_or(doc), user, false));
    checked
}

/// An authentication connector (`IAuthConnector`): it checks a user, and keeps what it learnt
/// about them for the asking. Its calls block (the directory and RADIUS answer over the
/// network, and a failure is padded as PHP's is), so an async caller runs it off the runtime.
pub trait Authenticator: Send {
    /// `authenticate($username, $password)`.
    fn authenticate(&mut self, user: &str, password: &str) -> bool;
    /// `getLastAuthProperties()`.
    fn last_properties(&self) -> serde_json::Map<String, serde_json::Value>;
    /// `getLastAuthErrors()`.
    fn last_errors(&self) -> serde_json::Map<String, serde_json::Value>;
    /// `getUserName($username)`: the local user's own spelling when names match
    /// case-insensitively, `None` when there is no such user; the name as given otherwise.
    fn user_name(&self, user: &str) -> Option<String>;
}

/// A configured server as an `Authenticator`.
struct Connector {
    doc: Arc<Document>,
    server: Server,
    system: Option<System>,
    last: Checked,
}

impl Authenticator for Connector {
    /// `Base::authenticate()`: a failure answers no earlier than two seconds after the
    /// attempt began.
    fn authenticate(&mut self, user: &str, password: &str) -> bool {
        let started = std::time::Instant::now();
        self.last = check(
            &self.doc,
            &self.server,
            user,
            password,
            self.system.as_ref(),
        );
        let passed = self.last.user.is_some();
        if !passed {
            if let Some(left) = std::time::Duration::from_secs(2).checked_sub(started.elapsed()) {
                std::thread::sleep(left);
            }
        }
        passed
    }

    fn user_name(&self, user: &str) -> Option<String> {
        match &self.server {
            Server::Ldap(ldap) | Server::LdapTotp(ldap, _) if ldap.case_insensitive => {
                group_sync::local_user(&self.doc, user, true).map(|found| text(found, "name"))
            }
            _ => Some(user.to_string()),
        }
    }

    fn last_properties(&self) -> serde_json::Map<String, serde_json::Value> {
        self.last.properties.clone()
    }

    fn last_errors(&self) -> serde_json::Map<String, serde_json::Value> {
        self.last.errors.clone()
    }
}

/// `$authenticator->authenticate($username, $password)` for one server, unpadded.
pub fn check(
    doc: &Document,
    server: &Server,
    user: &str,
    password: &str,
    system: Option<&System>,
) -> Checked {
    match server {
        Server::Local => Checked {
            user: local::authenticate(doc, user, password),
            ..Checked::default()
        },
        Server::LocalTotp(totp) => Checked {
            user: after_token(doc, totp, user, password, false)
                .and_then(|password| local::authenticate(doc, user, password)),
            ..Checked::default()
        },
        Server::Ldap(ldap) => ldap_check(doc, ldap, user, password, system),
        Server::LdapTotp(ldap, totp) => {
            match after_token(doc, totp, user, password, ldap.case_insensitive) {
                Some(password) => ldap_check(doc, ldap, user, password, system),
                None => Checked::default(),
            }
        }
        Server::Radius(radius) => radius_check(doc, radius, user, password, system),
        Server::Unavailable(_) | Server::Unknown => Checked::default(),
    }
}

/// Tries a service's servers for a user, padding each failure as `Base::authenticate()`
/// does and logging as `AuthenticationFactory::authenticate()` does (ident `audit`,
/// `LOG_AUTH`).
#[derive(Debug, Clone)]
pub struct AuthenticationFactory {
    log: PathBuf,
    /// Attempts running at once. In PHP each failed attempt holds a worker for its padding,
    /// which bounds how fast passwords can be guessed; this is that bound.
    attempts: Arc<Semaphore>,
}

/// Attempts at once, about the stock GUI's PHP worker pool.
const ATTEMPTS: usize = 16;

impl Default for AuthenticationFactory {
    fn default() -> AuthenticationFactory {
        AuthenticationFactory::new()
    }
}

impl AuthenticationFactory {
    pub fn new() -> AuthenticationFactory {
        AuthenticationFactory {
            log: PathBuf::from("/var/run/log"),
            attempts: Arc::new(Semaphore::new(ATTEMPTS)),
        }
    }

    /// Where log lines go, `/var/run/log` unless changed (for tests).
    #[must_use]
    pub fn with_log(mut self, socket: impl AsRef<Path>) -> AuthenticationFactory {
        self.log = socket.as_ref().to_path_buf();
        self
    }

    /// One check of a password or API key: it hashes, so it runs off the request workers, and a
    /// failure is padded to two seconds. A place among the attempts at once is held throughout,
    /// padding included, as a PHP worker is.
    pub async fn attempt<T: Send + 'static>(
        &self,
        check: impl FnOnce() -> Option<T> + Send + 'static,
    ) -> Option<T> {
        let _place = self.attempts.acquire().await.ok()?;
        let started = Instant::now();
        let outcome = tokio::task::spawn_blocking(check).await.ok().flatten();
        padded(started, outcome).await
    }

    fn audit(&self, severity: Severity, message: &str) {
        syslog::log_to(&self.log, Facility::Auth, severity, "audit", message);
    }

    /// `get($authserver)`: the connector for a server name, when it names one ferrowall can
    /// use.
    pub fn get(
        &self,
        doc: Arc<Document>,
        name: &str,
        system: Option<System>,
    ) -> Option<Box<dyn Authenticator>> {
        let found = server(&doc, name);
        if matches!(found, Server::Unknown | Server::Unavailable(_)) {
            return None;
        }
        Some(Box::new(Connector {
            doc,
            server: found,
            system,
            last: Checked::default(),
        }))
    }

    pub async fn authenticate(
        &self,
        doc: Arc<Document>,
        service: Service,
        user: &str,
        password: &str,
        system: Option<System>,
        remote: Option<std::net::IpAddr>,
    ) -> Option<User> {
        // `$_SERVER['REMOTE_ADDR']`, `-` without one (the command line).
        let at = remote.map_or_else(|| "-".to_string(), |remote| remote.to_string());
        let mut last_used = None;
        for name in service.servers(&doc) {
            let found = server(&doc, &name);
            match &found {
                Server::Unknown => continue,
                Server::Unavailable(kind) => {
                    self.audit(
                        Severity::Warning,
                        &format!(
                            "authentication server {name} ({kind}) is not available in ferrowall"
                        ),
                    );
                    continue;
                }
                _ => {}
            }
            let class = found.class();
            last_used = Some(class);
            let (checked_doc, checked_user, checked_password, checked_system) = (
                Arc::clone(&doc),
                user.to_string(),
                password.to_string(),
                system.clone(),
            );
            let attempt = move || {
                check(
                    &checked_doc,
                    &found,
                    &checked_user,
                    &checked_password,
                    checked_system.as_ref(),
                )
                .user
            };
            let outcome = self.attempt(attempt).await;
            if let Some(signed) = outcome {
                if !service.constraints_hold(&doc, user) {
                    self.audit(
                        Severity::Warning,
                        &format!(
                            "user {user} could not authenticate for {}, failed constraints on {} authenticated via {class} at {at}",
                            service.name(),
                            service.class()
                        ),
                    );
                    return None;
                }
                self.audit(
                    Severity::Notice,
                    &format!(
                        "user {user} authenticated successfully for {} [using {} + {class}] at {at}",
                        service.name(),
                        service.class()
                    ),
                );
                return Some(signed);
            }
            self.audit(
                Severity::Debug,
                &format!(
                    "user {user} failed authentication for {} on {} via {class} at {at}",
                    service.name(),
                    service.class()
                ),
            );
        }
        self.audit(
            Severity::Warning,
            &format!(
                "user {user} could not authenticate for {}. [using {} + {}] at {at}",
                service.name(),
                service.class(),
                last_used.unwrap_or("-")
            ),
        );
        None
    }
}
