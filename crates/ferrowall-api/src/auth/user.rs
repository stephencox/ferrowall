//! `controllers/OPNsense/Auth/Api/UserController.php`: the users, with `setBaseHook()`
//! keeping the groups' member lists, the lock-out check and the password hash; the CSV
//! export and import; the API keys; and a new OTP seed. Each change is synced to the
//! system by `auth sync user <name>`.

use std::future::Future;
use std::pin::Pin;

use ferrowall_model::fields::auth::api_keys;
use ferrowall_model::{Document, Element, Field, Model};
use hyper::{Method, StatusCode};
use serde_json::{json, Map, Value};

use crate::backend::configdp;
use crate::base::api_mutable_model_controller_base::{
    Edit, Failure, Hooked, ModelController, Saving,
};
use crate::base::csv;
use crate::mvc::router::{Call, Endpoints, Reply};
use crate::AppState;

pub(crate) const USER: ModelController = ModelController {
    class: r"OPNsense\Auth\User",
    name: "user",
    save_requires_admin: false,
};

const GROUP: ModelController = ModelController {
    class: r"OPNsense\Auth\Group",
    name: "group",
    save_requires_admin: false,
};

/// `$export_ignore`: left out of the CSV, and out of an import.
const EXPORT_IGNORE: [&str; 8] = [
    "uid",
    "comments",
    "password",
    "authorizedkeys",
    "otp_seed",
    "scope",
    "scrambled_password",
    "dashboard",
];

type Action = Pin<Box<dyn Future<Output = Reply> + Send>>;

pub fn routes(api: &mut Endpoints) {
    api.route("auth", "user", "search", |call| Box::pin(search(call)));
    api.route("auth", "user", "get", |call| Box::pin(get(call)));
    api.route("auth", "user", "add", add);
    api.route("auth", "user", "set", set);
    api.route("auth", "user", "del", del);
    api.route("auth", "user", "download", |call| Box::pin(download(call)));
    api.route("auth", "user", "upload", |call| Box::pin(upload(call)));
    api.route("auth", "user", "new_otp_seed", |call| {
        Box::pin(new_otp_seed(call))
    });
    api.route("auth", "user", "search_api_key", |call| {
        Box::pin(search_api_key(call))
    });
    api.route("auth", "user", "add_api_key", |call| {
        Box::pin(add_api_key(call))
    });
    api.route("auth", "user", "del_api_key", |call| {
        Box::pin(del_api_key(call))
    });
}

fn param(call: &Call) -> Option<String> {
    call.route.params.first().cloned()
}

fn text(element: &Element, name: &str) -> String {
    element.child(name).map(Element::text).unwrap_or_default()
}

fn system(doc: &Document) -> impl Iterator<Item = &Element> {
    doc.root
        .child("system")
        .into_iter()
        .flat_map(Element::elements)
}

/// `getHostname()`: the system's host name and domain.
fn hostname(doc: &Document) -> String {
    let system = doc.root.child("system");
    let part = |name: &str| system.map(|system| text(system, name)).unwrap_or_default();
    format!("{}.{}", part("hostname"), part("domain"))
}

fn otp_uri(user: &str, hostname: &str, seed: &str) -> String {
    format!(
        "otpauth://totp/{user}@{hostname}?secret={seed}&issuer=OPNsense&image=https://docs.opnsense.org/_static/favicon.png"
    )
}

/// `microtime(true)` as PHP turns the float into a string (14 significant digits).
pub(crate) fn microtime() -> String {
    let now = jiff::Timestamp::now().as_microsecond() as f64 / 1_000_000.0;
    let whole = now.abs().log10().floor() as usize + 1;
    let decimals = 14usize.saturating_sub(whole);
    let text = format!("{now:.decimals$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        text
    }
}

/// `User::getUserPrivs($name)`: the user's own privileges, then their groups'.
fn user_privileges(doc: &Document, name: &str) -> Vec<String> {
    let Some(user) = system(doc).find(|node| node.name == "user" && text(node, "name") == name)
    else {
        return Vec::new();
    };
    let mut privileges: Vec<String> = text(user, "priv").split(',').map(String::from).collect();
    let uid = text(user, "uid");
    let groups: Vec<String> = system(doc)
        .filter(|node| node.name == "group")
        .filter(|group| {
            group
                .children_named("member")
                .any(|member| member.text().split(',').any(|id| id == uid))
        })
        .map(|group| text(group, "gid"))
        .collect();
    for group in system(doc).filter(|node| node.name == "group") {
        if !groups.contains(&text(group, "gid")) {
            continue;
        }
        for value in group.children_named("priv") {
            for privilege in value.text().split(',') {
                if !privileges.iter().any(|known| known == privilege) {
                    privileges.push(privilege.to_string());
                }
            }
        }
    }
    privileges
}

async fn search(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        let mut result = USER.search_value(state, call, "user", None, None)?;
        let doc = ferrowall_model::Config::open(&state.config_path)?.document;
        if let Some(Value::Array(rows)) = result.get_mut("rows") {
            for row in rows {
                let name = row.get("name").map(crate::php::string).unwrap_or_default();
                let admin = user_privileges(&doc, &name)
                    .iter()
                    .any(|privilege| privilege == "page-all");
                let shell = row.get("shell").map(crate::php::string).unwrap_or_default();
                row["is_admin"] = json!(if admin { "1" } else { "0" });
                row["shell_warning"] = json!(if shell.starts_with('/') && !admin {
                    "1"
                } else {
                    "0"
                });
                let authorities: Vec<String> = state
                    .acl()
                    .user_authorities(&doc, &name)
                    .into_iter()
                    .map(|(net, authority)| {
                        let shown = match authority {
                            "n/a" => authority,
                            known => call.catalog.gettext(known),
                        };
                        format!("[{net}] {shown}")
                    })
                    .collect();
                row["authority_fmt"] = json!(authorities.join(","));
            }
        }
        Ok(result)
    })
    .await
}

async fn get(call: Call) -> Reply {
    let uuid = param(&call);
    ModelController::run(call, move |state, call| {
        let mut result = USER.get_value(state, call, "user", "user", uuid.as_deref())?;
        let doc = ferrowall_model::Config::open(&state.config_path)?.document;
        if let Some(Value::Object(user)) = result.get_mut("user") {
            let seed = user
                .get("otp_seed")
                .map(crate::php::string)
                .unwrap_or_default();
            let uri = if seed.is_empty() {
                String::new()
            } else {
                let name = user.get("name").map(crate::php::string).unwrap_or_default();
                otp_uri(&name, &hostname(&doc), &seed)
            };
            user.insert("otp_uri".into(), json!(uri));
            // Only a signed-in session ($_SESSION['Username']) may see the certificates.
            let session_user = call
                .user
                .as_ref()
                .filter(|_| call.api_key.is_none())
                .map(|user| user.name.clone());
            if let Some(name) = session_user {
                if state.acl().is_page_accessible(
                    &doc,
                    &name,
                    call.remote,
                    "/api/trust/cert",
                    false,
                ) {
                    user.insert("certs".into(), json!([]));
                }
            }
        }
        Ok(result)
    })
    .await
}

fn user_name(call: &Call) -> String {
    call.user
        .as_ref()
        .map(|user| user.name.clone())
        .unwrap_or_default()
}

fn field_value(model: &Model, reference: &str) -> String {
    model
        .get_node_by_reference(reference)
        .map(|field| field.value().to_string())
        .unwrap_or_default()
}

fn set_field(model: &mut Model, reference: &str, value: &str) {
    if let Some(field) = model.get_node_by_reference_mut(reference) {
        field.set_value(value);
    }
}

/// Fifty random bytes for a scrambled password (no NUL, as PHP avoids it); the password is
/// never known, so letters and digits serve as well.
fn scrambled() -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let mut random = [0u8; 50];
    getrandom::fill(&mut random).expect("the system's random source");
    random
        .iter()
        .map(|byte| char::from(ALPHABET[usize::from(*byte) % ALPHABET.len()]))
        .collect()
}

/// Password compliance mode (`enable_password_policy_constraints` and
/// `password_policy_compliance`): SHA-512 crypt instead of bcrypt.
pub(crate) fn compliance(doc: &Document) -> bool {
    let webgui = doc
        .root
        .child("system")
        .and_then(|system| system.child("webgui"));
    let set = |name: &str| {
        webgui.is_some_and(|webgui| !crate::php::empty(Some(&json!(text(webgui, name)))))
    };
    set("enable_password_policy_constraints") && set("password_policy_compliance")
}

/// `setBaseHook()`: the groups' members follow the user's memberships, the caller can't lock
/// themselves out, and a new or scrambled password is hashed.
fn user_hook(hooked: &mut Hooked) -> Result<(), Failure> {
    let reference = hooked.reference.to_string();
    let uid = field_value(hooked.model, &format!("{reference}.uid"));
    let memberships = field_value(hooked.model, &format!("{reference}.group_memberships"));
    let gids: Vec<&str> = memberships
        .split(',')
        .filter(|gid| !gid.is_empty())
        .collect();
    let mut groups = GROUP.load(hooked.state, hooked.ctx)?;
    let mut changed: Vec<(String, String)> = Vec::new();
    if let Some(array) = groups.get_node_by_reference("group") {
        for (uuid, group) in array.items() {
            let gid = group
                .child("gid")
                .map(|gid| gid.value().to_string())
                .unwrap_or_default();
            let mut members: Vec<String> = group
                .child("member")
                .map(|member| {
                    member
                        .value()
                        .split(',')
                        .filter(|id| !id.is_empty())
                        .map(String::from)
                        .collect()
                })
                .unwrap_or_default();
            let listed = members.contains(&uid);
            let wanted = gids.contains(&gid.as_str());
            if listed && !wanted {
                members.retain(|member| *member != uid);
            } else if !listed && wanted {
                members.push(uid.clone());
            } else {
                continue;
            }
            changed.push((uuid.to_string(), members.join(",")));
        }
    }
    for (uuid, members) in &changed {
        set_field(&mut groups, &format!("group.{uuid}.member"), members);
    }
    groups.serialize_to_config(hooked.document, hooked.ctx, false, true)?;
    super::group::lock_out_check(hooked.state, hooked.call, hooked.document, "/api/auth/user")?;
    let scramble = !crate::php::empty(Some(&json!(field_value(
        hooked.model,
        &format!("{reference}.scrambled_password")
    ))));
    let password_field = hooked
        .model
        .get_node_by_reference(&format!("{reference}.password"));
    let new_password =
        password_field.is_some_and(|field| field.is_changed() && !field.value().is_empty());
    if scramble || new_password {
        let password = if scramble {
            scrambled()
        } else {
            field_value(hooked.model, &format!("{reference}.password"))
        };
        let hash = crate::auth::password::hash(&password, compliance(hooked.document));
        set_field(hooked.model, &format!("{reference}.password"), &hash);
        set_field(
            hooked.model,
            &format!("{reference}.pwd_changed_at"),
            &microtime(),
        );
    }
    Ok(())
}

fn posted_name(call: &Call) -> String {
    call.post
        .get("user")
        .and_then(|user| user.get("name"))
        .map(crate::php::string)
        .unwrap_or_default()
}

/// After a save: `auth sync user <name>` unless it failed.
async fn synced(state: std::sync::Arc<AppState>, name: String, reply: Reply) -> Reply {
    let saved =
        matches!(&reply, Reply::Json(_, answer) if answer.get("result") != Some(&json!("failed")));
    if saved && !name.is_empty() {
        let _ = state
            .configd
            .run_async(&configdp("auth sync user", &[&name]))
            .await;
    }
    reply
}

fn add(call: Call) -> Action {
    let name = posted_name(&call);
    let state = std::sync::Arc::clone(&call.state);
    let saving = Saving {
        hook: Some(user_hook),
        audit: Some(format!("user \"{name}\" created")),
    };
    Box::pin(async move {
        synced(
            state,
            name,
            USER.add_base_with(call, "user", "user", saving).await,
        )
        .await
    })
}

fn set(call: Call) -> Action {
    let name = posted_name(&call);
    let uuid = param(&call);
    let state = std::sync::Arc::clone(&call.state);
    let saving = Saving {
        hook: Some(user_hook),
        audit: Some(format!("user \"{name}\" changed")),
    };
    Box::pin(async move {
        synced(
            state,
            name,
            USER.set_base_with(call, "user", "user", uuid, saving).await,
        )
        .await
    })
}

/// `delAction($uuids)` (26.7.11: a list): each listed user checked (not a system user, not
/// the one signed in), all removed in one save named after them, then each synced.
fn del(call: Call) -> Action {
    let uuids = param(&call).unwrap_or_default();
    let state = std::sync::Arc::clone(&call.state);
    Box::pin(async move {
        if call.method != Method::POST {
            return Reply::Json(StatusCode::OK, json!({"result": "failed"}));
        }
        let found = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let seen = std::sync::Arc::clone(&found);
        let reply = USER
            .edit(call, move |edit| {
                let title = edit.call.catalog.gettext("Usermanager").to_string();
                let mut names = Vec::new();
                for uuid in uuids.split(',').filter(|_| !uuids.is_empty()) {
                    let reference = format!("user.{uuid}");
                    if edit.model.get_node_by_reference(&reference).is_none() {
                        continue;
                    }
                    let value = |tag: &str| field_value(&edit.model, &format!("{reference}.{tag}"));
                    let name = value("name");
                    if value("scope") == "system" {
                        return Err(Failure::User {
                            message: ferrowall_model::sprintf(
                                edit.call
                                    .catalog
                                    .gettext("Not allowed to delete system user %s"),
                                &[&name],
                            ),
                            title,
                        });
                    }
                    if name == user_name(edit.call) {
                        return Err(Failure::User {
                            message: ferrowall_model::sprintf(
                                edit.call
                                    .catalog
                                    .gettext("Not allowed to remove logged in user %s"),
                                &[&name],
                            ),
                            title,
                        });
                    }
                    names.push(name);
                }
                edit.audit = Some(format!(
                    "The user \"{}\" was successfully removed.",
                    names.join("\", \"")
                ));
                seen.lock().expect("one writer").clone_from(&names);
                edit.del_base("user", &uuids)
            })
            .await;
        let removed = found.lock().expect("one writer").clone();
        for name in removed {
            let _ = state
                .configd
                .run_async(&configdp("auth sync user", &[&name]))
                .await;
        }
        reply
    })
}

/// `asRecordSet(false, $export_ignore)`: each stored user's fields but the ignored, shown.
fn record_set(array: &Field) -> Vec<Vec<(String, String)>> {
    array
        .items()
        .filter(|(_, item)| !item.state.is_static)
        .map(|(_, item)| {
            item.items()
                .filter(|(tag, _)| !EXPORT_IGNORE.contains(tag))
                .map(|(tag, field)| (tag.to_string(), field.display()))
                .collect()
        })
        .collect()
}

async fn download(call: Call) -> Reply {
    if call.method != Method::GET {
        return Reply::Text(StatusCode::OK, String::new());
    }
    let state = std::sync::Arc::clone(&call.state);
    let catalog = std::sync::Arc::clone(&call.catalog);
    let csv = tokio::task::spawn_blocking(move || -> Result<String, ferrowall_model::Error> {
        let doc = ferrowall_model::Config::open(&state.config_path)?.document;
        crate::base::api_mutable_model_controller_base::with_fresh_context(
            &state,
            &doc,
            &catalog,
            |ctx| {
                let model = USER.load(&state, ctx)?;
                let records = model
                    .get_node_by_reference("user")
                    .map(record_set)
                    .unwrap_or_default();
                Ok(csv::export(&records))
            },
        )
    })
    .await;
    let Ok(Ok(csv)) = csv else {
        return Reply::Error(
            StatusCode::INTERNAL_SERVER_ERROR,
            json!({"errorMessage": "Unexpected error, check log for details"}),
        );
    };
    csv::reply(csv).await
}

/// `importRecordSet($records, ['name'], …)` over the users: by name, a known user updated
/// and a new one added; the import's own record and node steps as UserController gives
/// them. Returns PHP's result (`validations`, `inserted`, `updated`, `uuids`).
fn import_records(
    edit: &mut Edit,
    records: &[Vec<(String, String)>],
) -> Result<Map<String, Value>, Failure> {
    let mut validations: Vec<Value> = Vec::new();
    let (mut inserted, mut updated) = (0, 0);
    let mut uuids = Map::new();
    let mut current: Vec<(String, Option<String>)> = Vec::new();
    if let Some(array) = edit.model.get_node_by_reference("user") {
        for (uuid, item) in array.items().filter(|(_, item)| !item.state.is_static) {
            let name = item
                .child("name")
                .map(|name| name.value().to_string())
                .unwrap_or_default();
            match current.iter_mut().find(|(key, _)| *key == name) {
                Some(entry) => entry.1 = None,
                None => current.push((name, Some(uuid.to_string()))),
            }
        }
    }
    for (index, record) in records.iter().enumerate() {
        let record: Vec<&(String, String)> = record
            .iter()
            .filter(|(field, _)| !EXPORT_IGNORE.contains(&field.as_str()))
            .collect();
        let name = record
            .iter()
            .find(|(field, _)| field == "name")
            .map(|(_, value)| value.clone())
            .unwrap_or_default();
        let known = current.iter().find(|(key, _)| *key == name);
        let uuid = match known {
            Some((_, None)) => {
                validations.push(json!({"sequence": index, "message": edit.call.catalog.gettext("Duplicate key entry found")}));
                continue;
            }
            Some((_, Some(uuid))) => {
                updated += 1;
                uuid.clone()
            }
            None => {
                inserted += 1;
                let array = edit
                    .model
                    .get_node_by_reference_mut("user")
                    .ok_or_else(|| ferrowall_model::Error::Model("no user".into()))?;
                let item = array.add(None)?;
                item.attribute("uuid").unwrap_or_default().to_string()
            }
        };
        uuids.insert(uuid.clone(), json!(index));
        let reference = format!("user.{uuid}");
        for (field, value) in &record {
            set_field(&mut edit.model, &format!("{reference}.{field}"), value);
        }
        // A new user without a password gets a scrambled one.
        let password = edit
            .model
            .get_node_by_reference(&format!("{reference}.password"));
        if password.is_some_and(|field| field.is_changed() && field.value().is_empty()) {
            set_field(
                &mut edit.model,
                &format!("{reference}.scrambled_password"),
                "1",
            );
        }
        let (model, document, state, call, ctx) = edit.parts();
        user_hook(&mut Hooked {
            state,
            call,
            ctx,
            model,
            reference: &reference,
            document,
        })?;
    }
    let mut result = Map::new();
    result.insert("validations".into(), json!(validations));
    result.insert("inserted".into(), json!(inserted));
    result.insert("updated".into(), json!(updated));
    result.insert(
        "uuids".into(),
        if uuids.is_empty() {
            json!([])
        } else {
            Value::Object(uuids)
        },
    );
    Ok(result)
}

async fn upload(call: Call) -> Reply {
    let Some(payload) = call
        .post
        .get("payload")
        .filter(|_| call.method == Method::POST)
        .map(crate::php::string)
    else {
        return Reply::Json(StatusCode::OK, json!({"status": "failed"}));
    };
    USER.edit(call, move |edit| {
        let (heading, mut records) = csv::records(&payload);
        let mut response: Option<Map<String, Value>> = None;
        for _ in 0..2 {
            edit.reload()?;
            let mut result = import_records(edit, &records)?;
            let mut seen: Vec<String> = Vec::new();
            let mut found: Vec<Value> = Vec::new();
            for message in edit.model.perform_validation(edit.ctx, false) {
                let Some(rest) = message.field.strip_prefix("user.") else {
                    continue;
                };
                let parts: Vec<&str> = rest.split('.').collect();
                // 26.7.10: a user the import didn't touch is left alone, valid or not.
                let Some(sequence) = result["uuids"].get(parts[0]).cloned() else {
                    continue;
                };
                if seen.contains(&message.field) {
                    continue;
                }
                seen.push(message.field.clone());
                found.push(json!({"sequence": sequence, "message": message.message, "field": parts.last().copied().unwrap_or_default()}));
            }
            if let Some(Value::Array(validations)) = result.get_mut("validations") {
                validations.extend(found);
            }
            let failed = result["validations"].as_array().is_some_and(|list| !list.is_empty());
            if response.is_none() {
                response = Some(result.clone());
            }
            if failed {
                let mut errors: Vec<usize> = result["validations"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|validation| validation["sequence"].as_u64())
                    .filter_map(|index| usize::try_from(index).ok())
                    .collect();
                errors.sort_unstable();
                errors.dedup();
                for index in errors.into_iter().rev() {
                    if index < records.len() {
                        records.remove(index);
                    }
                }
            } else {
                if result["inserted"] != json!(0) || result["updated"] != json!(0) {
                    edit.save_unvalidated()?;
                }
                break;
            }
        }
        let mut response = response.unwrap_or_default();
        response.insert("fieldnames".into(), json!(heading));
        Ok(Value::Object(response))
    })
    .await
}

/// RFC 4648 Base32, as `\Base32\Base32::encode()` writes it.
pub(crate) fn base32(bytes: &[u8]) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let mut out = String::new();
    for chunk in bytes.chunks(5) {
        let mut block = [0u8; 5];
        block[..chunk.len()].copy_from_slice(chunk);
        let bits = block
            .iter()
            .fold(0u64, |acc, byte| (acc << 8) | u64::from(*byte));
        let chars = (chunk.len() * 8).div_ceil(5);
        for index in 0..8 {
            if index < chars {
                out.push(char::from(
                    ALPHABET[((bits >> (35 - index * 5)) & 31) as usize],
                ));
            } else {
                out.push('=');
            }
        }
    }
    out
}

async fn new_otp_seed(call: Call) -> Reply {
    let mut random = [0u8; 20];
    getrandom::fill(&mut random).expect("the system's random source");
    let seed = base32(&random);
    let doc = ferrowall_model::Config::open(&call.state.config_path).map(|config| config.document);
    let host = doc.as_ref().map(hostname).unwrap_or_default();
    Reply::Json(
        StatusCode::OK,
        json!({"seed": seed, "otp_uri_template": otp_uri("|USER|", &host, &seed)}),
    )
}

/// `User::getApiKeys()`: each user's keys, with the user's name.
fn api_key_records(doc: &Document) -> Value {
    let mut records = Vec::new();
    for user in system(doc).filter(|node| node.name == "user") {
        let stored = crate::auth::api::stored_keys(user);
        for (key, id) in api_keys::all(&stored) {
            records.push(json!({
                "username": text(user, "name"),
                "key": key.key,
                "id": id,
                "created": key.created,
                "descr": key.descr,
            }));
        }
    }
    Value::Array(records)
}

async fn search_api_key(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        let doc = ferrowall_model::Config::open(&state.config_path)?.document;
        Ok(crate::base::search_recordset_base::search_recordset_base(
            &call.post,
            &api_key_records(&doc),
            None,
            None,
            None,
        ))
    })
    .await
}

async fn add_api_key(call: Call) -> Reply {
    let username = param(&call).unwrap_or_default();
    if call.method != Method::POST {
        return Reply::Json(StatusCode::OK, json!({"result": "failed"}));
    }
    USER.edit(call, move |edit| {
        let found = edit.model.get_node_by_reference("user").and_then(|array| {
            array
                .items()
                .find(|(_, item)| {
                    item.child("name")
                        .is_some_and(|name| name.value() == username)
                })
                .map(|(uuid, _)| uuid.to_string())
        });
        let Some(uuid) = found else {
            return Ok(json!({"result": "failed"}));
        };
        let reference = format!("user.{uuid}.apikeys");
        let stored = field_value(&edit.model, &reference);
        let (key, secret, value) = crate::auth::api::new_key(&stored);
        set_field(&mut edit.model, &reference, &value);
        edit.save_unvalidated()?;
        let host = hostname(edit.document());
        Ok(json!({"result": "ok", "hostname": host, "key": key, "secret": secret}))
    })
    .await
}

async fn del_api_key(call: Call) -> Reply {
    let id = param(&call).unwrap_or_default();
    if call.method != Method::POST {
        return Reply::Json(StatusCode::OK, json!({"result": "failed"}));
    }
    let key =
        String::from_utf8_lossy(&crate::php::base64_decode(&id).unwrap_or_default()).into_owned();
    USER.edit(call, move |edit| {
        let found = edit.model.get_node_by_reference("user").and_then(|array| {
            array.items().find_map(|(uuid, item)| {
                let stored = item
                    .child("apikeys")
                    .map(|keys| keys.value().to_string())
                    .unwrap_or_default();
                api_keys::get(&stored, &key).map(|_| (uuid.to_string(), stored))
            })
        });
        let Some((uuid, stored)) = found else {
            return Ok(json!({"result": "not found"}));
        };
        let (value, _) = api_keys::del(&stored, &key);
        // del() rewrites the value itself (`internalValue`), even to nothing.
        if let Some(field) = edit
            .model
            .get_node_by_reference_mut(&format!("user.{uuid}.apikeys"))
        {
            field.state.value = value;
        }
        edit.save_unvalidated()?;
        Ok(json!({"result": "deleted"}))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::base32;

    #[test]
    fn base32_is_rfc_4648() {
        assert_eq!(base32(b"foobar"), "MZXW6YTBOI======");
        assert_eq!(base32(&[0u8; 20]).len(), 32);
    }
}
