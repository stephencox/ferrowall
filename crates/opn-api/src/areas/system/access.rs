//! System: Access. `Auth\Api\UserController`, `GroupController` and
//! `PrivController` (Users, Groups, Privileges).

use std::io::{Read, Write};
use std::process::{Command, Stdio};

use axum::response::Response;
use opn_model::Document;
use serde_json::{json, Map, Value};

use super::model::{self, Op};
use super::{attachment, configd_text, configdp, reply, search_recordset, value_text};
use crate::areas::Request;
use crate::App;

const USERS: &str = "OPNsense/Auth/User.xml";
const GROUPS: &str = "OPNsense/Auth/Group.xml";

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    if request.module != "auth" {
        return None;
    }
    let uuid = request.arg(0).unwrap_or("");
    let empty = json!({});
    let body = request.body.unwrap_or(&empty);
    let post = !request.is_get;
    let value = match (request.controller, request.action) {
        ("user", "search") => user_search(app, request),
        ("user", "get") => {
            let mut result = user_get(app, request.arg(0));
            // JsonKeyValueStoreField: options from `system list shells` / `system list locales`.
            for (field, event, blank) in [("shell", "system list shells", "Default (none for all but root)"), ("language", "system list locales", "Default")] {
                let options = super::configd_json(app, event).await;
                if let (Some(Value::Object(options)), Some(user)) = (options, result.get_mut("user").and_then(Value::as_object_mut)) {
                    let stored = user.get(field).map(value_text).unwrap_or_default();
                    let mut map = Map::new();
                    map.insert(String::new(), json!({"value": blank, "selected": if stored.is_empty() { 1 } else { 0 }}));
                    // JsonKeyValueStoreField without SortByValue: ksort().
                    let mut options: Vec<(String, Value)> = options.into_iter().collect();
                    options.sort_by(|left, right| left.0.cmp(&right.0));
                    for (key, label) in options {
                        map.insert(key.clone(), json!({"value": value_text(&label), "selected": if key == stored { 1 } else { 0 }}));
                    }
                    user.insert(field.into(), Value::Object(map));
                }
            }
            result
        }
        ("user", "add") if post => {
            let name = body.get("user").and_then(|user| user.get("name")).map(value_text).unwrap_or_default();
            let result = user_write(app, None, body);
            if result["result"] != "failed" && !name.is_empty() {
                configd_text(app, &configdp("auth sync user", &[&name])).await;
            }
            result
        }
        ("user", "set") if post => {
            let name = body.get("user").and_then(|user| user.get("name")).map(value_text).unwrap_or_default();
            let result = user_write(app, Some(uuid), body);
            if result["result"] != "failed" && !name.is_empty() {
                configd_text(app, &configdp("auth sync user", &[&name])).await;
            }
            result
        }
        ("user", "del") => {
            if !post {
                json!({"result": "failed"})
            } else {
                let found = crate::load_config(app).ok().and_then(|document| user_by_uuid(&document, uuid));
                match found {
                    Some((name, scope)) if scope == "system" => super::user_exception(&format!("Not allowed to delete system user {name}"), "Usermanager"),
                    Some((name, _)) if crate::session_user().as_deref() == Some(name.as_str()) => super::user_exception(&format!("Not allowed to remove logged in user {name}"), "Usermanager"),
                    found => {
                        let result = model::mutate(app, USERS, "user", "", Op::Del(uuid));
                        if let Some((name, _)) = found {
                            configd_text(app, &configdp("auth sync user", &[&name])).await;
                        }
                        result
                    }
                }
            }
        }
        ("user", "search_api_key") => {
            let rows = crate::load_config(app).map(|document| api_keys(&document)).unwrap_or_default();
            search_recordset(request, rows, None, None)
        }
        ("user", "add_api_key") => {
            if post { add_api_key(app, uuid) } else { json!({"result": "failed"}) }
        }
        ("user", "del_api_key") => {
            if post { del_api_key(app, uuid) } else { json!({"result": "failed"}) }
        }
        ("user", "new_otp_seed" | "newOtpSeed") => {
            let seed = base32(&random_bytes(20));
            let host = crate::load_config(app).map(|document| hostname(&document)).unwrap_or_default();
            json!({"seed": seed, "otp_uri_template": otp_uri("|USER|", &host, &seed)})
        }
        ("user", "upload") => {
            if post && body.get("payload").is_some() {
                upload(app, &body["payload"])
            } else {
                json!({"status": "failed"})
            }
        }
        ("user", "download") => {
            if !request.is_get {
                return Some(reply(Value::Null));
            }
            let csv = crate::load_config(app).map(|document| users_csv(&document)).unwrap_or_default();
            return Some(attachment("text/csv", None, csv));
        }
        ("group", "search") => model::search(app, request, GROUPS, "group", None, None, None),
        ("group", "get") => model::get_item(app, GROUPS, "group", "group", request.arg(0)),
        ("group", action @ ("add" | "set")) if post => {
            let name = body.get("group").and_then(|group| group.get("name")).map(value_text).unwrap_or_default();
            let mut owned = body.clone();
            if action == "add" && owned.get("group").and_then(|group| group.get("gid")).map(value_text).unwrap_or_default().is_empty() {
                // GidField: the first free id from 2000 on a new group.
                if let (Ok(document), Some(group)) = (crate::load_config(app), owned.get_mut("group").and_then(Value::as_object_mut)) {
                    group.insert("gid".into(), json!(next_id(&document, "group", "gid")));
                }
            }
            let op = if action == "add" { Op::Add(&owned) } else { Op::Set(uuid, &owned) };
            let result = model::mutate(app, GROUPS, "group", "group", op);
            if result["result"] != "failed" && (action == "add" || !name.is_empty()) {
                configd_text(app, &configdp("auth sync group", &[&name])).await;
            }
            result
        }
        ("group", "del") => {
            if !post {
                json!({"result": "failed"})
            } else {
                let document = crate::load_config(app).ok();
                let mut names = Vec::new();
                for id in uuid.split(',').filter(|id| !id.is_empty()) {
                    let Some(group) = document.as_ref().and_then(|document| group_by_uuid(document, id)) else { continue };
                    if group.1 == "system" {
                        return Some(reply(super::user_exception(&format!("Not allowed to delete system group {}", group.0), "")));
                    }
                    names.push(group.0);
                }
                let result = model::mutate(app, GROUPS, "group", "", Op::Del(uuid));
                for name in names {
                    configd_text(app, &configdp("auth sync group", &[&name])).await;
                }
                result
            }
        }
        ("priv", "search") => {
            let rows = crate::load_config(app).map(|document| priv_rows(&document)).unwrap_or_default();
            search_recordset(request, rows, None, None)
        }
        ("priv", "get_item" | "getItem") => priv_get(app, uuid),
        ("priv", "get") if request.args.is_empty() => {
            // getAction: the relation options with nothing selected.
            let mut whole = priv_get(app, "");
            if let Some(map) = whole.get_mut("priv").and_then(Value::as_object_mut) {
                map.shift_remove("id");
            }
            whole
        }
        ("priv", "set_item" | "setItem") if post => priv_set(app, uuid, body),
        _ => return None,
    };
    Some(reply(value))
}

fn system(document: &Document) -> Option<&opn_model::Element> {
    document.root.child("system")
}

fn text(element: &opn_model::Element, name: &str) -> String {
    element.child(name).map(|node| node.text()).unwrap_or_default()
}

fn next_id(document: &Document, tag: &str, field: &str) -> String {
    let used: Vec<i64> = system(document).map(|system| system.children_named(tag).filter_map(|item| text(item, field).parse().ok()).collect()).unwrap_or_default();
    (2000..).find(|id| !used.contains(id)).unwrap_or(2000).to_string()
}

/// The `index`-th `name` child, mutable.
fn nth_mut<'a>(parent: &'a mut opn_model::Element, name: &str, index: usize) -> Option<&'a mut opn_model::Element> {
    let mut seen = 0;
    parent.child_where_mut(name, |_| {
        let hit = seen == index;
        seen += 1;
        hit
    })
}

fn hostname(document: &Document) -> String {
    system(document).map(|system| format!("{}.{}", text(system, "hostname"), text(system, "domain"))).unwrap_or_default()
}

fn otp_uri(user: &str, host: &str, seed: &str) -> String {
    format!("otpauth://totp/{user}@{host}?secret={seed}&issuer=OPNsense&image=https://docs.opnsense.org/_static/favicon.png")
}

fn user_by_uuid(document: &Document, uuid: &str) -> Option<(String, String)> {
    system(document)?.children_named("user").find(|user| user.attr("uuid") == Some(uuid)).map(|user| (text(user, "name"), text(user, "scope")))
}

fn group_by_uuid(document: &Document, uuid: &str) -> Option<(String, String)> {
    system(document)?.children_named("group").find(|group| group.attr("uuid") == Some(uuid)).map(|group| (text(group, "name"), text(group, "scope")))
}

/// gid -> name, and uid -> [gid] from `<group><member>` (`GroupMembershipField`).
/// gid -> group name, and uid -> its gids.
type Memberships = (Vec<(String, String)>, Vec<(String, Vec<String>)>);

fn memberships(document: &Document) -> Memberships {
    let mut groups = Vec::new();
    let mut members: Vec<(String, Vec<String>)> = Vec::new();
    if let Some(system) = system(document) {
        for group in system.children_named("group") {
            let gid = text(group, "gid");
            groups.push((gid.clone(), text(group, "name")));
            for member in group.children_named("member") {
                for uid in member.text().split(',').filter(|uid| !uid.is_empty()) {
                    match members.iter_mut().find(|(existing, _)| existing == uid) {
                        Some(found) => found.1.push(gid.clone()),
                        None => members.push((uid.to_string(), vec![gid.clone()])),
                    }
                }
            }
        }
    }
    (groups, members)
}

/// `User::getUserPrivs($username)`: own privileges plus those of its groups.
fn user_privs(document: &Document, name: &str) -> Vec<String> {
    let Some(system) = system(document) else { return Vec::new() };
    let Some(user) = system.children_named("user").find(|user| text(user, "name") == name) else { return Vec::new() };
    let mut privs: Vec<String> = user.children_named("priv").flat_map(|node| node.text().split(',').map(str::to_string).collect::<Vec<_>>()).filter(|p| !p.is_empty()).collect();
    let uid = text(user, "uid");
    let (_, members) = memberships(document);
    let gids = members.iter().find(|(id, _)| *id == uid).map(|(_, gids)| gids.clone()).unwrap_or_default();
    for group in system.children_named("group") {
        if gids.contains(&text(group, "gid")) {
            for node in group.children_named("priv") {
                for name in node.text().split(',').filter(|p| !p.is_empty()) {
                    if !privs.iter().any(|existing| existing == name) {
                        privs.push(name.to_string());
                    }
                }
            }
        }
    }
    privs
}

fn user_search(app: &App, request: &Request<'_>) -> Value {
    let Ok(document) = crate::load_config(app) else { return json!({"rows": [], "total": 0, "rowCount": 0, "current": 1}) };
    let (groups, members) = memberships(&document);
    let adjust = |row: &mut Map<String, Value>| {
        let uid = row.get("uid").map(value_text).unwrap_or_default();
        let gids = members.iter().find(|(id, _)| *id == uid).map(|(_, gids)| gids.clone()).unwrap_or_default();
        let names: Vec<String> = gids.iter().map(|gid| groups.iter().find(|(id, _)| id == gid).map(|(_, name)| name.clone()).unwrap_or_else(|| gid.clone())).collect();
        row.insert("group_memberships".into(), json!(gids.join(",")));
        if !names.is_empty() && names.join(", ") != gids.join(",") {
            // UIModelGrid puts a field's description right after its value.
            let at = row.keys().position(|key| key == "group_memberships").map_or(row.len(), |index| index + 1);
            row.shift_insert(at, "%group_memberships".into(), json!(names.join(", ")));
        }
        let name = row.get("name").map(value_text).unwrap_or_default();
        // searchBase() lists the stored password hash (UIModelGrid reads the raw
        // value; only getNodes() blanks an UpdateOnlyTextField), with an empty description.
        let hash = system(&document).and_then(|system| system.children_named("user").find(|user| text(user, "name") == name)).map(|user| text(user, "password")).unwrap_or_default();
        if row.contains_key("password") {
            row.insert("password".into(), json!(hash));
            let at = row.keys().position(|key| key == "password").map_or(row.len(), |index| index + 1);
            row.shift_insert(at, "%password".into(), json!(""));
        }
        let admin = user_privs(&document, &name).iter().any(|p| p == "page-all");
        row.insert("is_admin".into(), json!(if admin { "1" } else { "0" }));
        let shell = row.get("shell").map(value_text).unwrap_or_default();
        row.insert("shell_warning".into(), json!(if shell.starts_with('/') && !admin { "1" } else { "0" }));
    };
    model::search(app, request, USERS, "user", None, None, Some(&adjust))
}

fn user_get(app: &App, uuid: Option<&str>) -> Value {
    let mut result = model::get_item(app, USERS, "user", "user", uuid);
    let Ok(document) = crate::load_config(app) else { return result };
    let (groups, members) = memberships(&document);
    let Some(user) = result.get_mut("user").and_then(Value::as_object_mut) else { return result };
    let uid = user.get("uid").map(value_text).unwrap_or_default();
    let gids = members.iter().find(|(id, _)| *id == uid).map(|(_, gids)| gids.clone()).unwrap_or_default();
    let options: Map<String, Value> = groups.iter().map(|(gid, name)| (gid.clone(), json!({"value": name, "selected": if gids.contains(gid) { 1 } else { 0 }}))).collect();
    user.insert("group_memberships".into(), if options.is_empty() { json!([]) } else { Value::Object(options) });
    let privileges = acl_privs();
    let stored: Vec<String> = match user.get("priv") {
        Some(Value::String(text)) => text.split(',').filter(|p| !p.is_empty()).map(str::to_string).collect(),
        Some(Value::Object(map)) => map.iter().filter(|(_, item)| item["selected"] == 1).map(|(key, _)| key.clone()).collect(),
        _ => Vec::new(),
    };
    let privs: Map<String, Value> = privileges.iter().map(|(id, name, _)| (id.clone(), json!({"value": name, "selected": if stored.contains(id) { 1 } else { 0 }}))).collect();
    user.insert("priv".into(), Value::Object(privs));
    let seed = user.get("otp_seed").map(value_text).unwrap_or_default();
    let name = user.get("name").map(value_text).unwrap_or_default();
    user.insert("otp_uri".into(), json!(if seed.is_empty() { String::new() } else { otp_uri(&name, &hostname(&document), &seed) }));
    user.insert("certs".into(), json!([]));
    result
}

/// `setBaseHook`: move the user in or out of groups (checking that the
/// signed-in user keeps access to the user manager), hash a new or scrambled
/// password, then save.
fn user_write(app: &App, uuid: Option<&str>, body: &Value) -> Value {
    let mut body = body.clone();
    let Some(user) = body.get_mut("user").and_then(Value::as_object_mut) else {
        return json!({"result": "failed"});
    };
    let wanted: Vec<String> = user.get("group_memberships").map(value_text).unwrap_or_default().split(',').filter(|gid| !gid.is_empty()).map(str::to_string).collect();
    user.shift_remove("group_memberships");
    let Ok(document) = crate::load_config(app) else { return json!({"result": "failed"}) };
    if uuid.is_none() && user.get("uid").map(value_text).unwrap_or_default().is_empty() {
        // UidField: the first free id from 2000 on a new user.
        user.insert("uid".into(), json!(next_id(&document, "user", "uid")));
    }
    let uid = match uuid {
        Some(uuid) => system(&document).and_then(|system| system.children_named("user").find(|item| item.attr("uuid") == Some(uuid))).map(|item| text(item, "uid")).unwrap_or_default(),
        None => user.get("uid").map(value_text).unwrap_or_default(),
    };
    let mut preview = document.clone();
    apply_memberships(&mut preview, &uid, &wanted);
    if let Some(exception) = lockout(&preview) {
        return exception;
    }
    if let Err(exception) = hash_user_password(&document, user) {
        return exception;
    }
    let result = match uuid {
        Some(uuid) => model::mutate(app, USERS, "user", "user", Op::Set(uuid, &body)),
        None => model::mutate(app, USERS, "user", "user", Op::Add(&body)),
    };
    if result["result"] != "saved" {
        return result;
    }
    let target = uuid.map(str::to_string).or_else(|| result.get("uuid").map(value_text)).unwrap_or_default();
    sync_memberships(app, &target, &wanted);
    result
}

/// The password half of `setBaseHook`: a scrambled (random) or newly typed
/// password is replaced by its hash and `pwd_changed_at` is stamped.
fn hash_user_password(document: &Document, user: &mut Map<String, Value>) -> Result<(), Value> {
    let scrambled = user.get("scrambled_password").map(value_text).is_some_and(|value| !value.is_empty() && value != "0");
    let password = user.get("password").map(value_text).unwrap_or_default();
    if !scrambled && password.is_empty() {
        return Ok(());
    }
    let clear = if scrambled { random_password() } else { password };
    let compliance = system(document).and_then(|system| system.child("webgui")).map(|webgui| !text(webgui, "enable_password_policy_constraints").is_empty() && !text(webgui, "password_policy_compliance").is_empty()).unwrap_or(false);
    match password_hash(&clear, compliance) {
        Some(hash) if hash.starts_with('$') => {
            user.insert("password".into(), json!(hash));
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
            user.insert("pwd_changed_at".into(), json!(format!("{now:.4}")));
            Ok(())
        }
        _ => {
            let name = user.get("name").map(value_text).unwrap_or_default();
            Err(super::user_exception(&format!("Failed to hash password for user {name}"), ""))
        }
    }
}

/// `if (!(new ACL())->isPageAccessible($this->getUserName(), '/api/auth/user'))`
/// on the config with the new group memberships: the signed-in user may not
/// take away its own access to the user manager. Without a session (a local
/// run without `--enforce`) there is no user to lock out.
fn lockout(document: &Document) -> Option<Value> {
    let username = crate::session_user()?;
    if page_accessible(document, &username, "/api/auth/user") {
        return None;
    }
    Some(super::user_exception(&format!("User {username} can not lock itself out"), "Usermanager"))
}

/// `ACL::isPageAccessible`: the user's and its groups' privilege patterns,
/// then the always-allowed logout and menu. Group source networks are not
/// checked: the request's client address is not available to the areas.
pub(super) fn page_accessible(document: &Document, username: &str, url: &str) -> bool {
    let known = system(document).is_some_and(|system| system.children_named("user").any(|user| text(user, "name") == username));
    let mut masks: Vec<String> = if known { super::authservers::user_url_masks(document, username).into_iter().map(|(mask, _)| mask).collect() } else { Vec::new() };
    masks.push("index.php?logout".into());
    masks.push("api/core/menu/*".into());
    masks.iter().any(|mask| url_match(url, mask))
}

/// `ACL::urlMatch`: `*` is a wildcard, a trailing `/*`, `&*` or `?*` also
/// matches the bare prefix, and the pattern is anchored after a leading `/`.
pub(super) fn url_match(url: &str, mask: &str) -> bool {
    let url = url.split('#').next().unwrap_or("");
    let Some(url) = url.strip_prefix('/') else { return false };
    if let Some(base) = mask.strip_suffix('*').and_then(|prefix| prefix.strip_suffix(['/', '&', '?'])) {
        if wildcard_match(url, base) {
            return true;
        }
    }
    wildcard_match(url, mask)
}

fn wildcard_match(text: &str, pattern: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.len() == 1 {
        return text == pattern;
    }
    let Some(mut rest) = text.strip_prefix(parts[0]) else { return false };
    let last = parts[parts.len() - 1];
    for part in &parts[1..parts.len() - 1] {
        match rest.find(part) {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    rest.len() >= last.len() && rest.ends_with(last)
}

/// Add or drop `uid` in each `<group><member>` list so that exactly the
/// groups in `gids` hold it. Returns whether anything changed.
fn apply_memberships(document: &mut Document, uid: &str, gids: &[String]) -> bool {
    if uid.is_empty() {
        return false;
    }
    let mut changes: Vec<(usize, Vec<String>)> = Vec::new();
    if let Some(system) = system(document) {
        for (index, group) in system.children_named("group").enumerate() {
            let gid = text(group, "gid");
            let mut members: Vec<String> = group.children_named("member").flat_map(|member| member.text().split(',').map(str::to_string).collect::<Vec<_>>()).filter(|m| !m.is_empty()).collect();
            let present = members.iter().any(|member| member == uid);
            let want = gids.contains(&gid);
            if present == want {
                continue;
            }
            if want {
                members.push(uid.to_string());
            } else {
                members.retain(|member| member != uid);
            }
            changes.push((index, members));
        }
    }
    let changed = !changes.is_empty();
    let system = document.root.child_mut("system");
    for (index, members) in changes {
        let Some(group) = nth_mut(system, "group", index) else { continue };
        group.retain_elements(|element| element.name != "member");
        if !members.is_empty() {
            group.append_element("member").set_text(&members.join(","));
        }
    }
    changed
}

/// Add or drop the user's uid in each `<group><member>` list.
fn sync_memberships(app: &App, uuid: &str, gids: &[String]) {
    let _guard = app.inner.gate.lock().expect("lock");
    let Ok(mut document) = crate::load_config(app) else { return };
    let Some(uid) = system(&document).and_then(|system| system.children_named("user").find(|user| user.attr("uuid") == Some(uuid))).map(|user| text(user, "uid")) else { return };
    if apply_memberships(&mut document, &uid, gids) {
        let _ = crate::store_config(app, &document);
    }
}

/// `fgetcsv($stream, null, $separator, '"', '\\')` over the whole payload:
/// quoted fields may span lines, `""` is a quote, `\` keeps the next quote.
fn parse_csv(payload: &str, separator: char) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut in_quotes = false;
    let mut chars = payload.chars().peekable();
    let mut any = false;
    while let Some(ch) = chars.next() {
        any = true;
        if in_quotes {
            match ch {
                '\\' => {
                    field.push(ch);
                    if let Some(next) = chars.next() {
                        field.push(next);
                    }
                }
                '"' if chars.peek() == Some(&'"') => {
                    chars.next();
                    field.push('"');
                }
                '"' => in_quotes = false,
                _ => field.push(ch),
            }
            continue;
        }
        match ch {
            '"' if field.trim().is_empty() && !quoted => {
                field.clear();
                quoted = true;
                in_quotes = true;
            }
            c if c == separator => {
                row.push(std::mem::take(&mut field));
                quoted = false;
            }
            '\r' if chars.peek() == Some(&'\n') => {}
            '\n' | '\r' => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
                quoted = false;
                any = false;
            }
            _ => field.push(ch),
        }
    }
    if any {
        row.push(field);
        rows.push(row);
    }
    rows
}

/// `uploadAction`: `importCsv('user', $payload, ['name'], ...)`. Rows match
/// existing users by name (or `@uuid`); the ignored export fields are
/// dropped, a new user without a password gets a scrambled one, and every
/// row runs `setBaseHook` (groups, lock-out check, password hash). Rows that
/// fail validation are skipped and reported with their sequence number; the
/// rest is saved. Imports do not send `auth sync user`, as in PHP.
fn upload(app: &App, payload: &Value) -> Value {
    let payload = value_text(payload);
    let comma = payload.find(',').unwrap_or(9999);
    let semicolon = payload.find(';').unwrap_or(9999);
    let separator = if comma < semicolon { ',' } else { ';' };
    let mut lines = parse_csv(&payload, separator).into_iter();
    let heading = lines.next().unwrap_or_default();
    let records: Vec<Vec<(String, String)>> = lines
        .filter(|line| !(line.len() == 1 && line[0].is_empty()))
        .map(|line| line.into_iter().enumerate().filter_map(|(index, content)| heading.get(index).map(|name| (name.clone(), content))).collect())
        .collect();
    let model = match crate::load_feature(USERS) {
        Ok(model) => model,
        Err(message) => return json!({"status": "failed", "errorMessage": message}),
    };
    let fields: Vec<String> = model.item_schema("user").map(|schema| schema.iter().map(|node| node.name.clone()).collect()).unwrap_or_default();
    let Ok(document) = crate::load_config(app) else { return json!({"status": "failed"}) };
    let mut current: Vec<(String, Option<String>)> = Vec::new();
    for user in system(&document).map(|system| system.children_named("user").collect::<Vec<_>>()).unwrap_or_default() {
        let name = text(user, "name");
        let uuid = user.attr("uuid").unwrap_or("").to_string();
        match current.iter_mut().find(|(key, _)| *key == name) {
            Some(found) => found.1 = None,
            None => current.push((name, Some(uuid))),
        }
    }
    let uuid_ok = |uuid: &str| {
        let parts: Vec<&str> = uuid.split('-').collect();
        let hex = |part: &str, len: usize| part.len() == len && part.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'));
        parts.len() == 5 && hex(parts[0], 8) && hex(parts[1], 4) && hex(parts[2], 4) && parts[2].starts_with('4') && hex(parts[3], 4) && parts[3].starts_with(['8', '9', 'a', 'b']) && hex(parts[4], 12)
    };
    let mut validations: Vec<Value> = Vec::new();
    let (mut inserted, mut updated) = (0, 0);
    let mut uuids = Map::new();
    let mut planned: Vec<(usize, String, Value, Vec<String>)> = Vec::new();
    let mut preview = document.clone();
    for (index, record) in records.iter().enumerate() {
        let get = |key: &str| record.iter().find(|(name, _)| name == key).map(|(_, value)| value.clone());
        let given = get("@uuid").unwrap_or_default();
        if !given.is_empty() && !uuid_ok(&given) {
            validations.push(json!({"sequence": index, "field": "@uuid", "message": format!("Invalid UUID offered ({given})")}));
            continue;
        }
        let record: Vec<&(String, String)> = record.iter().filter(|(name, _)| !USER_EXPORT_IGNORE.contains(&name.as_str())).collect();
        let key = record.iter().find(|(name, _)| name == "name").map(|(_, value)| value.clone()).unwrap_or_default();
        let existing = match current.iter().find(|(name, _)| *name == key) {
            Some((_, None)) => {
                validations.push(json!({"sequence": index, "message": "Duplicate key entry found"}));
                continue;
            }
            Some((_, Some(uuid))) => Some(uuid.clone()),
            None => None,
        };
        let target = match &existing {
            Some(uuid) => {
                updated += 1;
                uuid.clone()
            }
            None => {
                inserted += 1;
                if given.is_empty() { model.new_item("user").map(|(uuid, _)| uuid).unwrap_or_default() } else { given.clone() }
            }
        };
        uuids.insert(target.clone(), json!(index));
        let mut user = Map::new();
        for (name, content) in &record {
            if fields.iter().any(|field| field == name) {
                user.insert(name.clone(), json!(content));
            }
        }
        if existing.is_none() && !user.contains_key("password") {
            user.insert("scrambled_password".into(), json!("1"));
        }
        let wanted: Vec<String> = user.get("group_memberships").map(value_text).unwrap_or_default().split(',').filter(|gid| !gid.is_empty()).map(str::to_string).collect();
        user.shift_remove("group_memberships");
        let uid = match &existing {
            Some(uuid) => system(&preview).and_then(|system| system.children_named("user").find(|item| item.attr("uuid") == Some(uuid.as_str()))).map(|item| text(item, "uid")).unwrap_or_default(),
            None => {
                let used: Vec<String> = planned.iter().filter_map(|(_, _, body, _)| body["user"].get("uid").map(value_text)).collect();
                let uid = (2000..).map(|id: i64| id.to_string()).find(|id| !used.contains(id) && next_id_free(&preview, id)).unwrap_or_else(|| "2000".into());
                user.insert("uid".into(), json!(uid));
                uid
            }
        };
        apply_memberships(&mut preview, &uid, &wanted);
        if let Some(exception) = lockout(&preview) {
            return exception;
        }
        if let Err(exception) = hash_user_password(&document, &mut user) {
            return exception;
        }
        planned.push((index, target, json!({"user": user}), wanted));
    }
    // Apply every planned row on one view; a row that fails validation is skipped.
    let mut saved: Vec<(String, Vec<String>)> = Vec::new();
    {
        let _guard = app.inner.gate.lock().expect("lock");
        let mut loaded = match model::Loaded::open(app, USERS) {
            Ok(loaded) => loaded,
            Err(message) => return json!({"status": "failed", "errorMessage": message}),
        };
        let api = crate::grid::ArrayApi { items: "user", key: "user" };
        for (index, target, body, wanted) in &planned {
            let result = api.set(&loaded.model, &mut loaded.view, target, body);
            if result["result"] == "saved" {
                saved.push((target.clone(), wanted.clone()));
                continue;
            }
            for (field, message) in result["validations"].as_object().cloned().unwrap_or_default() {
                let messages = match message {
                    Value::Array(items) => items.iter().map(value_text).collect::<Vec<_>>(),
                    other => vec![value_text(&other)],
                };
                let name = field.rsplit('.').next().unwrap_or("").to_string();
                for message in messages {
                    validations.push(json!({"sequence": index, "message": message, "field": name}));
                }
            }
            if result["validations"].as_object().is_none_or(Map::is_empty) {
                validations.push(json!({"sequence": index, "message": result["errorMessage"].as_str().unwrap_or("failed"), "field": ""}));
            }
        }
        if !saved.is_empty() {
            if let Err(message) = loaded.commit(app) {
                return json!({"status": "failed", "errorMessage": message});
            }
        }
    }
    for (uuid, wanted) in &saved {
        sync_memberships(app, uuid, wanted);
    }
    json!({
        "validations": validations,
        "inserted": inserted,
        "updated": updated,
        "uuids": if uuids.is_empty() { json!([]) } else { Value::Object(uuids) },
        "fieldnames": heading,
    })
}

const USER_EXPORT_IGNORE: [&str; 8] = ["uid", "comments", "password", "authorizedkeys", "otp_seed", "scope", "scrambled_password", "dashboard"];

fn next_id_free(document: &Document, id: &str) -> bool {
    system(document).is_none_or(|system| !system.children_named("user").any(|user| text(user, "uid") == id))
}

/// `User::generatePasswordHash`: bcrypt cost 11, or SHA-512 crypt under the compliance policy.
fn password_hash(password: &str, compliance: bool) -> Option<String> {
    let (program, args): (&str, Vec<&str>) = if compliance {
        ("openssl", vec!["passwd", "-6", "-stdin"])
    } else {
        ("php", vec!["-r", "echo password_hash(stream_get_contents(STDIN), PASSWORD_BCRYPT, ['cost' => 11]);"])
    };
    run_with_stdin(program, &args, password)
}

fn run_with_stdin(program: &str, args: &[&str], input: &str) -> Option<String> {
    let mut child = Command::new(program).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    child.stdin.take()?.write_all(input.as_bytes()).ok()?;
    let mut out = String::new();
    child.stdout.take()?.read_to_string(&mut out).ok()?;
    child.wait().ok()?;
    Some(out.trim().to_string()).filter(|text| !text.is_empty())
}

fn random_bytes(count: usize) -> Vec<u8> {
    let mut bytes = vec![0u8; count];
    if let Ok(mut file) = std::fs::File::open("/dev/urandom") {
        let _ = file.read_exact(&mut bytes);
    }
    bytes
}

pub(super) fn random_password() -> String {
    base64(&random_bytes(50))
}

fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        out.push(TABLE[(n >> 18) as usize & 63] as char);
        out.push(TABLE[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { TABLE[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[n as usize & 63] as char } else { '=' });
    }
    out
}

pub(super) fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut buffer = 0u32;
    let mut bits = 0;
    for ch in text.bytes() {
        let value = match ch {
            b'A'..=b'Z' => ch - b'A',
            b'a'..=b'z' => ch - b'a' + 26,
            b'0'..=b'9' => ch - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => break,
            _ => return None,
        };
        buffer = (buffer << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
        }
    }
    Some(out)
}

/// RFC 4648 base32 (`\Base32\Base32::encode`).
fn base32(bytes: &[u8]) -> String {
    const TABLE: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let mut out = String::new();
    let mut buffer = 0u32;
    let mut bits = 0;
    for byte in bytes {
        buffer = (buffer << 8) | u32::from(*byte);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(TABLE[(buffer >> bits) as usize & 31] as char);
        }
    }
    if bits > 0 {
        out.push(TABLE[(buffer << (5 - bits)) as usize & 31] as char);
    }
    while !out.len().is_multiple_of(8) {
        out.push('=');
    }
    out
}

/// `User::getApiKeys()`: `key|crypt` lines per user, id is base64(key).
fn api_keys(document: &Document) -> Vec<Value> {
    let Some(system) = system(document) else { return Vec::new() };
    let mut rows = Vec::new();
    for user in system.children_named("user") {
        for line in text(user, "apikeys").split('\n').filter(|line| !line.is_empty()) {
            let parts: Vec<&str> = line.split('|').collect();
            if parts.len() == 2 {
                rows.push(json!({"username": text(user, "name"), "key": parts[0], "id": base64(parts[0].as_bytes())}));
            }
        }
    }
    rows
}

fn edit_user<F: FnOnce(&mut opn_model::Element) -> Value>(app: &App, find: &dyn Fn(&opn_model::Element) -> bool, edit: F) -> Option<Value> {
    let _guard = app.inner.gate.lock().expect("lock");
    let mut document = crate::load_config(app).ok()?;
    let index = system(&document)?.children_named("user").position(find)?;
    let user = nth_mut(document.root.child_mut("system"), "user", index)?;
    let result = edit(user);
    crate::store_config(app, &document).ok()?;
    Some(result)
}

/// `addApiKeyAction($username)`: a new key/secret, the secret stored as SHA-512 crypt.
fn add_api_key(app: &App, username: &str) -> Value {
    let key = base64(&random_bytes(60));
    let secret = base64(&random_bytes(60));
    let Some(hash) = run_with_stdin("openssl", &["passwd", "-6", "-stdin"], &secret) else {
        return json!({"result": "failed"});
    };
    let host = crate::load_config(app).map(|document| hostname(&document)).unwrap_or_default();
    let added = edit_user(app, &|user| text(user, "name") == username, |user| {
        let mut lines: Vec<String> = text(user, "apikeys").split('\n').filter(|line| !line.is_empty()).map(str::to_string).collect();
        lines.push(format!("{key}|{hash}"));
        user.child_mut("apikeys").set_text(&lines.join("\n"));
        json!({"result": "ok"})
    });
    match added {
        Some(_) => json!({"result": "ok", "hostname": host, "key": key, "secret": secret}),
        None => json!({"result": "failed"}),
    }
}

fn del_api_key(app: &App, id: &str) -> Value {
    let Some(key) = base64_decode(&super::url_decode(id)).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()) else {
        return json!({"result": "failed"});
    };
    let prefix = format!("{key}|");
    let removed = edit_user(app, &|user| text(user, "apikeys").split('\n').any(|line| line.starts_with(&prefix)), |user| {
        let kept: Vec<String> = text(user, "apikeys").split('\n').filter(|line| !line.is_empty() && !line.starts_with(&prefix)).map(|line| format!("{line}\n")).collect();
        user.child_mut("apikeys").set_text(&kept.concat());
        json!({"result": "deleted"})
    });
    removed.unwrap_or_else(|| json!({"result": "not found"}))
}

/// `downloadAction`: `asRecordSet(false, $export_ignore)` in model field
/// order (the volatile `group_memberships` as gids), as `exportCsv` (`;`).
fn users_csv(document: &Document) -> String {
    let fields: Vec<String> = crate::load_feature(USERS)
        .ok()
        .and_then(|model| model.item_schema("user").ok().map(|schema| schema.iter().map(|node| node.name.clone()).collect()))
        .unwrap_or_default();
    let fields: Vec<String> = fields.into_iter().filter(|name| !USER_EXPORT_IGNORE.contains(&name.as_str())).collect();
    let Some(system) = system(document) else { return String::new() };
    let (_, members) = memberships(document);
    let quote = |value: &str| {
        if value.contains([';', '"', '\n', '\r', '\t', ' ', '\\']) {
            format!("\"{}\"", value.replace('"', "\"\""))
        } else {
            value.to_string()
        }
    };
    let users: Vec<&opn_model::Element> = system.children_named("user").collect();
    let mut out = String::new();
    if !users.is_empty() {
        out.push_str(&fields.iter().map(|name| quote(name)).collect::<Vec<_>>().join(";"));
        out.push('\n');
    }
    for user in users {
        let uid = text(user, "uid");
        let row: Vec<String> = fields
            .iter()
            .map(|name| match name.as_str() {
                "group_memberships" => members.iter().find(|(id, _)| *id == uid).map(|(_, gids)| gids.join(",")).unwrap_or_default(),
                "disabled" => user.child("disabled").map(|node| node.text()).unwrap_or_else(|| "0".into()),
                _ => text(user, name),
            })
            .map(|value| quote(&value))
            .collect();
        out.push_str(&row.join(";"));
        out.push('\n');
    }
    out
}

/// `ACL::getPrivList()`: every module `ACL/ACL.xml`, later files override, sorted by name.
pub(super) fn acl_privs() -> Vec<(String, String, Vec<String>)> {
    let root = crate::models_root();
    let mut files = Vec::new();
    for vendor in sorted_dirs(&root) {
        for module in sorted_dirs(&vendor) {
            let file = module.join("ACL/ACL.xml");
            if file.exists() {
                files.push(file);
            }
        }
    }
    let mut list: Vec<(String, String, Vec<String>)> = Vec::new();
    for file in files {
        let Ok(document) = Document::load_file(&file) else { continue };
        for item in document.root.element_children() {
            let name = text(item, "name");
            let patterns: Vec<String> = item.child("patterns").map(|patterns| patterns.children_named("pattern").map(|p| p.text()).collect()).unwrap_or_default();
            match list.iter_mut().find(|(id, _, _)| *id == item.name) {
                Some(found) => {
                    if !name.is_empty() {
                        found.1 = name;
                    }
                    found.2.extend(patterns);
                }
                None => list.push((item.name.clone(), name, patterns)),
            }
        }
    }
    list.sort_by_key(|(_, name, _)| name.to_lowercase());
    list
}

fn sorted_dirs(path: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut dirs: Vec<std::path::PathBuf> = std::fs::read_dir(path).map(|entries| entries.flatten().map(|entry| entry.path()).filter(|path| path.is_dir()).collect()).unwrap_or_default();
    dirs.sort();
    dirs
}

/// `PrivController::searchAction` rows.
fn priv_rows(document: &Document) -> Vec<Value> {
    let mut by_user: Vec<(String, Vec<String>)> = Vec::new();
    let mut by_group: Vec<(String, Vec<String>)> = Vec::new();
    if let Some(system) = system(document) {
        for (tag, into) in [("user", &mut by_user), ("group", &mut by_group)] {
            for item in system.children_named(tag) {
                let name = text(item, "name");
                for privilege in item.children_named("priv").flat_map(|node| node.text().split(',').map(str::to_string).collect::<Vec<_>>()).filter(|p| !p.is_empty()) {
                    match into.iter_mut().find(|(id, _)| *id == privilege) {
                        Some(found) => found.1.push(name.clone()),
                        None => into.push((privilege, vec![name.clone()])),
                    }
                }
            }
        }
    }
    let lookup = |list: &[(String, Vec<String>)], id: &str| list.iter().find(|(key, _)| key == id).map(|(_, names)| names.clone()).unwrap_or_default();
    acl_privs()
        .into_iter()
        .map(|(id, name, patterns)| json!({"id": id, "name": name, "match": patterns.join("\n"), "users": lookup(&by_user, &id), "groups": lookup(&by_group, &id)}))
        .collect()
}

/// `getItemAction($id)`: the Priv model with users/groups (uuid options) holding `$id`.
fn priv_get(app: &App, id: &str) -> Value {
    let Ok(document) = crate::load_config(app) else { return json!([]) };
    let Some(system) = system(&document) else { return json!({"priv": {"id": id}}) };
    let options = |tag: &str| -> Value {
        let map: Map<String, Value> = system
            .children_named(tag)
            .map(|item| {
                let has = !id.is_empty() && item.children_named("priv").any(|node| node.text().split(',').any(|p| p == id));
                (item.attr("uuid").unwrap_or("").to_string(), json!({"value": text(item, "name"), "selected": if has { 1 } else { 0 }}))
            })
            .collect();
        if map.is_empty() { json!([]) } else { Value::Object(map) }
    };
    json!({"priv": {"users": options("user"), "groups": options("group"), "id": id}})
}

/// `setItemAction($id)`: add `$id` to the posted users/groups, drop it from the rest.
fn priv_set(app: &App, id: &str, body: &Value) -> Value {
    let pick = |key: &str| -> Vec<String> { body.get("priv").and_then(|priv_| priv_.get(key)).map(value_text).unwrap_or_default().split(',').filter(|uuid| !uuid.is_empty()).map(str::to_string).collect() };
    let users = pick("users");
    let groups = pick("groups");
    let _guard = app.inner.gate.lock().expect("lock");
    let Ok(mut document) = crate::load_config(app) else { return json!({"result": "failed"}) };
    let mut changes: Vec<(&str, usize, Vec<String>)> = Vec::new();
    if let Some(system) = system(&document) {
        for (tag, wanted) in [("user", &users), ("group", &groups)] {
            for (index, item) in system.children_named(tag).enumerate() {
                let uuid = item.attr("uuid").unwrap_or("").to_string();
                let mut privs: Vec<String> = item.children_named("priv").flat_map(|node| node.text().split(',').map(str::to_string).collect::<Vec<_>>()).filter(|p| !p.is_empty()).collect();
                let has = privs.iter().any(|p| p == id);
                let want = wanted.contains(&uuid);
                if has == want {
                    continue;
                }
                if want {
                    privs.push(id.to_string());
                } else {
                    privs.retain(|p| p != id);
                }
                changes.push((tag, index, privs));
            }
        }
    }
    let system = document.root.child_mut("system");
    for (tag, index, privs) in changes {
        let Some(item) = nth_mut(system, tag, index) else { continue };
        item.retain_elements(|element| element.name != "priv");
        if !privs.is_empty() {
            item.append_element("priv").set_text(&privs.join(","));
        }
    }
    match crate::store_config(app, &document) {
        Ok(()) => json!({"result": "saved"}),
        Err(message) => json!({"result": "failed", "errorMessage": message}),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::areas::system::testing::app_with;
    use crate::tests::{fake_configd, send};

    const CONFIG: &str = r#"<opnsense><system><hostname>fw</hostname><domain>lab</domain><group uuid="aaaaaaaa-0000-4000-8000-000000000001"><name>admins</name><gid>1999</gid><scope>system</scope><member>0</member><priv>page-all</priv></group><group uuid="aaaaaaaa-0000-4000-8000-000000000002"><name>agent-system-test</name><gid>2001</gid><scope>user</scope></group><user uuid="bbbbbbbb-0000-4000-8000-000000000001"><name>root</name><uid>0</uid><scope>system</scope><apikeys>a2V5|$6$x$y</apikeys></user><user uuid="bbbbbbbb-0000-4000-8000-000000000002"><name>ada</name><uid>2000</uid><scope>user</scope><shell>/bin/sh</shell><priv>page-dashboard</priv></user></system></opnsense>"#;

    fn reply(_event: &str) -> &'static str {
        "OK"
    }

    #[test]
    fn codecs_match_php() {
        assert_eq!(base64(b"key"), "a2V5");
        assert_eq!(base64_decode("a2V5").unwrap(), b"key");
        assert_eq!(base32(b"foobar"), "MZXW6YTBOI======");
    }

    #[tokio::test]
    async fn users_carry_admin_flags_and_memberships() {
        let (socket, seen, thread) = fake_configd(reply, 2);
        let (app, dir) = app_with(CONFIG, socket);
        let found = crate::tests::send(&app, "POST", "/api/auth/user/search", r#"{"current":1,"rowCount":-1}"#).await;
        let rows = found["rows"].as_array().unwrap_or_else(|| panic!("{found}"));
        let root = rows.iter().find(|row| row["name"] == "root").unwrap_or_else(|| panic!("{found}"));
        assert_eq!(root["is_admin"], "1");
        assert_eq!(root["group_memberships"], "1999");
        assert_eq!(root["%group_memberships"], "admins");
        let ada = rows.iter().find(|row| row["name"] == "ada").unwrap();
        assert_eq!(ada["is_admin"], "0");
        assert_eq!(ada["shell_warning"], "1");
        let keys = send(&app, "POST", "/api/auth/user/search_api_key", "{}").await;
        assert_eq!(keys["rows"][0], json!({"username": "root", "key": "a2V5", "id": "YTJWNQ=="}));
        let refused = send(&app, "POST", "/api/auth/user/del/bbbbbbbb-0000-4000-8000-000000000001", "{}").await;
        assert!(refused["errorMessage"].as_str().unwrap().contains("system user root"));
        let group = send(&app, "POST", "/api/auth/group/del/aaaaaaaa-0000-4000-8000-000000000001", "{}").await;
        assert_eq!(group["errorMessage"], "Not allowed to delete system group admins");
        let removed = send(&app, "POST", "/api/auth/group/del/aaaaaaaa-0000-4000-8000-000000000002", "{}").await;
        assert_eq!(removed["result"], "deleted");
        let key_gone = send(&app, "POST", "/api/auth/user/del_api_key/YTJWNQ%3D%3D", "{}").await;
        assert_eq!(key_gone["result"], "deleted");
        thread.join().unwrap();
        assert!(seen.lock().unwrap().iter().any(|event| event == "auth sync group 'agent-system-test'"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn adding_a_user_keeps_the_rest_of_system_and_joins_groups() {
        let (socket, seen, thread) = fake_configd(reply, 3);
        let (app, dir) = app_with(CONFIG, socket);
        let added = send(&app, "POST", "/api/auth/user/add", r#"{"user":{"name":"agent-system-test","descr":"t","group_memberships":"2001","password":""}}"#).await;
        assert_eq!(added["result"], "saved", "{added}");
        let text = std::fs::read_to_string(dir.join("config.xml")).unwrap();
        assert!(text.contains("<hostname>fw</hostname>") && text.contains("<domain>lab</domain>"), "{text}");
        let document = Document::parse(&text).unwrap();
        let system = document.root.child("system").unwrap();
        assert_eq!(system.children_named("user").count(), 3);
        assert_eq!(system.children_named("group").count(), 2);
        let user = system.children_named("user").find(|user| text_of(user, "name") == "agent-system-test").unwrap();
        let uid = text_of(user, "uid");
        assert!(!uid.is_empty(), "uid assigned: {text}");
        let group = system.children_named("group").find(|group| text_of(group, "gid") == "2001").unwrap();
        assert_eq!(text_of(group, "member"), uid);
        let got = send(&app, "GET", &format!("/api/auth/user/get/{}", user.attr("uuid").unwrap()), "").await;
        assert_eq!(got["user"]["group_memberships"]["2001"]["selected"], 1);
        assert_eq!(got["user"]["password"], "");
        thread.join().unwrap();
        let events = seen.lock().unwrap().clone();
        assert_eq!(events, ["auth sync user 'agent-system-test'", "system list shells", "system list locales"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    fn text_of(element: &opn_model::Element, name: &str) -> String {
        element.child(name).map(|node| node.text()).unwrap_or_default()
    }

    #[tokio::test]
    async fn privileges_are_assigned_to_users_and_groups() {
        let (socket, _seen, thread) = fake_configd(reply, 0);
        let (app, dir) = app_with(CONFIG, socket);
        let got = send(&app, "GET", "/api/auth/priv/get_item/page-dashboard", "").await;
        assert_eq!(got["priv"]["users"]["bbbbbbbb-0000-4000-8000-000000000002"]["selected"], 1);
        assert_eq!(got["priv"]["groups"]["aaaaaaaa-0000-4000-8000-000000000002"]["selected"], 0);
        let saved = send(&app, "POST", "/api/auth/priv/set_item/page-dashboard", r#"{"priv":{"users":"","groups":"aaaaaaaa-0000-4000-8000-000000000002"}}"#).await;
        assert_eq!(saved["result"], "saved");
        let text = std::fs::read_to_string(dir.join("config.xml")).unwrap();
        assert!(!text.contains("<priv>page-dashboard</priv>\n</user>") && text.contains("<gid>2001</gid>"), "{text}");
        let again = send(&app, "GET", "/api/auth/priv/get_item/page-dashboard", "").await;
        assert_eq!(again["priv"]["users"]["bbbbbbbb-0000-4000-8000-000000000002"]["selected"], 0);
        assert_eq!(again["priv"]["groups"]["aaaaaaaa-0000-4000-8000-000000000002"]["selected"], 1);
        thread.join().unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }

    async fn get_text(app: &App, uri: &str) -> String {
        use http_body_util::BodyExt;
        use tower::ServiceExt;
        let request = axum::http::Request::builder().uri(uri).body(axum::body::Body::empty()).unwrap();
        let response = app.clone().router().oneshot(request).await.unwrap();
        String::from_utf8(response.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap()
    }

    fn sign_in(app: &App, username: &str) -> String {
        let token = format!("{username}-token-{}", crate::tests::uuid_nonce());
        app.inner.sessions.lock().expect("sessions").insert(token.clone(), username.to_string());
        token
    }

    #[test]
    fn csv_reads_like_fgetcsv() {
        assert_eq!(parse_csv("a;b\n\"x;1\";\"say \"\"hi\"\"\"\r\nlast;\n", ';'), vec![vec!["a", "b"], vec!["x;1", "say \"hi\""], vec!["last", ""]]);
        assert_eq!(parse_csv("name,descr\nbob,\"two\nlines\"", ','), vec![vec!["name", "descr"], vec!["bob", "two\nlines"]]);
        assert!(url_match("/api/auth/user", "api/auth/user/*"));
        assert!(url_match("/api/auth/user/search", "api/auth/user/*"));
        assert!(url_match("/ui/x#tab", "*"));
        assert!(!url_match("/api/auth/users", "api/auth/user/*"));
    }

    #[tokio::test]
    async fn a_signed_in_user_cannot_lock_itself_out_or_delete_itself() {
        let config = CONFIG.replace("<member>0</member>", "<member>0,2000</member>");
        let (app, dir) = app_with(&config, std::env::temp_dir().join("no-configd"));
        let token = sign_in(&app, "ada");
        let before = std::fs::read_to_string(dir.join("config.xml")).unwrap();
        // ada is an admin only through admins (gid 1999); dropping it locks her out.
        let body = r#"{"user":{"name":"ada","group_memberships":"2001","password":""}}"#;
        let refused = crate::tests::send_as(&app, "POST", "/api/auth/user/set/bbbbbbbb-0000-4000-8000-000000000002", body, Some(&token)).await;
        assert_eq!(refused, json!({"errorMessage": "User ada can not lock itself out", "errorTitle": "Usermanager"}));
        assert_eq!(std::fs::read_to_string(dir.join("config.xml")).unwrap(), before);
        let removed = crate::tests::send_as(&app, "POST", "/api/auth/user/del/bbbbbbbb-0000-4000-8000-000000000002", "{}", Some(&token)).await;
        assert_eq!(removed["errorMessage"], "Not allowed to remove logged in user ada");
        assert_eq!(std::fs::read_to_string(dir.join("config.xml")).unwrap(), before);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn csv_upload_inserts_updates_and_reports_rows() {
        let config = CONFIG.replace("<priv>page-dashboard</priv>", "");
        let (app, dir) = app_with(&config, std::env::temp_dir().join("no-configd"));
        let download = get_text(&app, "/api/auth/user/download").await;
        let header = download.lines().next().unwrap_or_default().to_string();
        assert!(header.starts_with("name;disabled;expires;shell;pwd_changed_at;landing_page;comment;email;apikeys;priv;language;group_memberships;descr"), "{download}");
        assert!(download.lines().any(|line| line.starts_with("root;0;") && line.contains(";1999;")), "{download}");
        let payload = "name,descr,group_memberships,landing_page,uid,password\nada,Ada L,2001,,9,plain\nagent-f1-test,New one,2001,/ui/x,,\nagent-f1-bad,Bad,,javascript:alert(1),,\n@bad,x,,,,\n";
        let body = json!({"payload": payload}).to_string();
        let result = send(&app, "POST", "/api/auth/user/upload", &body).await;
        assert_eq!(result["inserted"], 3, "{result}");
        assert_eq!(result["updated"], 1, "{result}");
        assert_eq!(result["fieldnames"], json!(["name", "descr", "group_memberships", "landing_page", "uid", "password"]));
        let sequences: Vec<i64> = result["validations"].as_array().unwrap().iter().filter_map(|item| item["sequence"].as_i64()).collect();
        assert_eq!(sequences, [2, 3], "landing_page mask and a bad name: {result}");
        let text = std::fs::read_to_string(dir.join("config.xml")).unwrap();
        let document = Document::parse(&text).unwrap();
        let system = document.root.child("system").unwrap();
        let ada = system.children_named("user").find(|user| text_of(user, "name") == "ada").unwrap();
        assert_eq!(text_of(ada, "descr"), "Ada L", "{result}");
        assert_eq!(text_of(ada, "uid"), "2000", "uid is not imported");
        assert!(text_of(ada, "password").is_empty(), "password is not imported");
        let fresh = system.children_named("user").find(|user| text_of(user, "name") == "agent-f1-test").unwrap();
        assert!(text_of(fresh, "password").starts_with('$'), "a scrambled password: {text}");
        assert!(!system.children_named("user").any(|user| text_of(user, "name") == "agent-f1-bad"), "{text}");
        let staff = system.children_named("group").find(|group| text_of(group, "gid") == "2001").unwrap();
        let members = text_of(staff, "member");
        assert!(members.split(',').any(|id| id == "2000") && members.split(',').any(|id| id == text_of(fresh, "uid")), "{text}");
        let failed = send(&app, "POST", "/api/auth/user/upload", "{}").await;
        assert_eq!(failed, json!({"status": "failed"}));
        let _ = std::fs::remove_dir_all(dir);
    }
}
