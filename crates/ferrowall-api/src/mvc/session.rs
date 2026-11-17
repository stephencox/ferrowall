//! `Mvc/Session.php` and PHP's file sessions: one private file per session, named by its id,
//! holding what PHP keeps in `$_SESSION` (`Username`, `last_access`, `protocol`, the CSRF
//! token and key).
//!
//! The cookie is `ferrowall_session`, never `PHPSESSID`: cookies are shared by every port of
//! a host, and ferrowall runs beside the PHP GUI, whose session it must not replace.

use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use base64::Engine;
use serde_json::{Map, Value};

pub const COOKIE: &str = "ferrowall_session";
/// The id's length: 32 random bytes in unpadded base64url.
const ID_LENGTH: usize = 43;

/// The sessions in a private directory.
#[derive(Debug, Clone)]
pub struct SessionStore {
    dir: PathBuf,
    /// Held while a session file is put in place or removed, so a save can't bring back a
    /// session a logout has just destroyed.
    placing: Arc<Mutex<()>>,
}

/// One session: its id and its data.
#[derive(Debug, Clone)]
pub struct Session {
    pub id: String,
    pub data: Map<String, Value>,
    /// Made for this request, so its cookie is still to be set.
    pub is_new: bool,
}

impl Session {
    /// `Username`, when signed in.
    pub fn username(&self) -> Option<&str> {
        self.data
            .get("Username")
            .and_then(Value::as_str)
            .filter(|name| !name.is_empty())
    }

    pub fn text(&self, key: &str) -> Option<&str> {
        self.data.get(key).and_then(Value::as_str)
    }

    pub fn number(&self, key: &str) -> Option<i64> {
        self.data.get(key).and_then(Value::as_i64)
    }

    pub fn flag(&self, key: &str) -> bool {
        self.data
            .get(key)
            .is_some_and(|value| value.as_bool().unwrap_or(false))
    }

    pub fn set(&mut self, key: &str, value: impl Into<Value>) {
        self.data.insert(key.to_string(), value.into());
    }

    pub fn remove(&mut self, key: &str) {
        self.data.shift_remove(key);
    }
}

/// Whether `id` could be a session id: exactly its length, in base64url's alphabet. Nothing
/// else ever becomes a file name.
pub fn valid_id(id: &str) -> bool {
    id.len() == ID_LENGTH
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

fn new_id() -> String {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).expect("the system's random source");
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

impl SessionStore {
    pub fn new(dir: impl Into<PathBuf>) -> SessionStore {
        SessionStore {
            dir: dir.into(),
            placing: Arc::new(Mutex::new(())),
        }
    }

    /// `/var/db/ferrowall/sessions`.
    pub fn installed() -> SessionStore {
        SessionStore::new("/var/db/ferrowall/sessions")
    }

    fn path(&self, id: &str) -> Option<PathBuf> {
        valid_id(id).then(|| self.dir.join(id))
    }

    /// The session with this id, if there is one.
    pub fn find(&self, id: &str) -> Option<Session> {
        let text = fs::read_to_string(self.path(id)?).ok()?;
        let data = match serde_json::from_str(&text).ok()? {
            Value::Object(data) => data,
            _ => return None,
        };
        Some(Session {
            id: id.to_string(),
            data,
            is_new: false,
        })
    }

    /// A new, empty session (`session_start()` without a cookie).
    pub fn start(&self) -> Session {
        Session {
            id: new_id(),
            data: Map::new(),
            is_new: true,
        }
    }

    /// Writes the session, readable by its owner only, in a directory only its owner can
    /// enter. Each save writes its own file and renames it into place, so a reader never sees
    /// half of one. A session that existed is written back only while it still does: a
    /// request that loaded it before a logout must not restore it. Like PHP's file sessions,
    /// nothing is synced to disk; a session lost in a crash means signing in again.
    pub fn save(&self, session: &Session) -> io::Result<()> {
        let path = self
            .path(&session.id)
            .ok_or_else(|| io::Error::other("invalid session id"))?;
        fs::create_dir_all(&self.dir)?;
        fs::set_permissions(&self.dir, fs::Permissions::from_mode(0o700))?;
        let mut unique = [0u8; 8];
        getrandom::fill(&mut unique).map_err(|err| io::Error::other(err.to_string()))?;
        let temporary = self.dir.join(format!(
            ".{}.{}.tmp",
            session.id,
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(unique)
        ));
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temporary)?;
        file.write_all(serde_json::to_string(&session.data)?.as_bytes())?;
        drop(file);
        let _placing = self.placing.lock().unwrap_or_else(PoisonError::into_inner);
        if !session.is_new && !path.exists() {
            return fs::remove_file(temporary);
        }
        fs::rename(temporary, path)
    }

    /// `session_destroy()`.
    pub fn destroy(&self, id: &str) {
        if let Some(path) = self.path(id) {
            let _placing = self.placing.lock().unwrap_or_else(PoisonError::into_inner);
            let _ = fs::remove_file(path);
        }
    }

    /// `session_regenerate_id()`: the same data under a new id. The old file is removed,
    /// where PHP leaves it behind.
    pub fn regenerate(&self, session: &mut Session) {
        self.destroy(&session.id);
        session.id = new_id();
        session.is_new = true;
    }

    /// PHP's session garbage collection: files untouched for longer than `max_idle` go.
    pub fn collect_garbage(&self, max_idle: Duration) {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return;
        };
        let now = SystemTime::now();
        for entry in entries.flatten() {
            let idle = entry
                .metadata()
                .and_then(|metadata| metadata.modified())
                .ok()
                .and_then(|modified| now.duration_since(modified).ok());
            if idle.is_some_and(|idle| idle > max_idle) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }
}

/// The session id in a request's `Cookie` header.
pub fn cookie(header: Option<&str>) -> Option<String> {
    header?
        .split(';')
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(name, _)| *name == COOKIE)
        .map(|(_, value)| value.to_string())
}

/// The `Set-Cookie` for a session: `HttpOnly`, `SameSite=Lax`, and `Secure` over TLS, as
/// `session_set_cookie_params()` sets PHP's.
pub fn set_cookie(id: &str, secure: bool) -> String {
    format!(
        "{COOKIE}={id}; Path=/; HttpOnly; SameSite=Lax{}",
        if secure { "; Secure" } else { "" }
    )
}

/// The `Set-Cookie` that expires the session cookie at logout.
pub fn expire_cookie(secure: bool) -> String {
    format!(
        "{COOKIE}=; Path=/; Expires=Thu, 01 Jan 1970 00:00:00 GMT; Max-Age=0; HttpOnly; SameSite=Lax{}",
        if secure { "; Secure" } else { "" }
    )
}
