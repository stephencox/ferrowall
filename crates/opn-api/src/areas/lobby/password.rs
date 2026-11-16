//! Lobby: Password, ported from the legacy `system_usermanager_passwordmg.php`.
//!
//! The PHP page has no API: it reads the signed-in user from the session,
//! posts its own form, and writes `system/user` in config.xml. The port keeps
//! that behaviour behind three calls the page uses:
//!
//! - `GET /api/core/passwordmg/get`: the user, whether it is local, its
//!   language, the language list (`get_locale_list`), and whether the user may
//!   request an OTP seed (`system/user_allow_gen_token` groups).
//! - `POST /api/core/passwordmg/set` with `passwordfld0` (old), `passwordfld1`,
//!   `passwordfld2` and `language`: the POST branch of the page. Errors are
//!   PHP's `$input_errors`; success is the `savemsg` PHP redirects with.
//! - `POST /api/core/passwordmg/request_otp_seed`: the page's OTP request,
//!   answered with the same JSON the page echoes.
//!
//! A new password is hashed as `local_user_set_password` does: bcrypt cost 11,
//! or `openssl passwd -6` when the password policy asks for compliance, and
//! `pwd_changed_at` is set. `local_user_set` then syncs the account with `pw`.

use axum::response::{IntoResponse, Response};
use axum::Json;
use opn_model::{Document, Element};
use serde_json::{json, Value};

use super::super::Request;
use crate::App;

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    if (request.module, request.controller) != ("core", "passwordmg") {
        return None;
    }
    let user = crate::session_user();
    let body = match request.action {
        "get" => get(app, user.as_deref()),
        "set" if !request.is_get => set(app, user.as_deref(), request.body).await,
        "request_otp_seed" if !request.is_get => request_otp_seed(app, user.as_deref()),
        _ => return None,
    };
    Some(Json(body).into_response())
}

/// `get_locale_list()` on a release build (`vi_VN` is development only).
const LOCALES: &[(&str, &str)] = &[
    ("en_US", "English"),
    ("zh_CN", "Chinese (Simplified)"),
    ("zh_TW", "Chinese (Traditional)"),
    ("cs_CZ", "Czech"),
    ("fr_FR", "French"),
    ("de_DE", "German"),
    ("el_GR", "Greek"),
    ("it_IT", "Italian"),
    ("ja_JP", "Japanese"),
    ("ko_KR", "Korean"),
    ("no_NO", "Norwegian"),
    ("fa_IR", "Persian"),
    ("pl_PL", "Polish"),
    ("pt_BR", "Portuguese (Brazil)"),
    ("pt_PT", "Portuguese (Portugal)"),
    ("ru_RU", "Russian"),
    ("es_ES", "Spanish"),
    ("tr_TR", "Turkish"),
    ("uk_UA", "Ukrainian"),
];

fn find_user<'a>(document: &'a Document, username: &str) -> Option<&'a Element> {
    document.root.child("system")?.children_named("user").find(|user| user.child("name").map(Element::text).as_deref() == Some(username))
}

fn text(element: &Element, name: &str) -> String {
    element.child(name).map(Element::text).unwrap_or_default()
}

/// `getUserGroups($username)`: the groups that list the user's uid (or name) as member.
fn user_groups(document: &Document, username: &str) -> Vec<String> {
    let Some(system) = document.root.child("system") else { return Vec::new() };
    let uid = find_user(document, username).map(|user| text(user, "uid")).unwrap_or_default();
    system
        .children_named("group")
        .filter(|group| {
            group.children_named("member").any(|member| member.text().split(',').any(|item| item == username || (!uid.is_empty() && item == uid)))
        })
        .map(|group| text(group, "name"))
        .collect()
}

/// `$user_allow_gen_token`.
fn may_request_otp(document: &Document, username: &str) -> bool {
    let Some(allowed) = document.root.child("system").and_then(|system| system.child("user_allow_gen_token")) else { return false };
    let groups = user_groups(document, username);
    allowed.text().split(',').any(|name| groups.iter().any(|group| group == name))
}

fn get(app: &App, username: Option<&str>) -> Value {
    // A list, not a map: the crate's JSON maps sort keys, and the page keeps PHP's order.
    let languages: Vec<Value> = LOCALES.iter().map(|(code, label)| json!({"value": code, "label": label})).collect();
    let Some(username) = username else {
        return json!({"user": "", "local": false, "language": null, "languages": languages, "allow_otp": false});
    };
    let _guard = app.inner.gate.lock().expect("lock");
    let Ok(document) = crate::load_config(app) else {
        return json!({"user": username, "local": false, "language": null, "languages": languages, "allow_otp": false});
    };
    let user = find_user(&document, username);
    json!({
        "user": username,
        "local": user.is_some(),
        "language": user.map(|user| text(user, "language")),
        "languages": languages,
        "allow_otp": may_request_otp(&document, username),
    })
}

/// `Local::checkPolicy` with the `system/webgui` policy settings.
fn check_policy(webgui: Option<&Element>, username: &str, old: &str, new: &str) -> Vec<String> {
    let mut problems = Vec::new();
    let Some(webgui) = webgui else { return problems };
    let set = |name: &str| {
        let value = text(webgui, name);
        !value.is_empty() && value != "0"
    };
    if !set("enable_password_policy_constraints") {
        return problems;
    }
    if set("password_policy_length") {
        let length: usize = text(webgui, "password_policy_length").trim().parse().unwrap_or(0);
        if new.len() < length {
            problems.push(format!("Password must have at least {length} characters"));
        }
    }
    if set("password_policy_complexity") {
        let upper = new.chars().any(|ch| ch.is_ascii_uppercase());
        let lower = new.chars().any(|ch| ch.is_ascii_lowercase());
        let digit = new.chars().any(|ch| ch.is_ascii_digit());
        let special = new.chars().any(|ch| "!@#$%^&*()-_=+{};:,<.>".contains(ch));
        if old == new {
            problems.push("Current password equals new password".into());
        }
        if usize::from(upper) + usize::from(lower) + usize::from(digit) + usize::from(special) < 3 {
            problems.push("Password should contain at least 3 of the 4 different character groups (lowercase, uppercase, number, special)".into());
        } else if new.contains(username) {
            problems.push("The username may not be a part of the password".into());
        }
    }
    problems
}

fn field<'a>(body: Option<&'a Value>, name: &str) -> &'a str {
    body.and_then(|body| body.get(name)).and_then(Value::as_str).unwrap_or("")
}

async fn set(app: &App, username: Option<&str>, body: Option<&Value>) -> Value {
    let Some(username) = username else {
        return json!({"result": "failed", "input_errors": ["Sorry, you cannot change settings for a non-local user."]});
    };
    let (old, new, confirm, language) = (field(body, "passwordfld0"), field(body, "passwordfld1"), field(body, "passwordfld2"), field(body, "language"));
    let changing = !new.is_empty() || !confirm.is_empty();
    let (mut document, compliance) = {
        let _guard = app.inner.gate.lock().expect("lock");
        let document = match crate::load_config(app) {
            Ok(document) => document,
            Err(message) => return json!({"result": "failed", "input_errors": [message]}),
        };
        let webgui = document.root.child("system").and_then(|system| system.child("webgui"));
        let flag = |name: &str| webgui.map(|webgui| text(webgui, name)).is_some_and(|value| !value.is_empty() && value != "0");
        let compliance = flag("enable_password_policy_constraints") && flag("password_policy_compliance");
        (document, compliance)
    };
    let user = find_user(&document, username);
    let mut errors = Vec::new();
    if changing {
        let stored = user.map(|user| text(user, "password")).unwrap_or_default();
        if new != confirm || !crate::password::matches(&stored, old) {
            errors.push("The passwords do not match.".to_string());
        }
        if user.is_none() {
            errors.push("Sorry, you cannot change settings for a non-local user.".into());
        } else if errors.is_empty() {
            let webgui = document.root.child("system").and_then(|system| system.child("webgui"));
            errors = check_policy(webgui, username, old, new);
        }
    }
    if !errors.is_empty() {
        return json!({"result": "failed", "input_errors": errors});
    }
    if user.is_none() {
        // PHP writes nothing for a user that is not in config.xml.
        return json!({"result": "saved", "savemsg": format!("Saved settings for user \"{username}\"")});
    }
    let hash = if changing {
        match hash_password(new, compliance).await {
            Some(hash) => Some(hash),
            None => return json!({"result": "failed", "input_errors": [format!("Failed to hash password for user {username}")]}),
        }
    } else {
        None
    };
    {
        let _guard = app.inner.gate.lock().expect("lock");
        // Re-read under the lock so a concurrent save is not lost.
        document = match crate::load_config(app) {
            Ok(document) => document,
            Err(message) => return json!({"result": "failed", "input_errors": [message]}),
        };
        let Some(node) = document.root.child_mut("system").child_where_mut("user", |user| user.child("name").map(Element::text).as_deref() == Some(username)) else {
            return json!({"result": "failed", "input_errors": ["Sorry, you cannot change settings for a non-local user."]});
        };
        if !language.is_empty() {
            node.child_mut("language").set_text(language);
        } else {
            node.retain_elements(|child| child.name != "language");
        }
        if let Some(hash) = &hash {
            node.child_mut("password").set_text(hash);
            node.child_mut("pwd_changed_at").set_text(&microtime());
        }
        if let Err(message) = crate::store_config(app, &document) {
            return json!({"result": "failed", "input_errors": [message]});
        }
    }
    if hash.is_some() {
        if let Some(user) = find_user(&document, username) {
            let admin = super::dashboard::user_privileges(&document, username).iter().any(|name| name == "page-all");
            local_user_set(user, admin).await;
        }
    }
    json!({"result": "saved", "savemsg": format!("Saved settings for user \"{username}\"")})
}

/// PHP `microtime(true)` as `(string)` prints it (14 significant digits).
fn microtime() -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_secs_f64()).unwrap_or(0.0);
    let text = format!("{now:.4}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// `local_user_set_password`: `openssl passwd -6` under policy compliance,
/// else `password_hash(PASSWORD_BCRYPT, cost 11)`. Only a `$` hash is kept.
async fn hash_password(password: &str, compliance: bool) -> Option<String> {
    let password = password.to_string();
    tokio::task::spawn_blocking(move || {
        let (program, args): (&str, Vec<&str>) = if compliance {
            ("/usr/local/bin/openssl", vec!["passwd", "-6", "-stdin"])
        } else {
            ("php", vec!["-r", "echo password_hash(stream_get_contents(STDIN), PASSWORD_BCRYPT, ['cost' => 11]);"])
        };
        let hash = pipe(program, &args, password.as_bytes())?;
        let hash = hash.trim().to_string();
        hash.starts_with('$').then_some(hash)
    })
    .await
    .ok()
    .flatten()
}

fn pipe(program: &str, args: &[&str], input: &[u8]) -> Option<String> {
    use std::io::Write;
    let mut child = std::process::Command::new(program)
        .args(args)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    child.stdin.take()?.write_all(input).ok()?;
    let output = child.wait_with_output().ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).to_string())
}

/// `local_user_set($user)` without a forced password (`admin` is `userIsAdmin`): keep the system account
/// (`pw usershow`/`useradd`/`usermod`) in line with config.xml and lock or
/// unlock it. A user without a shell (other than root) has no system account.
async fn local_user_set(user: &Element, admin: bool) {
    let name = text(user, "name");
    let uid = text(user, "uid");
    let shell = text(user, "shell");
    if text(user, "password").is_empty() || (shell.is_empty() && uid != "0") {
        return;
    }
    let comment = text(user, "descr").replace([':', '!', '@'], " ");
    let disabled = !text(user, "disabled").is_empty() && text(user, "disabled") != "0";
    let expires = text(user, "expires");
    let locked_by_expiry = !expires.is_empty() && expired(&expires);
    let unlock = (!disabled && !locked_by_expiry) || uid == "0";
    let (user_shell, group, home) = if uid == "0" {
        (if shell.is_empty() { "/usr/local/sbin/opnsense-shell".to_string() } else { shell.clone() }, "wheel", "/root".to_string())
    } else {
        (if admin && !shell.is_empty() { shell.clone() } else { "/usr/sbin/nologin".to_string() }, if admin { "wheel" } else { "nobody" }, format!("/home/{name}"))
    };
    let gid = if group == "wheel" { "0" } else { "65534" };
    tokio::task::spawn_blocking(move || {
        let show = std::process::Command::new("/usr/sbin/pw").args(["usershow", "-n", &name]).output().ok();
        let attrs: Vec<String> = show
            .map(|output| String::from_utf8_lossy(&output.stdout).trim().split(':').map(str::to_string).collect())
            .unwrap_or_default();
        let operation = if attrs.len() < 10 || attrs[0] != name {
            Some("useradd")
        } else if attrs[1] == "*" && attrs[2] == uid && attrs[3] == gid && attrs[7] == comment && attrs[8] == home && attrs[9] == user_shell {
            None
        } else {
            Some("usermod")
        };
        if let Some(operation) = operation {
            let mut args = vec![operation.to_string()];
            if operation == "useradd" {
                args.extend(["-m", "-k", "/usr/share/skel", "-o"].map(String::from));
            }
            args.extend(["-q", "-u", &uid, "-n", &name, "-g", group, "-s", &user_shell, "-d", &home, "-c", &comment, "-H", "0"].map(String::from));
            let _ = pipe("/usr/sbin/pw", &args.iter().map(String::as_str).collect::<Vec<_>>(), b"*");
        }
        let _ = std::process::Command::new("/usr/sbin/pw").args([if unlock { "unlock" } else { "lock" }, &name]).output();
    })
    .await
    .ok();
}

/// `strtotime('-1 day') > strtotime(date('m/d/Y', strtotime($expires)))` for an `m/d/Y` date.
fn expired(expires: &str) -> bool {
    let parts: Vec<i64> = expires.split('/').filter_map(|part| part.trim().parse().ok()).collect();
    let [month, day, year] = parts[..] else { return false };
    let days = days_from_civil(year, month, day);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_secs() as i64).unwrap_or(0);
    now - 86400 > days * 86400
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let yoe = year - era * 400;
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// The OTP branch: a new 20-byte base32 seed when the user may request one.
fn request_otp_seed(app: &App, username: Option<&str>) -> Value {
    let failed = json!({"status": "failed"});
    let Some(username) = username else { return failed };
    let _guard = app.inner.gate.lock().expect("lock");
    let Ok(mut document) = crate::load_config(app) else { return failed };
    if find_user(&document, username).is_none() || !may_request_otp(&document, username) {
        return failed;
    }
    let Some(seed) = random_bytes(20).map(|bytes| base32(&bytes)) else { return failed };
    let hostname = document.root.child("system").map(|system| text(system, "hostname")).unwrap_or_default();
    let Some(node) = document.root.child_mut("system").child_where_mut("user", |user| user.child("name").map(Element::text).as_deref() == Some(username)) else {
        return failed;
    };
    node.child_mut("otp_seed").set_text(&seed);
    if crate::store_config(app, &document).is_err() {
        return failed;
    }
    let url = format!(
        "otpauth://totp/{username}@{}?secret={seed}&issuer=OPNsense&image=https://docs.opnsense.org/_static/favicon.png",
        html_escape(&hostname)
    );
    json!({"otp_seed": seed, "otp_seed_url": url, "status": "ok"})
}

fn random_bytes(count: usize) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut bytes = vec![0u8; count];
    std::fs::File::open("/dev/urandom").ok()?.read_exact(&mut bytes).ok()?;
    Some(bytes)
}

/// RFC 4648 base32 with padding, as `Base32\Base32::encode`.
fn base32(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let mut out = String::new();
    for chunk in bytes.chunks(5) {
        let mut buffer = [0u8; 5];
        buffer[..chunk.len()].copy_from_slice(chunk);
        let number = buffer.iter().fold(0u64, |acc, byte| (acc << 8) | u64::from(*byte));
        let symbols = (chunk.len() * 8).div_ceil(5);
        for index in 0..8 {
            if index < symbols {
                out.push(ALPHABET[((number >> (35 - index * 5)) & 31) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// `htmlspecialchars` on the hostname, as the PHP page does.
fn html_escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;").replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{send, send_as, uuid_nonce};
    use opn_model::Model;

    fn app_with(config: &str) -> (App, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("opn-lobby-password-{}", uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.xml");
        std::fs::write(&path, config).unwrap();
        (App::new(path.clone(), Model::parse("<model><mount>//OPNsense/cron</mount><items/></model>").unwrap()), path)
    }

    const CONFIG: &str = r#"<opnsense><system><hostname>fw</hostname><user_allow_gen_token>otp</user_allow_gen_token><group><name>otp</name><member>2000</member></group><webgui><protocol>https</protocol></webgui><user><uid>2000</uid><name>agent-lobby-test</name><password>old-secret</password><language>de_DE</language><otp_seed/></user></system></opnsense>"#;

    async fn sign_in(app: &App) -> String {
        let login = send(app, "POST", "/api/core/auth/login", r#"{"username":"agent-lobby-test","password":"old-secret"}"#).await;
        login["token"].as_str().unwrap().to_string()
    }

    #[tokio::test]
    async fn get_reports_the_signed_in_user_language_and_otp_right() {
        let (app, _) = app_with(CONFIG);
        let token = sign_in(&app).await;
        let body = send_as(&app, "GET", "/api/core/passwordmg/get", "", Some(&token)).await;
        assert_eq!(body["user"], "agent-lobby-test");
        assert_eq!(body["local"], true);
        assert_eq!(body["language"], "de_DE");
        assert_eq!(body["allow_otp"], true);
        assert_eq!(body["languages"][0], json!({"value": "en_US", "label": "English"}), "English first, as get_locale_list");
        assert!(!body["languages"].as_array().unwrap().iter().any(|item| item["value"] == "vi_VN"), "development-only locale");
        let anonymous = send(&app, "GET", "/api/core/passwordmg/get", "").await;
        assert_eq!(anonymous["local"], false);
    }

    #[tokio::test]
    async fn wrong_old_password_or_mismatch_is_refused_and_nothing_is_written() {
        let (app, path) = app_with(CONFIG);
        let token = sign_in(&app).await;
        let before = std::fs::read_to_string(&path).unwrap();
        for body in [
            r#"{"passwordfld0":"wrong","passwordfld1":"n3w-Secret!","passwordfld2":"n3w-Secret!","language":""}"#,
            r#"{"passwordfld0":"old-secret","passwordfld1":"n3w-Secret!","passwordfld2":"other","language":""}"#,
        ] {
            let reply = send_as(&app, "POST", "/api/core/passwordmg/set", body, Some(&token)).await;
            assert_eq!(reply, json!({"result": "failed", "input_errors": ["The passwords do not match."]}));
        }
        assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
    }

    #[tokio::test]
    async fn language_alone_is_saved_and_an_empty_choice_removes_it() {
        let (app, path) = app_with(CONFIG);
        let token = sign_in(&app).await;
        let reply = send_as(&app, "POST", "/api/core/passwordmg/set", r#"{"passwordfld0":"","passwordfld1":"","passwordfld2":"","language":"fr_FR"}"#, Some(&token)).await;
        assert_eq!(reply, json!({"result": "saved", "savemsg": "Saved settings for user \"agent-lobby-test\""}));
        let saved = Document::load_file(&path).unwrap();
        assert_eq!(text(find_user(&saved, "agent-lobby-test").unwrap(), "language"), "fr_FR");
        assert_eq!(text(find_user(&saved, "agent-lobby-test").unwrap(), "password"), "old-secret", "no password change without new fields");
        send_as(&app, "POST", "/api/core/passwordmg/set", r#"{"passwordfld0":"","passwordfld1":"","passwordfld2":"","language":""}"#, Some(&token)).await;
        let saved = Document::load_file(&path).unwrap();
        assert!(find_user(&saved, "agent-lobby-test").unwrap().child("language").is_none());
    }

    #[test]
    fn policy_matches_local_check_policy() {
        let webgui = Document::parse("<webgui><enable_password_policy_constraints>1</enable_password_policy_constraints><password_policy_length>10</password_policy_length><password_policy_complexity>1</password_policy_complexity></webgui>").unwrap();
        assert_eq!(
            check_policy(Some(&webgui.root), "ada", "x", "short"),
            ["Password must have at least 10 characters", "Password should contain at least 3 of the 4 different character groups (lowercase, uppercase, number, special)"]
        );
        assert_eq!(check_policy(Some(&webgui.root), "ada", "x", "Longer-ada-pass1"), ["The username may not be a part of the password"]);
        assert_eq!(check_policy(Some(&webgui.root), "ada", "Same-Pass-123", "Same-Pass-123"), ["Current password equals new password"]);
        assert!(check_policy(None, "ada", "x", "y").is_empty());
    }

    #[tokio::test]
    async fn otp_seed_needs_an_allowed_group() {
        let (app, path) = app_with(CONFIG);
        let token = sign_in(&app).await;
        let reply = send_as(&app, "POST", "/api/core/passwordmg/request_otp_seed", "{}", Some(&token)).await;
        assert_eq!(reply["status"], "ok");
        let seed = reply["otp_seed"].as_str().unwrap();
        assert_eq!(seed.len(), 32);
        assert!(reply["otp_seed_url"].as_str().unwrap().starts_with(&format!("otpauth://totp/agent-lobby-test@fw?secret={seed}&issuer=OPNsense")));
        assert_eq!(text(find_user(&Document::load_file(&path).unwrap(), "agent-lobby-test").unwrap(), "otp_seed"), seed);
        let (app, _) = app_with(&CONFIG.replace("<user_allow_gen_token>otp</user_allow_gen_token>", ""));
        let token = sign_in(&app).await;
        assert_eq!(send_as(&app, "POST", "/api/core/passwordmg/request_otp_seed", "{}", Some(&token)).await, json!({"status": "failed"}));
    }

    #[test]
    fn base32_and_expiry() {
        assert_eq!(base32(b"foobar"), "MZXW6YTBOI======");
        assert_eq!(base32(b"fooba"), "MZXW6YTB");
        assert!(expired("01/01/2000"));
        assert!(!expired("01/01/2999"));
        assert_eq!(days_from_civil(1970, 1, 1), 0);
    }
}
