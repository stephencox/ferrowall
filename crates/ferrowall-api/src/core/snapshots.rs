//! `controllers/OPNsense/Core/Api/SnapshotsController.php`: ZFS boot environments through
//! configd's `zfs snapshot` actions (`bectl.py`), each with a note kept beside the config in
//! `snapshots/<uuid>.json`.

use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::PathBuf;

use hyper::{Method, StatusCode};
use serde_json::{json, Map, Value};

use crate::backend::configdp;
use crate::base::search_recordset_base::search_recordset_base;
use crate::mvc::response::htmlspecialchars_quotes;
use crate::mvc::router::{Call, Endpoints, Reply};
use crate::php;

/// writeNote()'s limit on a note, in bytes.
const NOTE_MAX: usize = 8192;

pub fn routes(api: &mut Endpoints) {
    api.route("core", "snapshots", "is_supported", |call| {
        Box::pin(is_supported(call))
    });
    api.route("core", "snapshots", "search", |call| Box::pin(search(call)));
    api.route("core", "snapshots", "get", |call| Box::pin(get(call)));
    api.route("core", "snapshots", "set", |call| Box::pin(set(call)));
    api.route("core", "snapshots", "add", |call| Box::pin(add(call)));
    api.route("core", "snapshots", "del", |call| Box::pin(del(call)));
    api.route("core", "snapshots", "activate", |call| {
        Box::pin(activate(call))
    });
}

fn failed() -> Reply {
    Reply::Json(StatusCode::OK, json!({"status": "failed"}))
}

/// A `UserException` with the page's title, as the API answers one.
fn user_error(call: &Call, message: &str) -> Reply {
    Reply::Error(
        StatusCode::INTERNAL_SERVER_ERROR,
        crate::mvc::response::user_exception(
            call.catalog.gettext(message),
            call.catalog.gettext("Snapshots"),
        ),
    )
}

/// `getPost($name, 'string', $default)`.
fn posted(call: &Call, name: &str) -> Option<String> {
    call.post
        .get(name)
        .map(|value| htmlspecialchars_quotes(&php::string(value)))
}

/// isValidName(): letters, digits, `-`, `_` and `.`, but not `.` or `..`.
fn is_valid_name(name: &str) -> bool {
    name != "."
        && name != ".."
        && !name.is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

/// The controller's state for one request: the environments, listed when first needed.
struct Snapshots<'a> {
    call: &'a Call,
    environments: Vec<Value>,
}

impl<'a> Snapshots<'a> {
    fn new(call: &'a Call) -> Snapshots<'a> {
        Snapshots {
            call,
            environments: Vec::new(),
        }
    }

    async fn configd(&self, event: &str) -> String {
        self.call
            .state
            .configd
            .run_async(event)
            .await
            .unwrap_or_default()
    }

    /// find(): an environment whose `field` equals `value`, listing them again while none
    /// are known.
    async fn find(&mut self, field: &str, value: &str) -> Option<Map<String, Value>> {
        if self.environments.is_empty() {
            let listed: Value =
                serde_json::from_str(self.configd("zfs snapshot list").await.trim())
                    .unwrap_or(Value::Null);
            self.environments = match listed {
                Value::Array(list) => list,
                Value::Object(map) => map.into_iter().map(|(_, record)| record).collect(),
                _ => Vec::new(),
            };
        }
        self.environments.iter().find_map(|record| {
            let found = record.get(field)?;
            php::loose_eq(&php::string(found), value).then(|| record.as_object().cloned())?
        })
    }

    fn notes_dir(&self) -> PathBuf {
        let config = &self.call.state.config_path;
        config
            .parent()
            .map_or_else(|| PathBuf::from("/conf"), PathBuf::from)
            .join("snapshots")
    }

    /// The note file for `uuid`: the first `*.json` whose name before its first `.` is it.
    fn note_file(&self, uuid: &str) -> Option<PathBuf> {
        std::fs::read_dir(self.notes_dir())
            .ok()?
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
            .find(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .and_then(|name| name.split('.').next())
                    == Some(uuid)
            })
    }

    /// writeNote(): only for an environment that exists.
    async fn write_note(&mut self, uuid: &str, note: &str) {
        if self.find("uuid", uuid).await.is_none() {
            return;
        }
        let dir = self.notes_dir();
        let _ = std::fs::DirBuilder::new().mode(0o750).create(&dir);
        let mut cut = note.len().min(NOTE_MAX);
        while !note.is_char_boundary(cut) {
            cut -= 1;
        }
        let payload = format!("{{\"note\":{}}}", php::json_string(&note[..cut]));
        let path = dir.join(format!("{uuid}.json"));
        if std::fs::write(&path, payload).is_ok() {
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o640));
        }
    }

    /// readNote().
    fn read_note(&self, uuid: &str) -> Map<String, Value> {
        self.note_file(uuid)
            .and_then(|path| std::fs::read_to_string(path).ok())
            .and_then(|text| match serde_json::from_str(&text) {
                Ok(Value::Object(note)) => Some(note),
                _ => None,
            })
            .unwrap_or_else(|| Map::from_iter([("note".to_string(), json!(""))]))
    }

    /// dropNote().
    fn drop_note(&self, uuid: &str) {
        if let Some(path) = self.note_file(uuid) {
            let _ = std::fs::remove_file(path);
        }
    }
}

fn param(call: &Call) -> String {
    call.route.params.first().cloned().unwrap_or_default()
}

fn decoded(answer: &str) -> Reply {
    Reply::from_php(serde_json::from_str(answer).ok())
}

/// `isSupportedAction()`.
async fn is_supported(call: Call) -> Reply {
    let snapshots = Snapshots::new(&call);
    let result: Value = serde_json::from_str(&snapshots.configd("zfs snapshot supported").await)
        .unwrap_or(Value::Null);
    let supported = !php::empty(Some(&result))
        && result
            .get("status")
            .map(php::string)
            .is_some_and(|status| php::loose_eq(&status, "OK"));
    Reply::Json(StatusCode::OK, json!({ "supported": supported }))
}

/// `searchAction()`.
async fn search(call: Call) -> Reply {
    let snapshots = Snapshots::new(&call);
    let records: Value =
        serde_json::from_str(&snapshots.configd("zfs snapshot list").await).unwrap_or(json!([]));
    Reply::Json(
        StatusCode::OK,
        search_recordset_base(&call.post, &records, None, None, None),
    )
}

/// `getAction($uuid)`: the environment with its note, or a new one named for now.
async fn get(call: Call) -> Reply {
    let uuid = param(&call);
    let mut snapshots = Snapshots::new(&call);
    if !php::empty(Some(&json!(uuid))) {
        if let Some(found) = snapshots.find("uuid", &uuid).await {
            let mut result = snapshots.read_note(&uuid);
            result.extend(found);
            return Reply::Json(StatusCode::OK, Value::Object(result));
        }
    }
    let now = jiff::Zoned::now().with_time_zone(jiff::tz::TimeZone::system());
    Reply::Json(
        StatusCode::OK,
        json!({"name": now.strftime("%Y%m%d%H%M%S").to_string(), "uuid": "", "note": ""}),
    )
}

/// A failed save with its message on `name`.
fn refused(call: &Call, message: &str) -> Reply {
    Reply::Json(
        StatusCode::OK,
        json!({"status": "failed", "validations": {"name": call.catalog.gettext(message)}}),
    )
}

/// `setAction($uuid)`: the note saved, and the environment renamed when the name changed.
async fn set(call: Call) -> Reply {
    if call.method != Method::POST {
        return failed();
    }
    let Some(name) = posted(&call, "name") else {
        return failed();
    };
    let uuid = param(&call);
    let mut snapshots = Snapshots::new(&call);
    let be = snapshots.find("uuid", &uuid).await;
    let new_be = snapshots.find("name", &name).await;
    let note = posted(&call, "note").unwrap_or_default();
    snapshots.write_note(&uuid, &note).await;
    let be_name = be
        .as_ref()
        .map(|be| php::string(be.get("name").unwrap_or(&Value::Null)));
    match (&be_name, &new_be) {
        (Some(current), _) if php::loose_eq(current, &name) => {
            Reply::Json(StatusCode::OK, json!({"status": "ok"}))
        }
        (Some(current), None) if is_valid_name(&name) => decoded(
            &snapshots
                .configd(&configdp("zfs snapshot rename", &[current, &name]))
                .await,
        ),
        _ if new_be.is_some() => refused(&call, "A snapshot already exists by this name"),
        _ if !is_valid_name(&name) => refused(&call, "Invalid name specified"),
        _ => refused(&call, "Snapshot not found"),
    }
}

/// `addAction()`: a new environment, or a clone of `uuid`'s, with its note.
async fn add(call: Call) -> Reply {
    if call.method != Method::POST {
        return failed();
    }
    let uuid = posted(&call, "uuid").unwrap_or_default();
    let name = posted(&call, "name").unwrap_or_default();
    let mut snapshots = Snapshots::new(&call);
    let mut message = if snapshots.find("name", &name).await.is_some() {
        Some("A snapshot already exists by this name")
    } else if !is_valid_name(&name) {
        Some("Invalid name specified")
    } else {
        None
    };
    let mut results = Reply::Text(StatusCode::OK, String::new());
    if !php::empty(Some(&json!(uuid))) && message.is_none() {
        match snapshots.find("uuid", &uuid).await {
            None => message = Some("Snapshot not found"),
            Some(be) => {
                let from = php::string(be.get("name").unwrap_or(&Value::Null));
                results = decoded(
                    &snapshots
                        .configd(&configdp("zfs snapshot clone", &[&from, &name]))
                        .await,
                );
            }
        }
    } else if message.is_none() {
        // The create action's answer goes back as configd gave it, undecoded.
        results = Reply::Text(
            StatusCode::OK,
            snapshots
                .configd(&configdp("zfs snapshot create", &[&name]))
                .await,
        );
    }
    if let Some(message) = message {
        return refused(&call, message);
    }
    // The list has changed.
    snapshots.environments.clear();
    let created = snapshots.find("name", &name).await;
    if let Some(created) = created {
        let new_uuid = php::string(created.get("uuid").unwrap_or(&Value::Null));
        if !php::empty(Some(&json!(new_uuid))) {
            let note = posted(&call, "note").unwrap_or_default();
            snapshots.write_note(&new_uuid, &note).await;
        }
    }
    results
}

/// `delAction($uuid)`: not the active environment.
async fn del(call: Call) -> Reply {
    if call.method != Method::POST {
        return failed();
    }
    let uuid = param(&call);
    let mut snapshots = Snapshots::new(&call);
    let Some(be) = snapshots.find("uuid", &uuid).await else {
        return user_error(&call, "Snapshot not found");
    };
    if php::string(be.get("active").unwrap_or(&Value::Null)) != "-" {
        return user_error(&call, "Cannot delete active snapshot");
    }
    snapshots.drop_note(&uuid);
    let name = php::string(be.get("name").unwrap_or(&Value::Null));
    decoded(
        &snapshots
            .configd(&configdp("zfs snapshot destroy", &[&name]))
            .await,
    )
}

/// `activateAction($uuid)`.
async fn activate(call: Call) -> Reply {
    if call.method != Method::POST {
        return failed();
    }
    let uuid = param(&call);
    let mut snapshots = Snapshots::new(&call);
    let Some(be) = snapshots.find("uuid", &uuid).await else {
        return user_error(&call, "Snapshot not found");
    };
    let name = php::string(be.get("name").unwrap_or(&Value::Null));
    decoded(
        &snapshots
            .configd(&configdp("zfs snapshot activate", &[&name]))
            .await,
    )
}
