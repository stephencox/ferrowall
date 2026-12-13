//! `controllers/OPNsense/Core/Api/BackupController.php`: System: Configuration: History.
//! The backups of this firewall (`/conf/backup/config-*.xml`, kept by each save) listed
//! newest first, two of them compared as `/usr/bin/diff -u` prints it (core/diff.rs, the
//! same algorithm), one deleted, one restored as the config (under the config lock), and
//! one downloaded. Only "This Firewall" is a provider: OPNcentral's hosts need its plugin.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;

use ferrowall_model::{Config, Document, Element};
use hyper::{Method, StatusCode};
use serde_json::{json, Value};

use super::diff::unified;
use crate::base::api_mutable_model_controller_base::throw_read_only;
use crate::base::api_mutable_model_controller_base::ModelController;
use crate::mvc::router::{Call, Endpoints, Reply};
use crate::mvc::stream::Streamed;
use crate::php::{htmlspecialchars, urlencode};
use crate::AppState;

type Action = Pin<Box<dyn Future<Output = Reply> + Send>>;

/// The provider PHP names `/conf/backup`, as its `dirname` says.
const THIS: &str = "this";
const DIRNAME: &str = "/conf/backup";

pub fn routes(api: &mut Endpoints) {
    api.route("core", "backup", "providers", |call| {
        Box::pin(providers(call))
    });
    api.route("core", "backup", "backups", |call| Box::pin(backups(call)));
    api.route("core", "backup", "diff", |call| Box::pin(diff(call)));
    api.route("core", "backup", "delete_backup", |call| {
        Box::pin(delete_backup(call))
    });
    api.route("core", "backup", "revert_backup", |call| {
        Box::pin(revert_backup(call))
    });
    api.route("core", "backup", "download", download);
}

fn param(call: &Call, at: usize) -> String {
    call.route.params.get(at).cloned().unwrap_or_default()
}

/// The directory the config's own backups are in (`/conf/backup` beside `/conf/config.xml`).
fn backup_dir(state: &AppState) -> PathBuf {
    state
        .config_path
        .parent()
        .unwrap_or(Path::new("/"))
        .join("backup")
}

/// `glob(<dir>/config-*.xml)`: sorted by name, as glob() returns them.
fn backup_files(state: &AppState) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(backup_dir(state))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("config-") && name.ends_with(".xml"))
        })
        .collect();
    found.sort();
    found
}

fn basename(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// `providersAction()`.
async fn providers(call: Call) -> Reply {
    let description = call.catalog.gettext("This Firewall").to_string();
    Reply::Json(
        StatusCode::OK,
        json!({ "items": { THIS: { "description": description, "dirname": DIRNAME } } }),
    )
}

/// `simplexml_load_file()`, quietly: the backup as a document, or none.
fn load(path: &Path) -> Option<Document> {
    Document::parse(&std::fs::read_to_string(path).ok()?).ok()
}

fn child_text(element: Option<&Element>, name: &str) -> String {
    element
        .and_then(|element| element.child(name))
        .map(Element::text)
        .unwrap_or_default()
}

/// A backup's `<revision>`: its time, description and user.
struct Revision {
    time: String,
    description: String,
    username: String,
}

/// Each backup's revision, none for one that doesn't parse or has none. Parsing is the slow
/// part, so the files are parsed at once, spread over the CPUs; the answers keep their order.
fn revisions(paths: &[PathBuf]) -> Vec<Option<Revision>> {
    let revision = |path: &PathBuf| {
        let doc = load(path)?;
        let revision = doc.root.child("revision")?;
        Some(Revision {
            time: child_text(Some(revision), "time"),
            description: child_text(Some(revision), "description"),
            username: child_text(Some(revision), "username"),
        })
    };
    let workers = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get);
    let share = paths.len().div_ceil(workers).max(1);
    std::thread::scope(|scope| {
        let running: Vec<_> = paths
            .chunks(share)
            .map(|part| scope.spawn(move || part.iter().map(revision).collect::<Vec<_>>()))
            .collect();
        running
            .into_iter()
            .flat_map(|thread| {
                thread
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            })
            .collect()
    })
}

/// `backupsAction($host)`: each backup with a revision, newest first.
async fn backups(call: Call) -> Reply {
    let host = param(&call, 0);
    ModelController::run(call, move |state, _| {
        let mut items: Vec<(f64, Value)> = Vec::new();
        if host == THIS {
            let paths = backup_files(state);
            for (path, revision) in paths.iter().zip(revisions(&paths)) {
                let Some(Revision {
                    time,
                    description,
                    username,
                }) = revision
                else {
                    continue;
                };
                // `(int)` of the time: its leading digits.
                let seconds: i64 = time
                    .trim()
                    .chars()
                    .take_while(char::is_ascii_digit)
                    .collect::<String>()
                    .parse()
                    .unwrap_or(0);
                let iso = jiff::Timestamp::from_second(seconds)
                    .map(|at| {
                        at.to_zoned(state.zone.clone())
                            .strftime("%Y-%m-%dT%H:%M:%S%:z")
                            .to_string()
                    })
                    .unwrap_or_default();
                let size = std::fs::metadata(path).map_or(0, |meta| meta.len());
                items.push((
                    crate::php::number(Some(&json!(time))),
                    json!({
                        "time": time,
                        "time_iso": iso,
                        "description": description,
                        "username": username,
                        "filesize": size,
                        "id": basename(path),
                    }),
                ));
            }
            // "sort newest first": `($item1['time'] < $item2['time']) ? 1 : -1`, which never
            // answers "equal", so backups of the same time stay as zend_sort leaves them.
            crate::base::zend_sort::zend_sort(&mut items, |a, b| {
                if a.0 < b.0 {
                    std::cmp::Ordering::Greater
                } else {
                    std::cmp::Ordering::Less
                }
            });
        }
        Ok(json!({ "items": items.into_iter().map(|(_, item)| item).collect::<Vec<_>>() }))
    })
    .await
}

/// `-u`'s header line for a file: its path and modification time, in the box's zone.
fn header(prefix: &str, path: &Path, zone: &jiff::tz::TimeZone) -> String {
    let modified = std::fs::metadata(path)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|time| jiff::Timestamp::try_from(time).ok())
        .map(|at| {
            at.to_zoned(zone.clone())
                .strftime("%Y-%m-%d %H:%M:%S%.9f %z")
                .to_string()
        })
        .unwrap_or_default();
    format!("{prefix} {}\t{modified}", path.display())
}

/// `/usr/bin/diff -u <old> <new>` as `Shell::shell_safe(..., true)` gives it: the output
/// right-trimmed, then split into lines.
fn diff_lines(old: &Path, new: &Path, zone: &jiff::tz::TimeZone) -> Vec<String> {
    let (Ok(left), Ok(right)) = (std::fs::read(old), std::fs::read(new)) else {
        return Vec::new();
    };
    let hunks = unified(&left, &right);
    if hunks.is_empty() {
        return Vec::new();
    }
    let mut text = format!(
        "{}\n{}\n",
        header("---", old, zone),
        header("+++", new, zone)
    );
    for line in hunks {
        text.push_str(&line);
        text.push('\n');
    }
    let text = text.trim_end_matches([' ', '\t', '\n', '\r', '\0', '\x0B']);
    text.split('\n').map(str::to_string).collect()
}

/// `diffAction($host, $backup1, $backup2)`: the second backup against the first.
async fn diff(call: Call) -> Reply {
    let (host, first, second) = (param(&call, 0), param(&call, 1), param(&call, 2));
    ModelController::run(call, move |state, _| {
        let mut items = Vec::new();
        if host == THIS {
            let (mut newer, mut older) = (None, None);
            for path in backup_files(state) {
                let name = basename(&path);
                if first == name {
                    newer = Some(path);
                } else if second == name {
                    older = Some(path);
                }
            }
            if let (Some(newer), Some(older)) = (newer, older) {
                items = diff_lines(&older, &newer, &state.zone)
                    .iter()
                    .map(|line| htmlspecialchars(line))
                    .collect();
            }
        }
        Ok(json!({ "items": items }))
    })
    .await
}

/// `deleteBackupAction($backup)`.
async fn delete_backup(call: Call) -> Reply {
    let backup = param(&call, 0);
    ModelController::run(call, move |state, call| {
        throw_read_only(state, call)?;
        if call.method != Method::POST {
            return Ok(json!({ "status": "failed" }));
        }
        for path in backup_files(state) {
            if basename(&path) == backup {
                let _ = std::fs::remove_file(&path);
                return Ok(json!({ "status": "deleted" }));
            }
        }
        Ok(json!({ "status": "not_found" }))
    })
    .await
}

/// `revertBackupAction($backup)`: `restoreBackup()` then `save()`, holding the config lock
/// throughout. A backup that doesn't load leaves the config as it was, saved again, as
/// `restoreBackup()` does.
async fn revert_backup(call: Call) -> Reply {
    let backup = param(&call, 0);
    ModelController::run(call, move |state, call| {
        throw_read_only(state, call)?;
        if call.method != Method::POST {
            return Ok(json!({ "status": "failed" }));
        }
        let Some(path) = backup_files(state)
            .into_iter()
            .find(|path| basename(path) == backup)
        else {
            return Ok(json!({ "status": "not_found" }));
        };
        let mut config = Config::open(&state.config_path)?;
        config.lock()?;
        let revision = call.revision(None);
        match load(&path) {
            Some(restored) => config.document = restored,
            None => {
                config.save(&revision)?;
            }
        }
        config.save(&revision)?;
        Ok(json!({ "status": "reverted" }))
    })
    .await
}

/// `downloadAction($host, $backup)`: the newest backup, or the one named, as
/// `config-<hostname>.<domain>-<time>.xml`; nothing when there is none.
fn download(call: Call) -> Action {
    let (host, backup) = (param(&call, 0), param(&call, 1));
    Box::pin(async move {
        let state = std::sync::Arc::clone(&call.state);
        let found = tokio::task::spawn_blocking(move || {
            if host != THIS {
                return None;
            }
            let path = backup_files(&state)
                .into_iter()
                .rev()
                .find(|path| backup.is_empty() || backup == basename(path))?;
            let content = std::fs::read(&path).ok()?;
            let hostname = load(&path)
                .and_then(|doc| {
                    let system = doc.root.child("system")?;
                    system.child("hostname")?;
                    Some(format!(
                        "{}.{}",
                        child_text(Some(system), "hostname"),
                        child_text(Some(system), "domain")
                    ))
                })
                .unwrap_or_default();
            let name = path.to_string_lossy();
            let tail = name.split_once("/config-").map_or("", |(_, tail)| tail);
            Some((urlencode(&format!("config-{hostname}-{tail}")), content))
        })
        .await
        .ok()
        .flatten();
        let Some((filename, content)) = found else {
            return Reply::Text(StatusCode::OK, String::new());
        };
        let (sender, chunks) = tokio::sync::mpsc::channel(1);
        let length = content.len();
        let _ = sender.send(bytes::Bytes::from(content)).await;
        Reply::Stream(Streamed {
            headers: vec![
                ("content-type", "application/octet-stream".into()),
                (
                    "content-disposition",
                    format!("attachment; filename={filename}"),
                ),
                ("content-length", length.to_string()),
                ("pragma", "no-cache".into()),
                ("expires", "0".into()),
            ],
            chunks,
        })
    })
}
