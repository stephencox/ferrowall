//! A server as the HTTP recordings saw the stock GUI: the recorded MVC tree, the lab config
//! with the users `limited`, `readonly` and `deutsch` and an API key for root and for
//! `limited` (as tools/goldens/http_setup.php adds them on the throwaway VM), OPNsense's
//! German catalog, a UI page and a private session store.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine;
use bytes::Bytes;
use ferrowall_api::auth::password;
use ferrowall_api::backend::Configd;
use ferrowall_api::guard::state::Guard;
use ferrowall_api::mvc::router::Endpoints;
use ferrowall_api::mvc::session::SessionStore;
use ferrowall_api::read_cache::ReadCache;
use ferrowall_api::{router, AppState, Router};
use http_body_util::{BodyExt, Full};
use hyper::Request;
use serde_json::Value;

pub const LIMITED_PASSWORD: &str = "limited-pw-1";
pub const ROOT_PASSWORD: &str = "opnsense";

pub fn testdata(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("testdata")
        .join(path)
}

pub fn recording(name: &str) -> Value {
    let text = std::fs::read_to_string(testdata(&format!("http/{name}.json"))).unwrap();
    serde_json::from_str(&text).unwrap()
}

pub fn case(name: &str) -> Value {
    let text = std::fs::read_to_string(testdata("http/cases.json")).unwrap();
    let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
    cases
        .into_iter()
        .find(|case| case["name"] == name)
        .unwrap_or_else(|| panic!("no case {name}"))
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// A test's answerer for actions its fixed answers can't name (a call's own input path).
pub type Handler = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

/// What the fake configd was sent, and the answers a test gives it for particular actions.
#[derive(Clone, Default)]
pub struct FakeConfigd {
    sent: Arc<Mutex<Vec<String>>>,
    answers: Arc<Mutex<HashMap<String, String>>>,
    handlers: Arc<Mutex<Vec<Handler>>>,
    /// How long configd takes over each answer, in milliseconds.
    delay: Arc<AtomicU64>,
    /// The actions being answered now, and the most there were at once.
    answering: Arc<Mutex<(usize, usize)>>,
}

impl FakeConfigd {
    /// Every action sent so far, in order, as configd received it.
    pub fn sent(&self) -> Vec<String> {
        self.sent.lock().unwrap().clone()
    }

    /// Answers `action` with `answer` from now on.
    pub fn answer(&self, action: &str, answer: &str) {
        self.answers
            .lock()
            .unwrap()
            .insert(action.to_string(), answer.to_string());
    }

    /// Asks `handler` about every action without a fixed answer; it answers or passes
    /// (`None`), run while the caller waits, so it sees what the call left on disk.
    pub fn handle(&self, handler: impl Fn(&str) -> Option<String> + Send + Sync + 'static) {
        self.handlers.lock().unwrap().push(Arc::new(handler));
    }

    /// Takes `millis` over every answer from now on, each action on its own. Setting a delay
    /// starts the count of [`FakeConfigd::most_at_once`] again; ending one (`0`) keeps it.
    pub fn delay(&self, millis: u64) {
        self.delay.store(millis, Ordering::SeqCst);
        if millis > 0 {
            let mut answering = self.answering.lock().unwrap();
            answering.1 = answering.0;
        }
    }

    /// The most actions answered at once since a delay was last set.
    pub fn most_at_once(&self) -> usize {
        self.answering.lock().unwrap().1
    }

    /// The answer to `action`: the test's own, else the recording's, else what configd
    /// answers to a script or to an action it doesn't know.
    fn answer_to(&self, action: &str, recorded: &Path, scripts: &[String]) -> String {
        // An answer given for the action as configctl takes it (no quotes) fits the
        // quoted one configdpRun() sends too.
        let given = {
            let answers = self.answers.lock().unwrap();
            answers
                .get(action)
                .or_else(|| answers.get(&action.replace('\'', "")))
                .cloned()
        };
        let handlers: Vec<Handler> = self.handlers.lock().unwrap().clone();
        let given = given.or_else(|| handlers.iter().find_map(|handler| handler(action)));
        given.unwrap_or_else(|| {
            std::fs::read_to_string(recorded.join(format!("{}.json", action.replace(' ', "_"))))
                .unwrap_or_else(|_| {
                    if is_script_action(scripts, action) {
                        "OK\n".to_string()
                    } else {
                        "Action not allowed or missing\n".to_string()
                    }
                })
        })
    }
}

/// configd answering a test's own answers first, else from the model crate's recordings of
/// `configctl -- <action>`, else `OK` for a `type:script` action (which configd answers so
/// when its script succeeds).
fn fake_configd(socket: &Path) -> FakeConfigd {
    use std::io::{Read, Write};
    let listener = std::os::unix::net::UnixListener::bind(socket).unwrap();
    let recorded =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../ferrowall-model/testdata/configd");
    let scripts: Vec<String> = serde_json::from_str(
        &std::fs::read_to_string(recorded.join("script_actions.json")).unwrap(),
    )
    .unwrap();
    let fake = FakeConfigd::default();
    let seen = fake.clone();
    let scripts = Arc::new(scripts);
    std::thread::spawn(move || {
        // Each connection on its own thread, as configd serves them.
        for stream in listener.incoming().flatten() {
            let (seen, recorded, scripts) = (seen.clone(), recorded.clone(), Arc::clone(&scripts));
            std::thread::spawn(move || {
                let mut stream = stream;
                let mut buffer = [0u8; 4096];
                let length = stream.read(&mut buffer).unwrap_or(0);
                let action = String::from_utf8_lossy(&buffer[..length]).into_owned();
                seen.sent.lock().unwrap().push(action.clone());
                let answer = seen.answer_to(&action, &recorded, &scripts);
                {
                    let mut answering = seen.answering.lock().unwrap();
                    answering.0 += 1;
                    answering.1 = answering.1.max(answering.0);
                }
                std::thread::sleep(Duration::from_millis(seen.delay.load(Ordering::SeqCst)));
                let _ = stream.write_all(format!("{answer}\0\0\0").as_bytes());
                seen.answering.lock().unwrap().0 -= 1;
            });
        }
    });
    fake
}

/// Whether configd runs `action` (its parameters after the action's own words, quotes
/// dropped) as a script.
fn is_script_action(scripts: &[String], action: &str) -> bool {
    let words: Vec<&str> = action
        .split_whitespace()
        .map(|word| word.trim_matches('\''))
        .collect();
    (1..=words.len()).any(|count| {
        scripts
            .iter()
            .any(|script| *script == words[..count].join(" "))
    })
}

pub struct Lab {
    pub dir: tempfile::TempDir,
    pub router: Router,
    pub state: Arc<AppState>,
    /// `key:secret` for root and for `limited`.
    pub root_key: String,
    pub limited_key: String,
    pub configd: FakeConfigd,
    /// The read cache's clock, in milliseconds from the lab's start: it stands still until a
    /// test moves it.
    clock: Arc<AtomicU64>,
}

impl Lab {
    /// Moves the read cache's clock on by `millis`.
    pub fn advance(&self, millis: u64) {
        self.clock.fetch_add(millis, Ordering::SeqCst);
    }
}

/// A local user signing in with `LIMITED_PASSWORD`, with `fields` besides.
fn add_user(system: &mut ferrowall_model::Element, fields: &[(&str, &str)]) {
    let user = system.append_element("user");
    // A fixed uuid from the uid, as every stored user has one.
    let uid = fields
        .iter()
        .find(|(name, _)| *name == "uid")
        .map_or("0", |(_, uid)| *uid);
    user.set_attr("uuid", format!("a1b2c3d4-0000-4000-8000-00000000{uid:0>4}"));
    user.append_element("scope").set_text("user");
    user.append_element("password")
        .set_text(&password::hash(LIMITED_PASSWORD, false));
    for (name, value) in fields {
        user.append_element(name).set_text(value);
    }
}

/// The lab config with the users and API keys the recordings saw, written into `dir`: its
/// path and the `key:secret` of root's and `limited`'s keys.
fn write_config(dir: &Path) -> (PathBuf, String, String) {
    let lab = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../ferrowall-model/testdata/xml/lab.in.xml");
    let mut doc = ferrowall_model::Document::parse(&std::fs::read_to_string(lab).unwrap()).unwrap();
    let key = |name: &str| (format!("KEY{name}"), format!("SECRET{name}"));
    let (root_key, root_secret) = key("ROOT");
    let (limited_key, limited_secret) = key("LIMITED");
    let system = doc.root.child_mut("system").unwrap();
    let root = system
        .elements_mut()
        .find(|node| {
            node.name == "user"
                && node
                    .child("name")
                    .map(ferrowall_model::Element::text)
                    .as_deref()
                    == Some("root")
        })
        .unwrap();
    // The lab's root has an empty <apikeys/> already.
    let stored = format!(
        "{root_key}|{}",
        password::sha_crypt(&root_secret, "$6$").unwrap()
    );
    match root.child_mut("apikeys") {
        Some(apikeys) => apikeys.set_text(&stored),
        None => root.append_element("apikeys").set_text(&stored),
    }
    let limited_keys = format!(
        "{limited_key}|{}",
        password::sha_crypt(&limited_secret, "$6$").unwrap()
    );
    // As tools/goldens/http_setup.php adds them on the VM: limited, readonly, deutsch,
    // numbered from 2000.
    add_user(
        system,
        &[
            ("name", "limited"),
            ("uid", "2000"),
            ("priv", "page-diagnostics-backup-restore"),
            ("apikeys", &limited_keys),
        ],
    );
    add_user(
        system,
        &[
            ("name", "readonly"),
            ("uid", "2001"),
            ("priv", "page-all,user-config-readonly"),
        ],
    );
    add_user(
        system,
        &[
            ("name", "deutsch"),
            ("uid", "2002"),
            ("priv", "page-diagnostics-backup-restore,page-system-cron"),
            ("language", "de_DE"),
        ],
    );
    let config = dir.join("config.xml");
    std::fs::write(&config, doc.to_xml()).unwrap();
    (
        config,
        format!("{root_key}:{root_secret}"),
        format!("{limited_key}:{limited_secret}"),
    )
}

/// Each model's PHP class declaration, as the throwaway VM has it: ConfigMaintenance maps
/// the models whose class extends BaseModel.
fn write_model_classes(models: &Path) {
    let recorded: Value = serde_json::from_str(
        &std::fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../ferrowall-model/testdata/goldens/defaults.php.json"),
        )
        .unwrap(),
    )
    .unwrap();
    for (path, declaration) in recorded["classes"].as_object().unwrap() {
        let file = models.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(
            file,
            format!("<?php\n\n{}\n{{\n}}\n", declaration.as_str().unwrap()),
        )
        .unwrap();
    }
}

/// A shell script at `path`, executable.
fn executable(path: &Path, script: &str) {
    std::fs::write(path, script).unwrap();
    std::fs::set_permissions(
        path,
        <std::fs::Permissions as std::os::unix::fs::PermissionsExt>::from_mode(0o755),
    )
    .unwrap();
}

/// The lab's MVC tree: the recorded app, the marker files and the models with their classes.
fn app_tree(dir: &Path) -> PathBuf {
    let app = dir.join("app");
    copy_tree(&testdata("app"), &app);
    // Only whether these exist counts: UI pages resolve to controller files, and the two
    // menu collectors run where their Menu.php is.
    for marker in [
        "controllers/OPNsense/Core/FirmwareController.php",
        "controllers/OPNsense/Core/LicenseController.php",
        "controllers/OPNsense/Diagnostics/FirewallController.php",
        "models/OPNsense/Interfaces/Menu/Menu.php",
        "models/OPNsense/Firewall/Menu/Menu.php",
        "models/OPNsense/Core/Menu/Menu.php",
    ] {
        std::fs::write(app.join(marker), "").unwrap();
    }
    // The model XML, from the model crate's recording of the installed models.
    copy_tree(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../ferrowall-model/testdata/models"),
        &app.join("models"),
    );
    write_model_classes(&app.join("models"));
    app
}

/// The lab, its API answering `extra` routes besides ferrowall's own.
pub fn lab_with(extra: &[(&str, &str, &str, ferrowall_api::mvc::router::Handler)]) -> Lab {
    // No tracked files and no verified version: nothing is changed, every page writes.
    lab_built(extra, |dir, version| {
        Guard::new(dir.join("guard"), version.to_path_buf(), &[])
    })
}

/// The lab with the update guard `make` builds in its directory (given the lab's directory
/// and version file).
pub fn lab_guarded(make: impl FnOnce(&Path, &Path) -> Guard) -> Lab {
    lab_built(&[], make)
}

fn lab_built(
    extra: &[(&str, &str, &str, ferrowall_api::mvc::router::Handler)],
    make: impl FnOnce(&Path, &Path) -> Guard,
) -> Lab {
    let dir = tempfile::tempdir().unwrap();
    let app = app_tree(dir.path());
    let www = dir.path().join("www");
    std::fs::create_dir_all(&www).unwrap();
    let ui = dir.path().join("ui");
    std::fs::create_dir_all(&ui).unwrap();
    std::fs::write(
        ui.join("index.html"),
        "<!doctype html><meta name=\"csrf-token\" content=\"\"><title>ui</title>",
    )
    .unwrap();

    let (config, root_key, limited_key) = write_config(dir.path());

    let configd = dir.path().join("configd.socket");
    let fake = fake_configd(&configd);
    let mut state = AppState::new(app, config, Some(ui), false, Configd::new(&configd));
    state.www_dir = www;
    // The dashboard's widgets: 26.7.10's metadata and an empty file per module it names.
    state.widgets_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/widgets");
    state.config_default = dir.path().join("factory.xml");
    // pluginctl, as a script logging each hook it is asked for, failing the one named in
    // `pluginctl.fail`; `-X` lists the throwaway VM's sync areas.
    let pluginctl = dir.path().join("pluginctl");
    executable(
        &pluginctl,
        &format!(
            "#!/bin/sh\n[ \"$1\" = -X ] && exec cat '{areas}'\necho \"$2\" >> '{log}'\n[ -f '{fail}' ] && [ \"$(cat '{fail}')\" = \"$2\" ] && exit 1\nexit 0\n",
            areas = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("testdata/backup/pluginctl-X.json")
                .display(),
            log = dir.path().join("pluginctl.log").display(),
            fail = dir.path().join("pluginctl.fail").display(),
        ),
    );
    state.pluginctl = pluginctl;
    // getent, knowing 127.0.0.1 only, as the throwaway's /etc/hosts does without DNS.
    let getent = dir.path().join("getent");
    executable(
        &getent,
        "#!/bin/sh\n[ \"$1 $2\" = 'hosts 127.0.0.1' ] && echo '127.0.0.1         localhost localhost.my.domain' && exit 0\nexit 2\n",
    );
    state.getent = getent;
    // /boot/kernel with the modules the Miscellaneous page looks for.
    let kernel = dir.path().join("kernel");
    std::fs::create_dir_all(&kernel).unwrap();
    for module in ["hifn", "padlock", "qat", "safe", "amdtemp", "coretemp"] {
        std::fs::write(kernel.join(format!("{module}.ko")), "").unwrap();
    }
    state.kernel_dir = kernel;
    // /dev with the throwaway VM's serial port entries (`ls /dev/cua*` on the guest).
    let dev = dir.path().join("dev");
    std::fs::create_dir_all(&dev).unwrap();
    for port in ["cuau0", "cuau0.init", "cuau0.lock"] {
        std::fs::write(dev.join(port), "").unwrap();
    }
    state.dev_dir = dev;
    // The contrib files the guest has (mobile providers, the country names).
    state.contrib_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/contrib");
    // The guest's wireless regulatory data.
    state.regdomain = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/regdomain.xml");
    // The core's version file, the throwaway VM's.
    let version =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/firmware/version-core.json");
    state.guard = make(dir.path(), &version);
    state.version_file = version;
    // The crash reporter's files, none there to begin with, and the VM's kernel version.
    state.crash_dir = dir.path().join("crash");
    state.php_errors_log = dir.path().join("PHP_errors.log");
    state.dmesg_boot = dir.path().join("dmesg.boot");
    state.uname_version = "FreeBSD 15.1-RELEASE-p8 stable/26.7-n284369-650e2eeef125 SMP".into();
    let themes = dir.path().join("themes");
    std::fs::create_dir_all(themes.join("opnsense")).unwrap();
    state.themes_dir = themes;
    // php_uname() on the throwaway VM the recordings came from.
    state.uname = ("FreeBSD".into(), "15.1-RELEASE-p8".into());
    state.system = ferrowall_model::fields::SystemFiles::at(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../ferrowall-model/testdata/system"),
    )
    .with_trust_dir(dir.path().join("trust"))
    // `/tmp`: Autoconf's files, and what the routes leave for their apply.
    .with_tmp_dir(dir.path().join("tmp"));
    std::fs::create_dir_all(dir.path().join("tmp")).unwrap();
    state.sessions = SessionStore::new(dir.path().join("sessions"));
    // The throwaway VM's zone.
    state.zone = jiff::tz::TimeZone::UTC;
    state.locale_dir =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../ferrowall-model/testdata/locale");
    let clock = Arc::new(AtomicU64::new(0));
    let start = Instant::now();
    let now = Arc::clone(&clock);
    state.reads = ReadCache::new(
        Duration::from_secs(5),
        Arc::new(move || start + Duration::from_millis(now.load(Ordering::SeqCst))),
    );
    let state = Arc::new(state);
    let mut api: Endpoints = ferrowall_api::endpoints();
    for (module, controller, action, handler) in extra {
        api.route(module, controller, action, *handler);
    }
    Lab {
        router: router(Arc::clone(&state), api),
        state,
        root_key,
        limited_key,
        configd: fake,
        clock,
        dir,
    }
}

#[derive(Debug)]
pub struct Answer {
    pub status: u16,
    /// Every header, by its lowercase name.
    pub headers: Vec<(String, String)>,
    pub content_type: Option<String>,
    pub location: Option<String>,
    pub cookies: Vec<String>,
    pub body: String,
    /// The body's bytes (a download).
    pub raw: Vec<u8>,
}

impl Answer {
    /// The session id this answer's cookie sets, if any.
    pub fn session_cookie(&self) -> Option<String> {
        self.cookies
            .iter()
            .find_map(|cookie| cookie.strip_prefix("ferrowall_session="))
            .map(|rest| rest.split(';').next().unwrap_or("").to_string())
            .filter(|id| !id.is_empty())
    }
}

pub async fn send(
    router: &Router,
    method: &str,
    uri: &str,
    headers: &[(&str, String)],
    body: &str,
) -> Answer {
    let mut request = Request::builder().method(method).uri(uri);
    // `localhost`, unless the caller names its own.
    if !headers
        .iter()
        .any(|(name, _)| name.eq_ignore_ascii_case("host"))
    {
        request = request.header("host", "localhost");
    }
    for (name, value) in headers {
        request = request.header(*name, value);
    }
    let request = request
        .body(Full::new(Bytes::from(body.to_string())))
        .unwrap();
    answer(router, request, "127.0.0.1:50000".parse().unwrap()).await
}

/// The answer to a request built by the caller, from `remote`: for requests `send` can't make,
/// such as HTTP/2's (an absolute URI and no `Host`).
pub async fn answer(router: &Router, request: Request<Full<Bytes>>, remote: SocketAddr) -> Answer {
    let response = router.handle(request, remote).await;
    let header = |name: &str| {
        response
            .headers()
            .get(name)
            .map(|value| value.to_str().unwrap().to_string())
    };
    let (status, content_type, location) = (
        response.status().as_u16(),
        header("content-type"),
        header("location"),
    );
    let cookies = response
        .headers()
        .get_all("set-cookie")
        .iter()
        .map(|value| value.to_str().unwrap().to_string())
        .collect();
    let headers = response
        .headers()
        .iter()
        .map(|(name, value)| {
            (
                name.as_str().to_string(),
                value.to_str().unwrap_or_default().to_string(),
            )
        })
        .collect();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    Answer {
        status,
        headers,
        content_type,
        location,
        cookies,
        body: String::from_utf8_lossy(&body).into_owned(),
        raw: body.to_vec(),
    }
}

/// The login page's CSRF field (name, value) and session id.
pub async fn login_form(router: &Router) -> (String, String, String) {
    let page = send(router, "GET", "/", &[], "").await;
    let field =
        regex::Regex::new(r#"<input type="hidden" name="([^"]*)" value="([^"]*)""#).unwrap();
    let captures = field
        .captures(&page.body)
        .expect("a CSRF field on the login page");
    (
        captures[1].to_string(),
        captures[2].to_string(),
        page.session_cookie().expect("a session cookie"),
    )
}

/// Signs in through the login form: the new session's id and its CSRF token.
pub async fn sign_in(router: &Router, user: &str, password: &str) -> (String, String) {
    let (field, token, session) = login_form(router).await;
    let body = format!("usernamefld={user}&passwordfld={password}&login=1&{field}={token}");
    let answer = send(
        router,
        "POST",
        "/",
        &[
            ("cookie", format!("ferrowall_session={session}")),
            ("content-type", "application/x-www-form-urlencoded".into()),
        ],
        &body,
    )
    .await;
    assert_eq!(answer.status, 302, "signing in as {user}: {answer:?}");
    (
        answer.session_cookie().expect("a new session id at login"),
        token,
    )
}

pub fn basic(key: &str) -> String {
    format!(
        "Basic {}",
        base64::engine::general_purpose::STANDARD.encode(key)
    )
}

/// Generated uuids, as http.sh masks them in its recordings.
pub fn mask(text: &str) -> String {
    let uuids =
        regex::Regex::new("[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}")
            .unwrap();
    // As http.sh masks crypt() and Argon2 hashes in the recordings.
    let hashes =
        regex::Regex::new(r#"\$(?:2[aby]|6|5|1|argon2i|argon2id)\$(?:\\.|[^"\\;\s<])+"#).unwrap();
    let text = uuids.replace_all(text, "<uuid>");
    hashes.replace_all(&text, "<hash>").into_owned()
}

/// The rules' audit (26.7.10's JsonAuditField), which holds when and from where a rule was
/// saved: each base64 `audit`/`created` blob decoded, and in it and in the structured audit
/// the times, their dates and the client address after `user@` masked, so the rest (who,
/// what, the note, which of created/updated) is still compared.
pub fn audit_masked(text: &str) -> String {
    use base64::Engine;
    let blob = regex::Regex::new(r#""(audit|created)":"([A-Za-z0-9+/=\\]{16,})""#).unwrap();
    let decoded = blob.replace_all(text, |found: &regex::Captures| {
        let raw = found[2].replace("\\/", "/");
        match base64::engine::general_purpose::STANDARD.decode(raw.as_bytes()) {
            Ok(bytes) => format!(
                "\"{}\":\"<base64 {}>\"",
                &found[1],
                String::from_utf8_lossy(&bytes).replace('"', "'")
            ),
            Err(_) => found[0].to_string(),
        }
    });
    let time = regex::Regex::new(r#"(['"]%?time['"]:\s*['"])[0-9][0-9.: -]*(['"])"#).unwrap();
    let addr = regex::Regex::new(r#"(['"]username['"]:\s*['"][^'"@]*)@[0-9A-Fa-f.:]+"#).unwrap();
    let text = time.replace_all(&decoded, "${1}<time>${2}");
    addr.replace_all(&text, "${1}@<addr>").into_owned()
}

/// Sends the recorded cases `wanted` picks, in recording order, each as its client (root,
/// `limited`, `readonly` or `deutsch`), with the uuids the adds answered put into later paths as
/// http.sh does, and checks each answer against the stock GUI's. Returns how many ran.
pub async fn replay(lab: &Lab, wanted: impl Fn(&str) -> bool) -> usize {
    replay_masked(lab, wanted, |text| text.to_string()).await
}

/// `replay()` with `extra` applied to both answers first, for values that change with time.
pub async fn replay_masked(
    lab: &Lab,
    wanted: impl Fn(&str) -> bool,
    extra: impl Fn(&str) -> String,
) -> usize {
    replay_guided(lab, wanted, extra, |_| {}).await
}

/// `replay()`, a `guest` case (a step on the VM) running `on_guest` with its name: the
/// test's own equivalent of that step, the uuids made before it kept for what follows.
pub async fn replay_with_guests(
    lab: &Lab,
    wanted: impl Fn(&str) -> bool,
    on_guest: impl FnMut(&str),
) -> usize {
    replay_guided(lab, wanted, |text| text.to_string(), on_guest).await
}

/// configd's answer on the VM to `action` from this point of the sequence on, as `case`
/// recorded it.
fn set_answer(lab: &Lab, case: &Value, action: &str, php: &Value, made: &[String]) {
    let mut action = action.to_string();
    for (index, uuid) in made.iter().enumerate() {
        action = action.replace(&format!("{{uuid{index}}}"), uuid);
    }
    let body = php["body"].as_str().unwrap();
    // `exact`: PHP's own answer, asked through its Backend (`php`), kept whole;
    // configctl's printing adds or drops line ends.
    let body = if case["exact"] == true {
        body
    } else {
        body.trim_end()
    };
    lab.configd.answer(&action, body);
    // A change on the box shows within the read cache's 5 s.
    lab.advance(5000);
}

/// Sends the recorded request `case` as its client (`session` and CSRF token), with the uuids
/// the adds answered (`made`) put into its path and body as http.sh does.
async fn send_case(lab: &Lab, case: &Value, session: &(String, String), made: &[String]) -> Answer {
    let (session, token) = session;
    let mut headers = vec![
        ("cookie", format!("ferrowall_session={session}")),
        ("x-csrftoken", token.clone()),
    ];
    let method = case["method"].as_str().unwrap();
    let mut body = case["body"].as_str().unwrap_or("{}").to_string();
    for (index, uuid) in made.iter().enumerate() {
        body = body.replace(&format!("{{uuid{index}}}"), uuid);
    }
    let sends_body = case.get("body").is_some() || method == "POST";
    if sends_body {
        // The case's own content type, as http.sh sends it.
        let content_type = case["content_type"].as_str().unwrap_or("application/json");
        headers.push(("content-type", content_type.into()));
    }
    let mut path = case["path"].as_str().unwrap().to_string();
    for (index, uuid) in made.iter().enumerate() {
        path = path.replace(&format!("{{uuid{index}}}"), uuid);
    }
    send(
        &lab.router,
        method,
        &path,
        &headers,
        if sends_body { &body } else { "" },
    )
    .await
}

/// Checks `ours`, the answer to the recorded request `case`, against the stock GUI's,
/// `extra` applied to both.
fn check_case(case: &Value, ours: &Answer, extra: impl Fn(&str) -> String) {
    let name = case["name"].as_str().unwrap();
    let php = recording(name);
    assert_eq!(
        serde_json::json!(ours.status),
        php["status"],
        "{name}: status"
    );
    assert_eq!(
        ours.content_type.as_deref(),
        php["content_type"].as_str(),
        "{name}: content type"
    );
    if case["zip"] == true {
        // A zip download, as http.sh records it: its members' names.
        assert_eq!(
            serde_json::json!(zip_names(&ours.raw)),
            php["body"],
            "{name}: zip members"
        );
        return;
    }
    assert_eq!(
        audit_masked(&extra(&mask(&ours.body))),
        audit_masked(&extra(php["body"].as_str().unwrap())),
        "{name}: body"
    );
}

/// The recorded cases, in recording order.
fn cases() -> Vec<Value> {
    serde_json::from_str(&std::fs::read_to_string(testdata("http/cases.json")).unwrap()).unwrap()
}

/// `replay_masked()` and `replay_with_guests()` together.
pub async fn replay_guided(
    lab: &Lab,
    wanted: impl Fn(&str) -> bool,
    extra: impl Fn(&str) -> String,
    mut on_guest: impl FnMut(&str),
) -> usize {
    let mut sessions = HashMap::new();
    for (client, user, password) in [
        ("root", "root", ROOT_PASSWORD),
        ("limited", "limited", LIMITED_PASSWORD),
        ("readonly", "readonly", LIMITED_PASSWORD),
        ("deutsch", "deutsch", LIMITED_PASSWORD),
    ] {
        sessions.insert(client, sign_in(&lab.router, user, password).await);
    }
    let mut made: Vec<String> = Vec::new();
    let mut checked = 0;
    for case in cases()
        .iter()
        .filter(|case| wanted(case["name"].as_str().unwrap()))
    {
        let name = case["name"].as_str().unwrap();
        // A step on the VM: the test sets up its own equivalent.
        if case.get("guest").is_some() {
            on_guest(name);
            continue;
        }
        if let Some(action) = case["configd"].as_str() {
            set_answer(lab, case, action, &recording(name), &made);
            continue;
        }
        let session = &sessions[case["client"].as_str().unwrap_or("root")];
        let ours = send_case(lab, case, session, &made).await;
        if let Ok(Value::Object(answer)) = serde_json::from_str::<Value>(&ours.body) {
            if let Some(Value::String(uuid)) = answer.get("uuid") {
                made.push(uuid.clone());
            }
        }
        check_case(case, &ours, &extra);
        checked += 1;
    }
    checked
}

/// configd's recorded MAC vendor list cut to the vendors of the MAC addresses in `leases`:
/// the same lookups, without the 1.4 MB a debug build takes longer than [`together`]'s
/// margin to decode.
pub fn vendors_of(leases: &str) -> String {
    let mac =
        regex::Regex::new(r"(?i)\b([0-9a-f]{2}):([0-9a-f]{2}):([0-9a-f]{2})(:[0-9a-f]{2}){3}\b")
            .unwrap();
    let prefixes: Vec<String> = mac
        .captures_iter(leases)
        .map(|found| format!("{}{}{}", &found[1], &found[2], &found[3]).to_ascii_uppercase())
        .collect();
    let vendors: serde_json::Map<String, Value> = serde_json::from_str(
        recording("interfaces_overview_macdb")["body"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    Value::Object(
        vendors
            .into_iter()
            .filter(|(prefix, _)| prefixes.contains(prefix))
            .collect(),
    )
    .to_string()
}

/// `work` with configd taking 200 ms over each answer: its actions ran together if it is
/// done in under `200 × n − 100` ms for the n actions it sent. The read cache is emptied by
/// the clock first, so every action is asked.
pub async fn together<T>(lab: &Lab, work: impl std::future::Future<Output = T>) -> T {
    lab.advance(5000);
    lab.configd.delay(200);
    let before = lab.configd.sent().len();
    let started = Instant::now();
    let done = work.await;
    let took = started.elapsed();
    lab.configd.delay(0);
    let sent = lab.configd.sent()[before..].to_vec();
    let count = u64::try_from(sent.len()).unwrap();
    assert!(count >= 2, "{count} actions sent: {sent:?}");
    assert!(
        took < Duration::from_millis(200 * count - 100),
        "{count} actions took {took:?}: {sent:?}"
    );
    done
}

/// The recorded case `name` sent as its client, its actions run [`together`], and its answer
/// still the stock GUI's (`extra` applied to both). configd's answers are the test's.
pub async fn replay_together(lab: &Lab, name: &str, extra: impl Fn(&str) -> String) {
    let case = cases()
        .into_iter()
        .find(|case| case["name"] == name)
        .unwrap();
    let (user, password) = match case["client"].as_str().unwrap_or("root") {
        "root" => ("root", ROOT_PASSWORD),
        other => (other, LIMITED_PASSWORD),
    };
    let session = sign_in(&lab.router, user, password).await;
    let ours = together(lab, send_case(lab, &case, &session, &[])).await;
    check_case(&case, &ours, extra);
}

/// The lab's config with the model crate's `firewall_lab.xml` sections in their places
/// (`<nat>`, `<filter>` and `<ifgroups>`; Alias, Category and Filter under
/// `OPNsense/Firewall`), as `firewall_seed.sh lab` puts them on the VM before the firewall
/// recordings.
pub fn with_firewall_lab(lab: &Lab) {
    with_sections(lab, "firewall_lab.xml");
}

/// The lab's config with `rules_lab.xml`'s sections in their places (those of
/// `firewall_lab.xml`, and `<interfaces>`, `<schedules>` and the TrafficShaper), as
/// `firewall_seed.sh rules-lab` puts them on the VM before part 2's recordings.
pub fn with_rules_lab(lab: &Lab) {
    with_sections(lab, "rules_lab.xml");
}

/// The lab's config with the model crate's `openvpn_lab.xml` sections, its secrets masked, as
/// `openvpn_seed.sh lab` puts them on the VM before the OpenVPN recordings: the CAs and
/// certificates after the config's own, the user after the users, and the OpenVPN and
/// OpenVPNExport sections in their places. The throwaway's own config has no virtual IPs
/// (`lab.in.xml`'s come from the interfaces lab), so here `<virtualip>` holds none either.
pub fn with_openvpn_lab(lab: &Lab) {
    let path = lab.dir.path().join("config.xml");
    let mut config = ferrowall_model::Config::open(&path).unwrap();
    if let Some(virtualip) = config.document.root.child_mut("virtualip") {
        virtualip.children.clear();
    }
    let sections = ferrowall_model::Document::parse(
        &std::fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../ferrowall-model/testdata/xml/openvpn_lab.xml"),
        )
        .unwrap(),
    )
    .unwrap();
    for section in sections.root.elements() {
        let node = ferrowall_model::Node::Element(section.clone());
        match section.name.as_str() {
            "ca" | "cert" => config.document.root.children.push(node),
            "user" => config.document.find_or_create("system").children.push(node),
            _ => {
                let slot = config
                    .document
                    .find_or_create("OPNsense")
                    .children
                    .iter_mut()
                    .find(|existing| {
                        matches!(existing, ferrowall_model::Node::Element(e) if e.name == section.name)
                    })
                    .expect("the lab has each OpenVPN section");
                *slot = node;
            }
        }
    }
    std::fs::write(&path, config.document.to_xml()).unwrap();
}

/// The lab's config with the model crate's `ipsec_lab.xml` sections, its secrets masked, as
/// `ipsec_seed.sh combine` puts them in (the CA and certificate after the config's own,
/// `<ipsec>` and `<virtualip>` in their places, LABIPSEC after the other interfaces, the
/// loopbacks in OPNsense's Interfaces, IPsec and Swanctl in their places), and configd's
/// IPsec helper answering as PHP did: each key as `ipsec_rules.php keys` recorded it, a
/// generated pair as `masked-key` (`ipsec_secrets()` masks it as the recordings do).
pub fn with_ipsec_lab(lab: &Lab) {
    let path = lab.dir.path().join("config.xml");
    let mut config = ferrowall_model::Config::open(&path).unwrap();
    let model_testdata =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../ferrowall-model/testdata");
    let sections = ferrowall_model::Document::parse(
        &std::fs::read_to_string(model_testdata.join("xml/ipsec_lab.xml")).unwrap(),
    )
    .unwrap();
    let replace_or_push = |parent: &mut ferrowall_model::Element,
                           section: &ferrowall_model::Element| {
        let node = ferrowall_model::Node::Element(section.clone());
        match parent.children.iter_mut().find(
            |existing| matches!(existing, ferrowall_model::Node::Element(e) if e.name == section.name),
        ) {
            Some(slot) => *slot = node,
            None => parent.children.push(node),
        }
    };
    for section in sections.root.elements() {
        let node = ferrowall_model::Node::Element(section.clone());
        match section.name.as_str() {
            "ca" | "cert" => config.document.root.children.push(node),
            "ipsec" | "virtualip" => replace_or_push(&mut config.document.root, section),
            name if name.starts_with("opt") => {
                config
                    .document
                    .find_or_create("interfaces")
                    .children
                    .push(node);
            }
            "loopbacks" => replace_or_push(
                config.document.find_or_create("OPNsense/Interfaces"),
                section,
            ),
            _ => replace_or_push(config.document.find_or_create("OPNsense"), section),
        }
    }
    std::fs::write(&path, config.document.to_xml()).unwrap();
    let keys: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(model_testdata.join("goldens/ipsec_keys.json")).unwrap(),
    )
    .unwrap();
    lab.configd.handle(move |action| {
        let input = |step: &str| {
            let rest = action.strip_prefix(&format!("ferrowall ipsec '{step}' '"))?;
            let text = std::fs::read_to_string(rest.trim_end_matches('\'')).ok()?;
            serde_json::from_str::<serde_json::Value>(&text).ok()
        };
        if let Some(input) = input("key") {
            let answers: Vec<serde_json::Value> = input["keys"]
                .as_array()?
                .iter()
                .map(|item| {
                    let key = format!(
                        "{}|{}",
                        item["type"].as_str().unwrap_or_default(),
                        item["key"].as_str().unwrap_or_default()
                    );
                    keys.get(&key).cloned().unwrap_or_else(
                        || serde_json::json!({"message": format!("unrecorded key {key}")}),
                    )
                })
                .collect();
            return Some(serde_json::json!({ "keys": answers }).to_string());
        }
        input("generate").map(|_| {
            serde_json::json!({"pubkey": "masked-key", "privkey": "masked-key", "status": "ok"})
                .to_string()
        })
    });
}

/// The masks `http.sh` puts on the `ipsec_` recordings, for both answers of a replay: a
/// PSK's value, a key pair's private key, a generated pair, swanctl.conf's secrets, and the
/// OpenSSL error a key's message carries.
pub fn ipsec_secrets(text: &str) -> String {
    let rules = [
        (r#""Key":"(?:\\.|[^"\\])+""#, r#""Key":"<psk>""#),
        (
            r#""privateKey":"(?:\\.|[^"\\])+""#,
            r#""privateKey":"<private key>""#,
        ),
        (
            r#""pubkey":"(?:\\.|[^"\\])+""#,
            r#""pubkey":"<public key>""#,
        ),
        (
            r#""privkey":"(?:\\.|[^"\\])+""#,
            r#""privkey":"<private key>""#,
        ),
        (r"secret = [^\\\s]+", "secret = <psk>"),
        // OpenSSL's error in a key's message: whatever PHP's worker had queued (bug #62).
        (
            r#"((?:load potentially invalid|fetch details for|generate sanitized) (?:public|private) key(?: in PEM format)?: )[^"]*"#,
            "${1}<openssl error>",
        ),
    ];
    rules
        .iter()
        .fold(text.to_string(), |text, (pattern, mask)| {
            regex::Regex::new(pattern)
                .unwrap()
                .replace_all(&text, *mask)
                .into_owned()
        })
}

fn with_sections(lab: &Lab, file: &str) {
    let path = lab.dir.path().join("config.xml");
    let mut config = ferrowall_model::Config::open(&path).unwrap();
    let sections = ferrowall_model::Document::parse(
        &std::fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../ferrowall-model/testdata/xml")
                .join(file),
        )
        .unwrap(),
    )
    .unwrap();
    for section in sections.root.elements() {
        let parent = match section.name.as_str() {
            "Alias" | "Category" | "Filter" => config.document.find_or_create("OPNsense/Firewall"),
            "TrafficShaper" => config.document.find_or_create("OPNsense"),
            _ => &mut config.document.root,
        };
        let slot = parent
            .children
            .iter_mut()
            .find(
                |node| matches!(node, ferrowall_model::Node::Element(e) if e.name == section.name),
            )
            .expect("the lab has each firewall section");
        *slot = ferrowall_model::Node::Element(section.clone());
    }
    std::fs::write(&path, config.document.to_xml()).unwrap();
}

/// An answer with the alias tables' sizes and counters masked: they move with every packet
/// pf checks against them.
pub fn table_counters(text: &str) -> String {
    let pattern = regex::Regex::new(
        r#""(current_items|last_updated|count|updated|eval_nomatch|eval_match|(in|out)_(block|pass)_[pb])": ?("[^"]*"|-?[0-9.]+|null)"#,
    )
    .unwrap();
    pattern
        .replace_all(text, r#""$1":"<counter>""#)
        .into_owned()
}

/// The stand-in `with_wireguard_lab()` puts where the lab's private keys and PSKs are
/// masked: canonical base64 (Base64Field accepts it, as PHP accepted the real keys), and not
/// a listed key, so `wireguard_secrets()` masks it in ferrowall's answers as `masked-key`.
/// The lab's config with the model crate's `unbound_lab.xml` sections, as `unbound_seed.sh
/// lab` puts them on the VM before the Unbound recordings: OPNsense's `<unboundplus>` in its
/// place and the legacy `<opendns>` (its password masked as the recordings mask it).
pub fn with_unbound_lab(lab: &Lab) {
    let path = lab.dir.path().join("config.xml");
    let mut config = ferrowall_model::Config::open(&path).unwrap();
    let sections = ferrowall_model::Document::parse(
        &std::fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../ferrowall-model/testdata/xml/unbound_lab.xml"),
        )
        .unwrap(),
    )
    .unwrap();
    for section in sections.root.elements() {
        let parent = if section.name == "unboundplus" {
            config.document.find_or_create("OPNsense")
        } else {
            &mut config.document.root
        };
        let node = ferrowall_model::Node::Element(section.clone());
        match parent.children.iter_mut().find(
            |existing| matches!(existing, ferrowall_model::Node::Element(e) if e.name == section.name),
        ) {
            Some(slot) => *slot = node,
            None => parent.children.push(node),
        }
    }
    std::fs::write(&path, config.document.to_xml()).unwrap();
}

/// `dhcp_seed.sh`'s sections of `file` (under the model crate's `testdata/xml/`) in the lab's
/// config: `opt1` and `opt2` in `<interfaces>`, `<dnsmasq>` at the root, the rest in
/// `<OPNsense>`, each in place of one of its name. The TSIG secret is the masked one the recordings carry.
fn with_dhcp_sections(lab: &Lab, file: &str) {
    let path = lab.dir.path().join("config.xml");
    let mut config = ferrowall_model::Config::open(&path).unwrap();
    let sections = ferrowall_model::Document::parse(
        &std::fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../ferrowall-model/testdata/xml")
                .join(file),
        )
        .unwrap(),
    )
    .unwrap();
    for section in sections.root.elements() {
        let parent = if section.name.starts_with("opt") {
            config.document.find_or_create("interfaces")
        } else if section.name == "dnsmasq" {
            &mut config.document.root
        } else {
            config.document.find_or_create("OPNsense")
        };
        let node = ferrowall_model::Node::Element(section.clone());
        match parent.children.iter_mut().find(
            |existing| matches!(existing, ferrowall_model::Node::Element(e) if e.name == section.name),
        ) {
            Some(slot) => *slot = node,
            None => parent.children.push(node),
        }
    }
    std::fs::write(&path, config.document.to_xml()).unwrap();
}

/// The lab as `rerecord.sh dnsmasq` leaves the VM: `dnsmasq_lab.xml`'s interfaces and the
/// root `<dnsmasq>` (`dhcp_seed.sh lab-dnsmasq`).
/// The lab as `rerecord.sh portal` leaves the VM: `portal_lab.xml`'s `<interfaces><opt1>`,
/// the voucher server and `<OPNsense><captiveportal>` (`portal_seed.sh lab`).
pub fn with_portal_lab(lab: &Lab) {
    let path = lab.dir.path().join("config.xml");
    let mut config = ferrowall_model::Config::open(&path).unwrap();
    let file = ferrowall_model::Document::parse(
        &std::fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../ferrowall-model/testdata/xml/portal_lab.xml"),
        )
        .unwrap(),
    )
    .unwrap();
    for (parent, tag) in [("interfaces", "opt1"), ("OPNsense", "captiveportal")] {
        let section = file
            .root
            .child(parent)
            .and_then(|found| found.child(tag))
            .unwrap()
            .clone();
        let target = config.document.find_or_create(parent);
        let node = ferrowall_model::Node::Element(section);
        match target
            .children
            .iter_mut()
            .find(|existing| matches!(existing, ferrowall_model::Node::Element(e) if e.name == tag))
        {
            Some(slot) => *slot = node,
            None => target.children.push(node),
        }
    }
    // The voucher server: one more <authserver> in <system>.
    let server = file
        .root
        .child("system")
        .and_then(|system| system.child("authserver"))
        .unwrap()
        .clone();
    config
        .document
        .find_or_create("system")
        .children
        .push(ferrowall_model::Node::Element(server));
    std::fs::write(&path, config.document.to_xml()).unwrap();
}

/// The lab as `rerecord.sh ids` leaves the VM: `ids_lab.xml`'s `<interfaces><opt1>` and
/// `<OPNsense><IDS>` in place of the lab's own (`ids_seed.sh lab`).
pub fn with_ids_lab(lab: &Lab) {
    let path = lab.dir.path().join("config.xml");
    let mut config = ferrowall_model::Config::open(&path).unwrap();
    let file = ferrowall_model::Document::parse(
        &std::fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../ferrowall-model/testdata/xml/ids_lab.xml"),
        )
        .unwrap(),
    )
    .unwrap();
    for (parent, tag) in [("interfaces", "opt1"), ("OPNsense", "IDS")] {
        let section = file
            .root
            .child(parent)
            .and_then(|found| found.child(tag))
            .unwrap()
            .clone();
        let target = config.document.find_or_create(parent);
        let node = ferrowall_model::Node::Element(section);
        match target
            .children
            .iter_mut()
            .find(|existing| matches!(existing, ferrowall_model::Node::Element(e) if e.name == tag))
        {
            Some(slot) => *slot = node,
            None => target.children.push(node),
        }
    }
    std::fs::write(&path, config.document.to_xml()).unwrap();
}

/// The lab as `rerecord.sh monit` leaves the VM: `monit_lab.xml`'s `<monit>` in place of the
/// lab's own (`monit_seed.sh lab`; its httpd password masked as the recordings mask it).
pub fn with_monit_lab(lab: &Lab) {
    let path = lab.dir.path().join("config.xml");
    let mut config = ferrowall_model::Config::open(&path).unwrap();
    let file = ferrowall_model::Document::parse(
        &std::fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../ferrowall-model/testdata/xml/monit_lab.xml"),
        )
        .unwrap(),
    )
    .unwrap();
    let monit = file
        .root
        .child("OPNsense")
        .and_then(|section| section.child("monit"))
        .unwrap()
        .clone();
    let parent = config.document.find_or_create("OPNsense");
    let node = ferrowall_model::Node::Element(monit);
    match parent
        .children
        .iter_mut()
        .find(|existing| matches!(existing, ferrowall_model::Node::Element(e) if e.name == "monit"))
    {
        Some(slot) => *slot = node,
        None => parent.children.push(node),
    }
    std::fs::write(&path, config.document.to_xml()).unwrap();
}

/// The lab as `rerecord.sh ntp` leaves the VM: `ntp_lab.xml`'s `<system><timeservers>` and
/// `<ntpd>` (`ntp_seed.sh lab`), in place of the lab's own.
pub fn with_ntp_lab(lab: &Lab) {
    let path = lab.dir.path().join("config.xml");
    let mut config = ferrowall_model::Config::open(&path).unwrap();
    let sections = ferrowall_model::Document::parse(
        &std::fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../ferrowall-model/testdata/xml/ntp_lab.xml"),
        )
        .unwrap(),
    )
    .unwrap();
    let replace = |parent: &mut ferrowall_model::Element, section: &ferrowall_model::Element| {
        let node = ferrowall_model::Node::Element(section.clone());
        match parent.children.iter_mut().find(
            |existing| matches!(existing, ferrowall_model::Node::Element(e) if e.name == section.name),
        ) {
            Some(slot) => *slot = node,
            None => parent.children.push(node),
        }
    };
    for section in sections.root.elements() {
        if section.name == "system" {
            let system = config.document.find_or_create("system");
            for item in section.elements() {
                replace(system, item);
            }
        } else {
            replace(&mut config.document.root, section);
        }
    }
    std::fs::write(&path, config.document.to_xml()).unwrap();
}

pub fn with_dnsmasq_lab(lab: &Lab) {
    with_dhcp_sections(lab, "dnsmasq_lab.xml");
}

/// The lab as `rerecord.sh dhcp` leaves the VM: `dhcp_lab.xml`'s interfaces, Kea, the DHCP
/// relay and Router Advertisements (`dhcp_seed.sh lab`).
pub fn with_dhcp_lab(lab: &Lab) {
    with_dhcp_sections(lab, "dhcp_lab.xml");
}

/// The golden lab as `rerecord.sh unbound_stopped` leaves the VM: the config as it is, and
/// Unbound stopped, which only configd's answers show (the recordings carry them).
pub fn with_unbound_stopped_lab(_lab: &Lab) {}

/// Every run of digits as `0`: counters, times and TTLs that moved between configd's
/// recorded answer and PHP's own call a moment later.
pub fn live_numbers(text: &str) -> String {
    regex::Regex::new("[0-9]+")
        .unwrap()
        .replace_all(text, "0")
        .into_owned()
}

pub const WIREGUARD_STAND_IN: &str = "ZmVycm93YWxsIGxhYiBzdGFuZC1pbiBzZWNyZXQhISE=";

/// The lab's config with the model crate's `wireguard_lab.xml` sections, as
/// `wireguard_seed.sh lab` puts them on the VM before the WireGuard recordings: OPNsense's
/// `<wireguard>` in its place and the WireGuard interface group in `<interfaces>`, each
/// masked secret (`masked-key`) as `WIREGUARD_STAND_IN`. The throwaway's own config has no
/// virtual IPs (`lab.in.xml`'s come from the interfaces lab), so here `<virtualip>` holds
/// none either: an instance's CARP choices list them.
pub fn with_wireguard_lab(lab: &Lab) {
    let path = lab.dir.path().join("config.xml");
    let mut config = ferrowall_model::Config::open(&path).unwrap();
    if let Some(virtualip) = config.document.root.child_mut("virtualip") {
        virtualip.children.clear();
    }
    let text = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../ferrowall-model/testdata/xml/wireguard_lab.xml"),
    )
    .unwrap()
    .replace(">masked-key<", &format!(">{WIREGUARD_STAND_IN}<"));
    let sections = ferrowall_model::Document::parse(&text).unwrap();
    for section in sections.root.elements() {
        let parent = if section.child("client").is_some() {
            "OPNsense"
        } else {
            "interfaces"
        };
        let parent = config.document.find_or_create(parent);
        let node = ferrowall_model::Node::Element(section.clone());
        match parent.children.iter_mut().find(
            |existing| matches!(existing, ferrowall_model::Node::Element(e) if e.name == section.name),
        ) {
            Some(slot) => *slot = node,
            None => parent.children.push(node),
        }
    }
    std::fs::write(&path, config.document.to_xml()).unwrap();
}

/// The mask `http.sh` puts on the `wireguard_` recordings, for both answers of a replay:
/// every WireGuard-form key (as it is, or with its slashes JSON-escaped) that
/// `tools/goldens/wireguard_lab.public` doesn't list, as `masked-key`.
pub fn wireguard_secrets(text: &str) -> String {
    let listed = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tools/goldens/wireguard_lab.public"),
    )
    .unwrap();
    let listed: Vec<&str> = listed.split_whitespace().collect();
    let key = regex::Regex::new(r"(?:[A-Za-z0-9+]|\\?/){42}[AEIMQUYcgkosw048]=").unwrap();
    // JSON's `\n`, `\t` and `\r` read as the separators they are (a key may start a line
    // of multi-line text): the same text with each as two spaces, so positions agree.
    let shadow = regex::Regex::new(r"\\[ntr]")
        .unwrap()
        .replace_all(text, "  ")
        .into_owned();
    let mut masked = String::new();
    let mut last = 0;
    for found in key.find_iter(&shadow) {
        // The regex crate has no look-behind: a key starts after a non-base64 character.
        let starts_a_key = shadow[..found.start()]
            .chars()
            .next_back()
            .is_none_or(|before| !(before.is_ascii_alphanumeric() || "+/\\".contains(before)));
        masked.push_str(&text[last..found.start()]);
        if starts_a_key && !listed.contains(&found.as_str().replace("\\/", "/").as_str()) {
            masked.push_str("masked-key");
        } else {
            masked.push_str(found.as_str());
        }
        last = found.end();
    }
    masked.push_str(&text[last..]);
    masked
}

/// A zip's members' names, sorted, as http.sh records a `"zip"` case (JSON), or "not a
/// zip": read from its central directory.
pub fn zip_names(raw: &[u8]) -> String {
    let u16_at = |at: usize| {
        raw.get(at..at + 2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]) as usize)
    };
    let u32_at = |at: usize| {
        raw.get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
    };
    let Some(end) = (0..raw.len().saturating_sub(21))
        .rev()
        .find(|&at| raw[at..].starts_with(b"PK\x05\x06"))
    else {
        return "not a zip".into();
    };
    let (Some(count), Some(mut at)) = (u16_at(end + 10), u32_at(end + 16)) else {
        return "not a zip".into();
    };
    let mut names = Vec::new();
    for _ in 0..count {
        if !raw
            .get(at..)
            .is_some_and(|rest| rest.starts_with(b"PK\x01\x02"))
        {
            return "not a zip".into();
        }
        let (Some(name), Some(extra), Some(comment)) =
            (u16_at(at + 28), u16_at(at + 30), u16_at(at + 32))
        else {
            return "not a zip".into();
        };
        let Some(bytes) = raw.get(at + 46..at + 46 + name) else {
            return "not a zip".into();
        };
        names.push(String::from_utf8_lossy(bytes).into_owned());
        at += 46 + name + extra + comment;
    }
    names.sort();
    // json.dumps()'s list: `", "` between items.
    format!(
        "[{}]",
        names
            .iter()
            .map(|name| serde_json::to_string(name).unwrap())
            .collect::<Vec<_>>()
            .join(", ")
    )
}
