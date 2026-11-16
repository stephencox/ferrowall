//! System: Firmware: Reporter, the legacy `crash_reporter.php`.
//!
//! The page is a form posting back to itself; here it is two actions:
//! `GET /api/core/crash_reporter/status` is the page load (probe for a crash
//! report) and `POST /api/core/crash_reporter/submit` with `Submit`
//! (`yes`, `no`, `new`), `Email` and `Desc` is the form post. Both answer the
//! page state: `has_crashed`, `is_prod`, `message`, `email`, `desc` and the
//! `reports` PHP prints (name and content, in PHP's order). The browser's
//! user agent, which PHP reads from the request, is passed as `agent`.

use std::path::{Path, PathBuf};
use std::process::Command;

use axum::response::Response;
use serde_json::{json, Value};

use super::{param_text, reply, Request};
use crate::App;

/// Files the page reads; `system()` are PHP's paths.
pub(super) struct Paths {
    pub crash: PathBuf,
    pub php_errors: PathBuf,
    pub dmesg: PathBuf,
    pub core: PathBuf,
}

impl Paths {
    fn system() -> Self {
        Paths {
            crash: PathBuf::from("/var/crash"),
            php_errors: PathBuf::from("/var/lib/php/tmp/PHP_errors.log"),
            dmesg: PathBuf::from("/var/run/dmesg.boot"),
            core: PathBuf::from("/usr/local/opnsense/version/core"),
        }
    }
}

const SKIP: [&str; 5] = [".", "..", "minfree", "bounds", ""];
const TOO_BIG: u64 = 450_000;

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    if (request.module, request.controller) != ("core", "crash_reporter") {
        return None;
    }
    let paths = Paths::system();
    let agent = param_text(request, "agent").filter(|agent| !agent.is_empty());
    let value = match request.action {
        "status" | "search" => page(app, &paths, None, agent.as_deref(), &upload),
        "submit" if !request.is_get => {
            let form = Form {
                submit: param_text(request, "Submit").unwrap_or_default(),
                email: param_text(request, "Email").unwrap_or_default(),
                desc: param_text(request, "Desc").unwrap_or_default(),
            };
            page(app, &paths, Some(&form), agent.as_deref(), &upload)
        }
        "submit" => json!({"status": "failed"}),
        _ => return None,
    };
    Some(reply(value))
}

pub(super) struct Form {
    pub submit: String,
    pub email: String,
    pub desc: String,
}

/// `glob('/var/crash/*')`: sorted, no dot files.
fn glob(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|entries| entries.flatten().map(|entry| entry.path()).filter(|path| !base(path).starts_with('.')).collect())
        .unwrap_or_default();
    files.sort();
    files
}

fn base(path: &Path) -> String {
    path.file_name().and_then(|name| name.to_str()).unwrap_or("").to_string()
}

fn is_link(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink())
}

fn size(path: &Path) -> u64 {
    std::fs::metadata(path).map(|meta| meta.len()).unwrap_or(0)
}

/// `has_crash_report()`: a PHP error log with at least one line, plus each crash file.
fn has_crash_report(paths: &Paths) -> bool {
    let mut count = 0;
    if paths.php_errors.exists() && !is_link(&paths.php_errors) {
        let text = std::fs::read(&paths.php_errors).unwrap_or_default();
        if text.contains(&b'\n') {
            count += 1;
        }
    }
    count += glob(&paths.crash).iter().filter(|crash| !SKIP.contains(&base(crash).as_str())).count();
    count > 0
}

/// stdout of a command run without a shell, as `shell_safe` returns it (trimmed).
fn run(program: &str, args: &[&str]) -> String {
    Command::new(program)
        .args(args)
        .output()
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
        .unwrap_or_default()
}

/// The `$crash_report_header` PHP builds on every page load.
fn header(paths: &Paths, agent: Option<&str>) -> String {
    let core: Value = std::fs::read_to_string(&paths.core).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or(Value::Null);
    let product = |key: &str| core.get(format!("product_{key}")).and_then(Value::as_str).unwrap_or("").to_string();
    let plugins = run("/usr/local/sbin/pkg-static", &["info", "-g", "os-*"]).lines().collect::<Vec<_>>().join(" ");
    // `openssl version | cut -f -2 -d ' '`
    let openssl = run("/usr/local/bin/openssl", &["version"]).split(' ').take(2).collect::<Vec<_>>().join(" ");
    let mut out = format!(
        "{} {}\n{} {} {}\n{}Time {}\n{}\n{}\nPHP {}\n",
        run("/usr/bin/uname", &["-v"]),
        product("arch"),
        product("name"),
        product("version"),
        product("hash"),
        if plugins.is_empty() { String::new() } else { format!("Plugins {plugins}\n") },
        run("/bin/date", &["-R"]),
        openssl,
        run("/usr/local/bin/python3", &["-V"]),
        run("/usr/local/bin/php", &["-r", "echo PHP_VERSION;"]),
    );
    if let Some(agent) = agent {
        out = format!("User-Agent {agent}\n{out}");
    }
    out
}

/// `upload_crash_report()`: each file (not a link, not minfree/bounds, at most
/// 5 MB) as `file<n>` in a multipart POST to crash.opnsense.org. The reply is ignored.
fn upload(files: &[PathBuf], agent: &str) {
    let mut args: Vec<String> = vec!["-s".into(), "-o".into(), "/dev/null".into(), "-A".into(), agent.into()];
    let mut counter = 0;
    for file in files {
        let name = file.to_string_lossy();
        if is_link(file) || name == "/var/crash/minfree.gz" || name == "/var/crash/bounds.gz" || size(file) > 5 * 1024 * 1024 {
            continue;
        }
        args.push("-F".into());
        args.push(format!("file{counter}=@\"{}\";type=application/x-gzip;filename=\"{}\"", name.replace('"', "\\\""), base(file).replace('"', "\\\"")));
        counter += 1;
    }
    args.push("https://crash.opnsense.org/".into());
    let _ = Command::new("/usr/local/bin/curl").args(&args).output();
}

/// `write_config()` of `system/contact_email` (set or removed).
fn store_email(app: &App, email: Option<&str>) {
    let _guard = app.inner.gate.lock().expect("lock");
    let Ok(mut document) = crate::load_config(app) else { return };
    let system = document.root.child_mut("system");
    let current = system.child("contact_email").map(|node| node.text());
    match email {
        Some(email) if current.as_deref() != Some(email) => system.child_mut("contact_email").set_text(email),
        None if current.is_some() => system.retain_elements(|element| element.name != "contact_email"),
        _ => return,
    }
    let _ = crate::store_config(app, &document);
}

pub(super) fn page(app: &App, paths: &Paths, form: Option<&Form>, agent: Option<&str>, uploader: &dyn Fn(&[PathBuf], &str)) -> Value {
    let document = crate::load_config(app).ok();
    let system = document.as_ref().and_then(|document| document.root.child("system"));
    let is_prod = system.and_then(|system| system.child("deployment")).is_none_or(|node| node.text().is_empty());
    let core: Value = std::fs::read_to_string(&paths.core).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or(Value::Null);
    let product = |key: &str| core.get(format!("product_{key}")).and_then(Value::as_str).unwrap_or("").to_string();
    let user_agent = format!("{}/{}", product("name"), product("version"));
    let mut crash_header = header(paths, agent);
    let mut email = system.and_then(|system| system.child("contact_email")).map(|node| node.text()).unwrap_or_default();
    let mut desc = String::new();
    let mut has_crashed = false;
    match form {
        None => has_crashed = has_crash_report(paths),
        Some(form) => {
            email = form.email.clone();
            desc = form.desc.clone();
            match form.submit.as_str() {
                "yes" => {
                    let _ = std::fs::create_dir_all(&paths.crash);
                    let trimmed_email = form.email.trim();
                    if !trimmed_email.is_empty() {
                        crash_header.push_str(&format!("Email {trimmed_email}\n"));
                        store_email(app, Some(trimmed_email));
                    } else {
                        store_email(app, None);
                    }
                    let trimmed_desc = form.desc.trim();
                    if !trimmed_desc.is_empty() {
                        crash_header.push_str(&format!("Description\n\n{trimmed_desc}"));
                    }
                    let count = glob(&paths.crash).iter().filter(|crash| !SKIP.contains(&base(crash).as_str())).count();
                    if count > 0 || (!trimmed_desc.is_empty() && !trimmed_email.is_empty()) {
                        for file in glob(&paths.crash) {
                            if size(&file) > TOO_BIG {
                                let _ = std::fs::remove_file(&file);
                            }
                        }
                        let _ = std::fs::write(paths.crash.join("crashreport_header.txt"), &crash_header);
                        if paths.php_errors.exists() {
                            // limit PHP_errors to send to 1MB
                            let text = std::fs::read(&paths.php_errors).unwrap_or_default();
                            let tail = &text[text.len().saturating_sub(1_048_576)..];
                            let _ = std::fs::write(paths.crash.join("PHP_errors.log"), tail);
                            let _ = std::fs::remove_file(&paths.php_errors);
                        }
                        let _ = std::fs::copy(&paths.dmesg, paths.crash.join("dmesg.boot"));
                        let plain: Vec<PathBuf> = glob(&paths.crash);
                        if !plain.is_empty() {
                            // `gzip /var/crash/*` (gzip itself leaves *.gz alone)
                            let _ = Command::new("/usr/bin/gzip").args(&plain).output();
                        }
                        let files = glob(&paths.crash);
                        uploader(&files, &user_agent);
                        for file in &files {
                            let _ = std::fs::remove_file(file);
                        }
                    } else {
                        // still crashing ;)
                        has_crashed = true;
                    }
                }
                "no" => {
                    for file in glob(&paths.crash) {
                        let _ = std::fs::remove_file(&file);
                    }
                    let _ = std::fs::remove_file(&paths.php_errors);
                }
                // force a crash report generation
                "new" => has_crashed = true,
                _ => {}
            }
        }
    }
    let mut reports: Vec<Value> = Vec::new();
    if has_crashed {
        reports.push(json!({"name": "System Information", "content": crash_header.trim()}));
        if paths.php_errors.exists() && !is_link(&paths.php_errors) {
            let text = std::fs::read(&paths.php_errors).unwrap_or_default();
            let tail = &text[text.len().saturating_sub(1024 * 1024)..];
            let errors = String::from_utf8_lossy(tail).trim().to_string();
            if !errors.is_empty() {
                reports.push(json!({"name": "PHP Errors", "content": errors}));
            }
        }
        let dmesg = std::fs::read(&paths.dmesg).map(|bytes| String::from_utf8_lossy(&bytes).trim().to_string()).unwrap_or_default();
        if !dmesg.is_empty() {
            reports.push(json!({"name": "dmesg.boot", "content": dmesg}));
        }
        for file in glob(&paths.crash) {
            let name = base(&file);
            if is_link(&file) || name == "minfree" || name == "bounds" {
                continue;
            }
            let content = if size(&file) > TOO_BIG {
                "File too big to process. It will not be submitted automatically.".to_string()
            } else {
                String::from_utf8_lossy(&std::fs::read(&file).unwrap_or_default()).trim().to_string()
            };
            reports.push(json!({"name": file.to_string_lossy(), "content": content}));
        }
    }
    let mut message = "No issues were detected.";
    if has_crashed {
        message = if is_prod { "An issue was detected." } else { "Development deployment is configured so crash reports cannot be sent." };
    }
    match form.map(|form| form.submit.as_str()) {
        Some("yes") => {
            message = if has_crashed {
                "This crash report contains no actual crash information. If you want to submit a problem please fill out your e-mail and description below."
            } else {
                "Thank you for submitting this crash report."
            };
        }
        Some("no") if is_prod => message = "Please consider submitting a crash report if the error persists.",
        _ => {}
    }
    json!({"has_crashed": has_crashed, "is_prod": is_prod, "message": message, "email": email, "desc": desc, "reports": reports})
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    fn setup(config: &str) -> (App, PathBuf, Paths) {
        let (app, dir) = super::super::testing::app_with(config, std::env::temp_dir().join("opn-no-configd.sock"));
        let paths = Paths { crash: dir.join("crash"), php_errors: dir.join("PHP_errors.log"), dmesg: dir.join("dmesg.boot"), core: dir.join("core") };
        std::fs::create_dir_all(&paths.crash).unwrap();
        std::fs::write(paths.crash.join("minfree"), "2048\n").unwrap();
        std::fs::write(&paths.dmesg, "FreeBSD 15.1-RELEASE-p1\nCPU: QEMU Virtual CPU\n").unwrap();
        std::fs::write(&paths.core, r#"{"product_name":"OPNsense","product_version":"26.7","product_hash":"821598263","product_arch":"amd64"}"#).unwrap();
        (app, dir, paths)
    }

    const CONFIG: &str = "<opnsense><system><hostname>labgate</hostname></system></opnsense>";

    #[test]
    fn a_clean_system_reports_nothing_and_new_forces_a_report() {
        let (app, dir, paths) = setup(CONFIG);
        let none = |_: &[PathBuf], _: &str| panic!("no upload");
        let clean = page(&app, &paths, None, Some("Mozilla/5.0"), &none);
        assert_eq!(clean["has_crashed"], false);
        assert_eq!(clean["message"], "No issues were detected.");
        assert_eq!(clean["reports"], json!([]));

        let form = Form { submit: "new".into(), email: String::new(), desc: String::new() };
        let forced = page(&app, &paths, Some(&form), Some("Mozilla/5.0"), &none);
        assert_eq!(forced["has_crashed"], true);
        assert_eq!(forced["message"], "An issue was detected.");
        let names: Vec<&str> = forced["reports"].as_array().unwrap().iter().map(|report| report["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["System Information", "dmesg.boot"], "minfree is skipped");
        let info = forced["reports"][0]["content"].as_str().unwrap();
        assert!(info.starts_with("User-Agent Mozilla/5.0\n"), "{info}");
        assert!(info.contains("\nOPNsense 26.7 821598263\n"), "{info}");
        assert!(info.contains("\nTime "), "{info}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_crash_is_probed_dismissed_and_submitted() {
        let (app, dir, paths) = setup("<opnsense><system><hostname>labgate</hostname><deployment>development</deployment></system></opnsense>");
        std::fs::write(&paths.php_errors, "[15-Nov-2026 06:00:00 UTC] PHP Warning: x\n").unwrap();
        std::fs::write(paths.crash.join("textdump.tar.0"), "panic: test\n").unwrap();
        let none = |_: &[PathBuf], _: &str| panic!("no upload");
        let probed = page(&app, &paths, None, None, &none);
        assert_eq!(probed["has_crashed"], true);
        assert_eq!(probed["is_prod"], false);
        assert_eq!(probed["message"], "Development deployment is configured so crash reports cannot be sent.");
        let names: Vec<String> = probed["reports"].as_array().unwrap().iter().map(|report| report["name"].as_str().unwrap().to_string()).collect();
        assert_eq!(names[1], "PHP Errors");
        assert!(names[3].ends_with("/crash/textdump.tar.0"));

        let dismiss = Form { submit: "no".into(), email: String::new(), desc: String::new() };
        let dismissed = page(&app, &paths, Some(&dismiss), None, &none);
        assert_eq!(dismissed["has_crashed"], false);
        assert!(!paths.php_errors.exists());
        assert!(glob(&paths.crash).is_empty(), "every crash file is removed, minfree too");
        assert_eq!(dismissed["message"], "No issues were detected.", "not prod: no reminder");

        // Submit with no crash but with mail and description is sent.
        std::fs::write(paths.crash.join("minfree"), "2048\n").unwrap();
        let sent = Mutex::new(Vec::<String>::new());
        let record = |files: &[PathBuf], agent: &str| {
            assert_eq!(agent, "OPNsense/26.7");
            sent.lock().unwrap().extend(files.iter().map(|file| base(file)));
        };
        let submit = Form { submit: "yes".into(), email: " agent-f1@example.com ".into(), desc: "It broke".into() };
        let done = page(&app, &paths, Some(&submit), None, &record);
        assert_eq!(done["message"], "Thank you for submitting this crash report.");
        let names = sent.lock().unwrap().clone();
        assert!(names.contains(&"crashreport_header.txt.gz".to_string()) || names.contains(&"crashreport_header.txt".to_string()), "{names:?}");
        assert!(names.iter().any(|name| name.starts_with("dmesg.boot")), "{names:?}");
        assert!(glob(&paths.crash).is_empty(), "uploaded files are removed");
        let config = std::fs::read_to_string(dir.join("config.xml")).unwrap();
        assert!(config.contains("<contact_email>agent-f1@example.com</contact_email>"), "{config}");

        // Without crash files and without a description nothing is sent and the mail is removed.
        let empty = Form { submit: "yes".into(), email: String::new(), desc: String::new() };
        let again = page(&app, &paths, Some(&empty), None, &none);
        assert_eq!(again["has_crashed"], true);
        assert!(again["message"].as_str().unwrap().starts_with("This crash report contains no actual crash information."));
        let config = std::fs::read_to_string(dir.join("config.xml")).unwrap();
        assert!(!config.contains("contact_email"), "{config}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
