//! `/conf/config.xml` on disk, opened, locked and saved the way `OPNsense\Core\Config`
//! does it. The PHP GUI, configd and the boot scripts use the same file at the same time,
//! so the locking follows theirs exactly: `flock()` on the file itself, and saves that
//! rewrite it in place. Renaming a new file over it would leave every PHP process that
//! holds the old one reading and locking a file nobody writes any more.

use std::fs::{self, File, OpenOptions, Permissions};
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::php;
use crate::syslog::{self, Facility, Severity};
use crate::{Document, Error};

/// `Config::backupCount()` when `system/backupcount` is not set.
const DEFAULT_BACKUP_COUNT: usize = 100;

#[derive(Debug)]
pub struct Config {
    path: PathBuf,
    file: File,
    locked: bool,
    pub document: Document,
}

/// Who changed the configuration and through which request, as
/// `Config::getRevisionContext()` collects it from the session and the request.
#[derive(Debug, Clone, Default)]
pub struct Revision {
    /// The session user, with `@<remote address>` when the change came over HTTP.
    pub username: String,
    /// The request URI (`REQUEST_URI`), or the script name outside a request.
    pub uri: String,
    /// The session's `xrevision_*` values, without the prefix.
    pub extra: Vec<(String, String)>,
    /// What the caller passes as the description (`ApiMutableModelControllerBase` passes
    /// its audit message); `None` gives `<uri> made changes`.
    pub description: Option<String>,
    /// The API key of a key client, `user_apitoken`, which
    /// `setRevisionContext(['username', 'user_apitoken'])` puts before the description.
    pub api_token: Option<String>,
}

impl Revision {
    /// The description `array_merge()` leaves: the caller's, or `<uri> made changes`.
    fn description(&self) -> String {
        self.description
            .clone()
            .unwrap_or_else(|| format!("{} made changes", self.uri))
    }
}

impl Config {
    /// Opens and reads the file. Unlike `Config::init()`, a broken file is not replaced by
    /// a backup or the factory config: the error is returned. The boot scripts and the PHP
    /// GUI already make that restore, and two programs restoring at once could overwrite
    /// each other's result.
    pub fn open(path: &Path) -> Result<Config, Error> {
        // Config::load() opens read-write when it can, read-only otherwise.
        let file = match OpenOptions::new().read(true).write(true).open(path) {
            Err(err) if err.kind() == ErrorKind::PermissionDenied => File::open(path)?,
            opened => opened?,
        };
        let mut config = Config {
            path: path.to_path_buf(),
            file,
            locked: false,
            document: Document {
                root: crate::Element::new("opnsense"),
            },
        };
        config.document = config.read()?;
        Ok(config)
    }

    /// Takes the exclusive lock and re-reads the file, as `Config::lock()` does.
    ///
    /// `Config::lock()` re-reads through `loadFromStream()`, whose `LOCK_SH` turns its
    /// exclusive lock into a shared one. Here the exclusive lock is kept until `unlock()` or
    /// `save()`, so no other writer can slip in between reading and saving.
    pub fn lock(&mut self) -> Result<(), Error> {
        if !self.locked {
            self.file.lock()?;
            self.locked = true;
            self.document = self.read()?;
        }
        Ok(())
    }

    /// Whether this handle holds the exclusive lock.
    pub fn is_locked(&self) -> bool {
        self.locked
    }

    /// `Config::overwrite()` then `load()`: `xml` written over the file as it is, under the
    /// exclusive lock (kept), and read back; nothing is changed when it doesn't parse.
    pub fn overwrite(&mut self, xml: &str) -> Result<(), Error> {
        let document = Document::parse(xml)?;
        self.lock()?;
        self.file.set_len(0)?;
        self.file.seek(std::io::SeekFrom::Start(0))?;
        self.file.write_all(xml.as_bytes())?;
        self.file.flush()?;
        fs::set_permissions(&self.path, fs::Permissions::from_mode(0o640))?;
        self.document = document;
        Ok(())
    }

    pub fn unlock(&mut self) -> Result<(), Error> {
        self.file.unlock()?;
        self.locked = false;
        Ok(())
    }

    /// `Config::save()`: writes the document with a new revision block in place under an
    /// exclusive lock, keeps a backup of it, and logs the change. Returns the backup file.
    pub fn save(&mut self, revision: &Revision) -> Result<PathBuf, Error> {
        let now = php::microtime();
        update_revision(&mut self.document, revision, now);
        let xml = self.document.to_xml();
        if !self.locked {
            self.file.lock()?;
        }
        let written = self.write_and_backup(&xml, revision, now);
        self.file.unlock()?;
        self.locked = false;
        let backup = written?;
        self.remove_old_backups();
        Ok(backup)
    }

    /// The backups newest first, as `Config::getBackups()` lists them: by file name,
    /// leaving out any stamped in the future.
    pub fn backups(&self) -> Vec<PathBuf> {
        let now = php::microtime();
        let Ok(entries) = fs::read_dir(self.backup_dir()) else {
            return Vec::new();
        };
        let mut backups: Vec<PathBuf> = entries
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| backup_time(path).is_some_and(|time| time <= now))
            .collect();
        backups.sort_by(|a, b| b.cmp(a));
        backups
    }

    fn read(&mut self) -> Result<Document, Error> {
        // Config::loadFromStream(): one try without waiting for the lock, then one that
        // waits, in case the first read caught a save half written.
        let mut text = String::new();
        let mut parsed = Err(Error::Xml("empty file".into()));
        for wait in [false, true] {
            if !self.locked {
                if wait {
                    self.file.lock_shared()?;
                } else {
                    let _ = self.file.try_lock_shared();
                }
            }
            text.clear();
            self.file.seek(SeekFrom::Start(0))?;
            self.file.read_to_string(&mut text)?;
            if !self.locked {
                self.file.unlock()?;
            }
            parsed = Document::parse(text.trim());
            if parsed.is_ok() {
                break;
            }
        }
        parsed.map_err(|_| {
            Error::Xml(if text.trim().is_empty() {
                "empty file".into()
            } else {
                "invalid config xml".into()
            })
        })
    }

    fn write_and_backup(
        &mut self,
        xml: &str,
        revision: &Revision,
        now: f64,
    ) -> Result<PathBuf, Error> {
        self.file.seek(SeekFrom::Start(0))?;
        fs::set_permissions(&self.path, Permissions::from_mode(0o640))?;
        self.file.set_len(0)?;
        self.file.write_all(xml.as_bytes())?;
        self.file.flush()?;
        let backup = self.backup(xml, now)?;
        syslog::log(
            Facility::Auth,
            Severity::Notice,
            "audit",
            &audit_line(revision, &backup),
        );
        // configd's syshook config event starts from this line.
        let event = format!("config-event: new_config {}", backup.display());
        syslog::log(Facility::Local5, Severity::Info, "config", &event);
        Ok(backup)
    }

    /// `Config::backup()`: `backup/config-<microtime>.xml`, mode 0640, in a directory of
    /// mode 0750.
    fn backup(&self, xml: &str, now: f64) -> Result<PathBuf, Error> {
        let dir = self.backup_dir();
        if !dir.exists() {
            fs::create_dir(&dir)?;
            fs::set_permissions(&dir, Permissions::from_mode(0o750))?;
        }
        let stamp = php::float_to_string(now);
        let mut path = dir.join(format!("config-{stamp}.xml"));
        if path.exists() {
            // Two saves within one microsecond: PHP adds hrtime()'s nanoseconds.
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |time| time.subsec_nanos());
            path = dir.join(format!("config-{stamp}_{nanos}.xml"));
        }
        fs::write(&path, xml)?;
        fs::set_permissions(&path, Permissions::from_mode(0o640))?;
        Ok(path)
    }

    /// `Config::cleanupBackups()`. Like PHP's `@unlink()`, a file that can't be removed is
    /// left.
    fn remove_old_backups(&self) {
        let keep = self.backup_count();
        for old in self.backups().into_iter().skip(keep) {
            let _ = fs::remove_file(old);
        }
    }

    /// `Config::backupCount()`: `system/backupcount` read with `intval()`, when it is set
    /// and not negative.
    fn backup_count(&self) -> usize {
        self.document
            .root
            .child("system")
            .and_then(|system| system.child("backupcount"))
            .map(|count| php::intval(&count.text()))
            .and_then(|count| usize::try_from(count).ok())
            .unwrap_or(DEFAULT_BACKUP_COUNT)
    }

    fn backup_dir(&self) -> PathBuf {
        self.path.parent().unwrap_or(Path::new(".")).join("backup")
    }
}

/// `Config::updateRevision()`: the `<revision>` block is emptied and refilled where it is,
/// or added at the end. The order is `getRevisionContext()`'s.
fn update_revision(document: &mut Document, revision: &Revision, now: f64) {
    let block = match document.root.child_mut("revision") {
        Some(block) => {
            block.children.clear();
            block
        }
        None => document.root.append_element("revision"),
    };
    block
        .append_element("username")
        .set_text(&revision.username);
    if let Some(token) = &revision.api_token {
        block.append_element("user_apitoken").set_text(token);
    }
    block
        .append_element("description")
        .set_text(&revision.description());
    for (key, value) in &revision.extra {
        if !matches!(key.as_str(), "username" | "description" | "time") {
            block.append_element(key).set_text(value);
        }
    }
    block.append_element("time").set_text(&format!("{now:.2}"));
}

/// `Config::auditLogChange()`.
fn audit_line(revision: &Revision, backup: &Path) -> String {
    let impersonated = revision
        .extra
        .iter()
        .find(|(key, value)| key == "impersonated_by" && !value.is_empty())
        .map(|(_, value)| format!(" ({value})"))
        .unwrap_or_default();
    format!(
        "user {}{impersonated} changed configuration to {} in {} {}",
        revision.username,
        backup.display(),
        revision.uri,
        revision.description()
    )
}

/// The time in a backup's name, as `getBackups()` reads it with a `(float)` cast: the
/// `_<nanoseconds>` suffix is ignored, and a name that isn't a number counts as 0.
fn backup_time(path: &Path) -> Option<f64> {
    let name = path.file_name()?.to_str()?;
    let stamp = name.strip_prefix("config-")?.strip_suffix(".xml")?;
    let number = stamp.split('_').next().unwrap_or_default();
    Some(number.parse().unwrap_or(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audit_lines_read_like_audit_log_change() {
        let revision = Revision {
            username: "root@10.0.2.2".into(),
            uri: "/api/cron/settings/set".into(),
            extra: vec![("impersonated_by".into(), "admin".into())],
            description: None,
            api_token: None,
        };
        assert_eq!(
            audit_line(&revision, Path::new("/conf/backup/config-1.5.xml")),
            "user root@10.0.2.2 (admin) changed configuration to /conf/backup/config-1.5.xml in /api/cron/settings/set /api/cron/settings/set made changes"
        );
    }

    #[test]
    fn audit_lines_carry_a_description_given_with_the_revision() {
        let revision = Revision {
            username: "root@10.0.2.2".into(),
            uri: "/api/auth/user/add".into(),
            extra: Vec::new(),
            description: Some(r#"user "x" created"#.into()),
            api_token: None,
        };
        assert_eq!(
            audit_line(&revision, Path::new("/conf/backup/config-1.5.xml")),
            r#"user root@10.0.2.2 changed configuration to /conf/backup/config-1.5.xml in /api/auth/user/add user "x" created"#
        );
    }
}
