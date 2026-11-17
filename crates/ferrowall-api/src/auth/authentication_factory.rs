//! `Auth/AuthenticationFactory.php` and `Auth/Services/WebGui.php`: a service's servers,
//! tried in turn, with the audit log lines PHP writes.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use tokio::sync::Semaphore;

use ferrowall_model::syslog::{self, Facility, Severity};
use ferrowall_model::{Document, Element};

use super::{local, padded, text, User};

const LOCAL_DATABASE: &str = "Local Database";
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

/// What a server name stands for (`AuthenticationFactory::get()`).
enum Server {
    Local,
    /// A configured server of a type ferrowall can't use yet: LDAP, RADIUS, TOTP and the
    /// others come with the System › Access plan.
    Unavailable(String),
    Unknown,
}

fn server(doc: &Document, name: &str) -> Server {
    if name == LOCAL_DATABASE {
        return Server::Local;
    }
    let configured = doc.root.child("system").and_then(|system| {
        system
            .elements()
            .find(|child| {
                child.name == "authserver"
                    && text(child, "name") == name
                    && !text(child, "type").is_empty()
            })
            .map(|authserver: &Element| text(authserver, "type"))
    });
    match configured {
        Some(kind) if kind == "local" => Server::Local,
        Some(kind) => Server::Unavailable(kind),
        None => Server::Unknown,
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

    pub async fn authenticate(
        &self,
        doc: Arc<Document>,
        service: Service,
        user: &str,
        password: &str,
    ) -> Option<User> {
        let mut last_used = None;
        for name in service.servers(&doc) {
            match server(&doc, &name) {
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
                Server::Local => {}
            }
            last_used = Some(LOCAL_CLASS);
            let (checked_doc, checked_user, checked_password) =
                (Arc::clone(&doc), user.to_string(), password.to_string());
            let outcome = self
                .attempt(move || {
                    local::authenticate(&checked_doc, &checked_user, &checked_password)
                })
                .await;
            if let Some(found) = outcome {
                self.audit(
                    Severity::Notice,
                    &format!(
                        "user {user} authenticated successfully for {} [using {} + {LOCAL_CLASS}]",
                        service.name(),
                        service.class()
                    ),
                );
                return Some(found);
            }
            self.audit(
                Severity::Debug,
                &format!(
                    "user {user} failed authentication for {} on {} via {LOCAL_CLASS}",
                    service.name(),
                    service.class()
                ),
            );
        }
        self.audit(
            Severity::Warning,
            &format!(
                "user {user} could not authenticate for {}. [using {} + {}]",
                service.name(),
                service.class(),
                last_used.unwrap_or("-")
            ),
        );
        None
    }
}
