//! System: Configuration: History (`Core\Api\BackupController`): the
//! `config-*.xml` revisions in `<confdir>/backup`, their diff, download,
//! delete and revert.

use axum::http::header;
use axum::response::{IntoResponse, Response};
use opn_model::Document;
use serde_json::{json, Value};

use super::reply;
use crate::areas::Request;
use crate::App;

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    if request.module != "core" || request.controller != "backup" {
        return None;
    }
    let dir = backup_dir(app);
    let post = !request.is_get;
    let value = match request.action {
        "providers" => json!({"items": {"this": {"description": "This Firewall", "dirname": "/conf/backup"}}}),
        "backups" => {
            if request.arg(0) != Some("this") {
                return Some(reply(json!({"items": []})));
            }
            json!({"items": backups(&dir)})
        }
        "diff" => {
            let (Some("this"), Some(first), Some(second)) = (request.arg(0), request.arg(1), request.arg(2)) else {
                return Some(reply(json!({"items": []})));
            };
            let one = find(&dir, first);
            let two = find(&dir, second);
            let items = match (one, two) {
                (Some(one), Some(two)) => diff(&two, &one).into_iter().map(|line| json!(html_escape(&line))).collect(),
                _ => Vec::new(),
            };
            json!({"items": items})
        }
        "delete_backup" | "deleteBackup" => {
            if !post {
                return Some(reply(json!({"status": "failed"})));
            }
            match find(&dir, request.arg(0).unwrap_or("")) {
                Some(path) => {
                    let _ = std::fs::remove_file(path);
                    json!({"status": "deleted"})
                }
                None => json!({"status": "not_found"}),
            }
        }
        "revert_backup" | "revertBackup" => {
            if !post {
                return Some(reply(json!({"status": "failed"})));
            }
            match find(&dir, request.arg(0).unwrap_or("")) {
                Some(path) => match revert(app, &path) {
                    Ok(()) => json!({"status": "reverted"}),
                    Err(message) => json!({"status": "failed", "message": message}),
                },
                None => json!({"status": "not_found"}),
            }
        }
        "download" => {
            if request.arg(0) != Some("this") {
                return Some(reply(Value::Null));
            }
            let wanted = request.arg(1);
            let mut files = list(&dir);
            files.reverse();
            let Some(path) = files.into_iter().find(|path| wanted.is_none_or(|name| file_name(path) == name)) else {
                return Some(reply(Value::Null));
            };
            let bytes = std::fs::read(&path).unwrap_or_default();
            let text = String::from_utf8_lossy(&bytes);
            let hostname = Document::parse(&text)
                .ok()
                .and_then(|document| document.root.child("system").map(|system| format!("{}.{}", child(system, "hostname"), child(system, "domain"))))
                .unwrap_or_default();
            let suffix = file_name(&path).split_once("config-").map(|(_, rest)| rest.to_string()).unwrap_or_default();
            let target = urlencode(&format!("config-{hostname}-{suffix}"));
            let mut response = bytes.into_response();
            let headers = response.headers_mut();
            headers.insert(header::CONTENT_TYPE, "application/octet-stream".parse().expect("static"));
            if let Ok(value) = format!("attachment; filename={target}").parse() {
                headers.insert(header::CONTENT_DISPOSITION, value);
            }
            return Some(response);
        }
        _ => return None,
    };
    Some(reply(value))
}

fn child(element: &opn_model::Element, name: &str) -> String {
    element.child(name).map(|node| node.text()).unwrap_or_default()
}

/// `/conf/backup` next to the live config.
fn backup_dir(app: &App) -> std::path::PathBuf {
    app.inner.config_path.parent().map(|dir| dir.join("backup")).unwrap_or_default()
}

fn file_name(path: &std::path::Path) -> String {
    path.file_name().and_then(|name| name.to_str()).unwrap_or("").to_string()
}

/// `glob(dir . "/config-*.xml")`, sorted like glob.
fn list(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(dir)
        .map(|entries| entries.flatten().map(|entry| entry.path()).filter(|path| {
            let name = file_name(path);
            name.starts_with("config-") && name.ends_with(".xml")
        }).collect())
        .unwrap_or_default();
    files.sort();
    files
}

fn find(dir: &std::path::Path, name: &str) -> Option<std::path::PathBuf> {
    list(dir).into_iter().find(|path| file_name(path) == name)
}

fn backups(dir: &std::path::Path) -> Vec<Value> {
    let mut items: Vec<(f64, Value)> = Vec::new();
    for path in list(dir) {
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        let Ok(document) = Document::parse(&text) else { continue };
        let Some(revision) = document.root.child("revision") else { continue };
        let time = child(revision, "time");
        let seconds: f64 = time.parse().unwrap_or(0.0);
        let size = std::fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0);
        items.push((
            seconds,
            json!({
                "time": time,
                "time_iso": iso8601(seconds as i64),
                "description": child(revision, "description"),
                "username": child(revision, "username"),
                "filesize": size,
                "id": file_name(&path),
            }),
        ));
    }
    // usort($items, fn($a, $b) => ($a['time'] < $b['time']) ? 1 : -1): the
    // comparator never says "equal", so backups saved within the same
    // hundredth of a second land where zend_sort() puts them.
    let less = |a: &Value, b: &Value| {
        let (a, b) = (a["time"].as_str().unwrap_or("").to_string(), b["time"].as_str().unwrap_or("").to_string());
        match (a.trim().parse::<f64>(), b.trim().parse::<f64>()) {
            (Ok(x), Ok(y)) => x < y,
            _ => a < b,
        }
    };
    opn_model::zend_sort(&mut items, &|a, b| less(&a.1, &b.1));
    items.into_iter().map(|(_, item)| item).collect()
}

/// `date('c', $time)` in UTC (the guest's PHP timezone).
fn iso8601(seconds: i64) -> String {
    let days = seconds.div_euclid(86400);
    let rest = seconds.rem_euclid(86400);
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}+00:00", rest / 3600, rest % 3600 / 60, rest % 60)
}

/// `/usr/bin/diff -u old new`, line by line.
fn diff(old: &std::path::Path, new: &std::path::Path) -> Vec<String> {
    std::process::Command::new("diff")
        .arg("-u")
        .arg(old)
        .arg(new)
        .output()
        .ok()
        .map(|out| String::from_utf8_lossy(&out.stdout).lines().map(str::to_string).collect())
        .unwrap_or_default()
}

/// `htmlspecialchars($line, ENT_QUOTES | ENT_HTML401)`.
fn html_escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('"', "&quot;").replace('\'', "&#039;").replace('<', "&lt;").replace('>', "&gt;")
}

fn urlencode(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (byte as char).to_string(),
            b' ' => "+".to_string(),
            other => format!("%{other:02X}"),
        })
        .collect()
}

/// `Config::restoreBackup` + `save()`: the backup becomes the live config.
fn revert(app: &App, path: &std::path::Path) -> Result<(), String> {
    let _guard = app.inner.gate.lock().expect("lock");
    let text = std::fs::read_to_string(path).map_err(|err| err.to_string())?;
    let document = Document::parse(&text).map_err(|err| err.to_string())?;
    crate::store_config(app, &document)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::areas::system::testing::app_with;
    use crate::tests::send;

    #[test]
    fn iso_dates_match_php() {
        assert_eq!(iso8601(1794709165), "2026-11-15T02:19:25+00:00");
    }

    #[tokio::test]
    async fn history_lists_diffs_deletes_and_reverts() {
        let (app, dir) = app_with("<opnsense><system><hostname>live</hostname></system></opnsense>", std::path::PathBuf::from("/nonexistent"));
        let backup = dir.join("backup");
        std::fs::create_dir_all(&backup).unwrap();
        std::fs::write(backup.join("config-1794708895.7447.xml"), "<opnsense><system><hostname>old</hostname><domain>lab</domain></system><revision><time>1794708895.7447</time><description>first</description><username>root</username></revision></opnsense>").unwrap();
        std::fs::write(backup.join("config-1794709165.9046.xml"), "<opnsense><system><hostname>new</hostname><domain>lab</domain></system><revision><time>1794709165.9046</time><description>root@127.0.0.1/api/unbound/settings/set made changes</description><username>root</username></revision></opnsense>").unwrap();
        let listed = send(&app, "GET", "/api/core/backup/backups/this", "").await;
        assert_eq!(listed["items"][0]["id"], "config-1794709165.9046.xml");
        assert_eq!(listed["items"][0]["time_iso"], "2026-11-15T02:19:25+00:00");
        assert_eq!(listed["items"][1]["description"], "first");
        let diffed = send(&app, "GET", "/api/core/backup/diff/this/config-1794709165.9046.xml/config-1794708895.7447.xml", "").await;
        let lines: Vec<String> = diffed["items"].as_array().unwrap().iter().map(|line| line.as_str().unwrap().to_string()).collect();
        assert!(lines.iter().any(|line| line == "-&lt;opnsense&gt;&lt;system&gt;&lt;hostname&gt;old&lt;/hostname&gt;&lt;domain&gt;lab&lt;/domain&gt;&lt;/system&gt;&lt;revision&gt;&lt;time&gt;1794708895.7447&lt;/time&gt;&lt;description&gt;first&lt;/description&gt;&lt;username&gt;root&lt;/username&gt;&lt;/revision&gt;&lt;/opnsense&gt;"), "{lines:?}");
        assert_eq!(send(&app, "GET", "/api/core/backup/revert_backup/config-1794708895.7447.xml", "").await["status"], "failed");
        assert_eq!(send(&app, "POST", "/api/core/backup/revert_backup/config-1794708895.7447.xml", "{}").await["status"], "reverted");
        assert!(std::fs::read_to_string(dir.join("config.xml")).unwrap().contains("<hostname>old</hostname>"));
        assert_eq!(send(&app, "POST", "/api/core/backup/delete_backup/config-nope.xml", "{}").await["status"], "not_found");
        assert_eq!(send(&app, "POST", "/api/core/backup/delete_backup/config-1794708895.7447.xml", "{}").await["status"], "deleted");
        let _ = std::fs::remove_dir_all(dir);
    }
}
