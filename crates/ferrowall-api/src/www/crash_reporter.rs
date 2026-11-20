//! `www/crash_reporter.php`: System: Firmware: Reporter. The GET is whether there is a crash
//! to report (a crash file, or PHP errors logged) and, when there is, every report the page
//! shows; the POST is the page's three choices: `yes` stores the contact address and sends
//! the report, `no` deletes it, `new` shows the form for one.
//!
//! ferrowall reads and deletes the crash files itself, as the page does (doing so runs
//! nothing). The header's program output (the plugins, OpenSSL, Python and PHP versions) and
//! the upload (the page's own `gzip` and curl upload to crash.opnsense.org) run in PHP, in
//! the port's helper `ferrowall-crash.php`, through configd (see PORT.md).

use std::path::{Path, PathBuf};

use ferrowall_model::{Element, Error};
use serde_json::{json, Value};

use super::legacy::{section, set, unset, Page, Saved, Step, Visit, Write};
use crate::php;

pub const PAGE: Page = Page {
    name: "crash_reporter.php",
    get,
    post,
    prefetch: &["ferrowall crash 'info'"],
    reads: false,
};

/// The crash directory's entries the page never counts.
const SKIPPED: [&str; 4] = ["minfree", "bounds", ".", ".."];
/// A crash file bigger than this is neither shown nor sent.
const TOO_BIG: u64 = 450_000;
/// The most of PHP's error log the page shows.
const PHP_ERRORS_MAX: u64 = 1024 * 1024;

/// PHP's `trim()`: spaces, tabs, newlines, carriage returns, NUL and vertical tabs.
fn trim(text: &str) -> &str {
    text.trim_matches([' ', '\t', '\n', '\r', '\0', '\x0B'])
}

/// `glob("$dir/*")`: the entries not starting with a dot, sorted.
fn glob(dir: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .filter(|entry| !entry.file_name().to_string_lossy().starts_with('.'))
                .map(|entry| entry.path())
                .collect()
        })
        .unwrap_or_default();
    found.sort();
    found
}

fn is_link(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink())
}

fn size(path: &Path) -> u64 {
    std::fs::metadata(path).map(|meta| meta.len()).unwrap_or(0)
}

/// A file's text, as the page prints it (bytes that are not UTF-8 replaced).
fn read(path: &Path) -> String {
    std::fs::read(path)
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .unwrap_or_default()
}

/// The crash files the page counts.
fn crashes(dir: &Path) -> usize {
    glob(dir)
        .iter()
        .filter(|path| {
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy())
                .unwrap_or_default();
            !SKIPPED.contains(&name.as_ref())
        })
        .count()
}

/// `has_crash_report()`: a non-empty PHP error log, and each crash file.
fn has_crash_report(visit: &Visit) -> bool {
    let log = &visit.state.php_errors_log;
    let logged = log.exists() && !is_link(log) && read(log).matches('\n').count() > 0;
    usize::from(logged) + crashes(&visit.state.crash_dir) > 0
}

/// What `ferrowall crash info` answers: the program output the header carries.
fn info(visit: &Visit) -> Value {
    let answer = visit.configd(&crate::backend::configdp("ferrowall crash", &["info"]));
    serde_json::from_str(answer.trim()).unwrap_or(Value::Null)
}

/// `product::getInstance()->$name()`: `product_<name>` from the core's version file.
fn product(core: &Value, name: &str) -> String {
    core.get(format!("product_{name}"))
        .filter(|value| !php::empty(Some(value)))
        .map(php::string)
        .unwrap_or_default()
}

/// `$crash_report_header`, as the page builds it before a submit adds to it.
fn header(visit: &Visit) -> String {
    let core = crate::core::firmware::core_version(visit.state);
    let info = info(visit);
    let field = |key: &str| info.get(key).map(php::string).unwrap_or_default();
    let plugins = field("plugins");
    let plugins = if plugins.is_empty() {
        String::new()
    } else {
        format!("Plugins {plugins}\n")
    };
    let now = jiff::Zoned::now().with_time_zone(jiff::tz::TimeZone::system());
    let header = format!(
        "{} {}\n{} {} {}\n{plugins}Time {}\n{}\n{}\nPHP {}\n",
        visit.state.uname_version,
        product(&core, "arch"),
        product(&core, "name"),
        product(&core, "version"),
        product(&core, "hash"),
        now.strftime("%a, %d %b %Y %H:%M:%S %z"),
        field("openssl"),
        field("python"),
        field("php"),
    );
    match visit.user_agent {
        Some(agent) => format!("User-Agent {agent}\n{header}"),
        None => header,
    }
}

/// `$crash_reports`, in the page's order: the header, PHP's errors, the boot messages, then
/// each crash file by its path.
fn reports(visit: &Visit, header: &str) -> Vec<Value> {
    let report = |title: &str, content: &str| json!({"title": title, "content": content});
    let mut reports = vec![report("System Information", trim(header))];
    let log = &visit.state.php_errors_log;
    if log.exists() && !is_link(log) {
        let text = read(log);
        // Only the last megabyte of a bigger log.
        let length = text.len() as u64;
        let text = if length > PHP_ERRORS_MAX {
            let from = usize::try_from(length - PHP_ERRORS_MAX).unwrap_or(0);
            let from = (from..text.len())
                .find(|at| text.is_char_boundary(*at))
                .unwrap_or(text.len());
            text[from..].to_string()
        } else {
            text
        };
        if !php::empty(Some(&json!(text))) {
            reports.push(report("PHP Errors", trim(&text)));
        }
    }
    let dmesg = read(&visit.state.dmesg_boot);
    if !php::empty(Some(&json!(dmesg))) {
        reports.push(report("dmesg.boot", trim(&dmesg)));
    }
    let dir = &visit.state.crash_dir;
    for path in glob(dir) {
        if is_link(&path) || path == dir.join("minfree") || path == dir.join("bounds") {
            continue;
        }
        let title = path.display().to_string();
        if size(&path) > TOO_BIG {
            let message = visit
                .catalog
                .gettext("File too big to process. It will not be submitted automatically.");
            reports.push(report(&title, message));
        } else {
            reports.push(report(&title, trim(&read(&path))));
        }
    }
    reports
}

fn system<'a>(visit: &'a Visit) -> Option<&'a Element> {
    visit.doc.root.child("system")
}

fn is_prod(visit: &Visit) -> bool {
    system(visit)
        .and_then(|system| system.child("deployment"))
        .is_none_or(|deployment| php::empty(Some(&json!(deployment.text()))))
}

fn contact(visit: &Visit) -> Option<String> {
    system(visit)
        .and_then(|system| system.child("contact_email"))
        .map(Element::text)
}

/// The page as it shows after `submit` (none for a GET).
fn page(
    visit: &Visit,
    has_crashed: bool,
    header: &str,
    submit: Option<&str>,
    pconfig: Value,
) -> Value {
    let gettext = |text: &str| visit.catalog.gettext(text).to_string();
    let prod = is_prod(visit);
    let mut message = gettext("No issues were detected.");
    if has_crashed {
        message = if prod {
            gettext("An issue was detected.")
        } else {
            gettext("Development deployment is configured so crash reports cannot be sent.")
        };
    }
    match submit {
        Some("yes") => {
            message = if has_crashed {
                gettext("This crash report contains no actual crash information. If you want to submit a problem please fill out your e-mail and description below.")
            } else {
                gettext("Thank you for submitting this crash report.")
            };
        }
        Some("no") if prod => {
            message = gettext("Please consider submitting a crash report if the error persists.");
        }
        _ => {}
    }
    let reports = if has_crashed {
        reports(visit, header)
    } else {
        Vec::new()
    };
    json!({
        "has_crashed": has_crashed,
        "is_prod": prod,
        "message": message,
        "pconfig": pconfig,
        "reports": reports,
    })
}

fn get(visit: &Visit) -> Result<Value, Error> {
    let header = header(visit);
    let email = contact(visit).unwrap_or_default();
    Ok(page(
        visit,
        has_crash_report(visit),
        &header,
        None,
        json!({ "Email": email }),
    ))
}

fn remove_all(dir: &Path) {
    for path in glob(dir) {
        let _ = std::fs::remove_file(path);
    }
}

/// `yes`: the contact address stored (or removed), the description added, and with a crash
/// or both of them the report written for the helper to send; otherwise the form again.
fn send(
    visit: &mut Visit,
    posted: &Value,
    header: &mut String,
) -> (bool, Option<&'static str>, Vec<Step>) {
    let dir = visit.state.crash_dir.clone();
    let _ = std::fs::DirBuilder::new()
        .recursive(true)
        .create(&dir)
        .and_then(|()| {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o750))
        });
    let text = |key: &str| posted.get(key).map(php::string).unwrap_or_default();
    let email = trim(&text("Email")).to_string();
    let mut write = None;
    if email.is_empty() {
        if contact(visit).is_some() {
            unset(section(visit.doc, "system"), "contact_email");
            write = Some("Removed crash reporter contact email.");
        }
    } else {
        header.push_str(&format!("Email {email}\n"));
        if contact(visit).as_deref() != Some(email.as_str()) {
            set(section(visit.doc, "system"), "contact_email", &email);
            write = Some("Updated crash reporter contact email.");
        }
    }
    let desc = trim(&text("Desc")).to_string();
    if !php::empty(Some(&json!(desc))) {
        header.push_str(&format!("Description\n\n{desc}"));
    }
    let wanted = !php::empty(Some(&json!(email))) && !php::empty(Some(&json!(desc)));
    if crashes(&dir) == 0 && !wanted {
        return (true, write, Vec::new());
    }
    for path in glob(&dir) {
        if size(&path) > TOO_BIG {
            let _ = std::fs::remove_file(path);
        }
    }
    let _ = std::fs::write(dir.join("crashreport_header.txt"), header.as_bytes());
    (
        false,
        write,
        vec![Step::configd("ferrowall crash", &["upload"])],
    )
}

fn post(visit: &mut Visit, posted: &Value) -> Saved {
    let mut header = header(visit);
    let submit = posted.get("Submit").map(php::string);
    let (has_crashed, write, steps) = match submit.as_deref() {
        Some("yes") => send(visit, posted, &mut header),
        Some("no") => {
            remove_all(&visit.state.crash_dir);
            let _ = std::fs::remove_file(&visit.state.php_errors_log);
            (false, None, Vec::new())
        }
        Some("new") => (true, None, Vec::new()),
        _ => (false, None, Vec::new()),
    };
    let answer = page(
        visit,
        has_crashed,
        &header,
        submit.as_deref(),
        posted.clone(),
    );
    Saved::Page {
        answer,
        write: write.map(|description| Write::Described(description.to_string())),
        steps,
    }
}
