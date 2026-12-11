//! System: Firmware: Reporter: `www/crash_reporter.php` at `/ferrowall/www/crash_reporter.php`:
//! what it finds in the lab's crash directory, PHP's error log and the boot messages, and
//! what each submit choice does, as the page's code does it. The header's program output
//! comes from the port's helper (`ferrowall crash info`), and the upload is its `upload` step.

use serde_json::{json, Value};

use crate::lab::{lab_with, send, sign_in, Lab, ROOT_PASSWORD};
use crate::legacy::{config, post};

const PAGE: &str = "/ferrowall/www/crash_reporter.php";
const INFO: &str = r#"{"plugins":"os-theme-rebellion","openssl":"OpenSSL 3.0.16","python":"Python 3.13.5","php":"8.5.8"}"#;
const UPLOAD: &str = "ferrowall crash 'upload'";

fn reporter() -> Lab {
    let lab = lab_with(&[]);
    lab.configd.answer("ferrowall crash 'info'", INFO);
    lab.configd.answer(UPLOAD, "OK\n");
    lab
}

fn crash_file(lab: &Lab, name: &str, text: &str) -> std::path::PathBuf {
    let dir = &lab.state.crash_dir;
    std::fs::create_dir_all(dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, text).unwrap();
    path
}

async fn get(lab: &Lab, agent: Option<&str>) -> Value {
    let (session, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let mut headers = vec![("cookie", format!("ferrowall_session={session}"))];
    if let Some(agent) = agent {
        headers.push(("user-agent", agent.to_string()));
    }
    let answer = send(&lab.router, "GET", PAGE, &headers, "").await;
    assert_eq!(answer.status, 200, "{}", answer.body);
    serde_json::from_str(&answer.body).unwrap()
}

async fn submit(lab: &Lab, body: Value) -> Value {
    let (status, answer) = post(lab, PAGE, "root", ROOT_PASSWORD, &body, true).await;
    assert_eq!(status, 200, "{answer}");
    answer
}

fn titles(page: &Value) -> Vec<String> {
    page["reports"]
        .as_array()
        .unwrap()
        .iter()
        .map(|report| report["title"].as_str().unwrap().to_string())
        .collect()
}

fn report<'a>(page: &'a Value, title: &str) -> &'a str {
    page["reports"]
        .as_array()
        .unwrap()
        .iter()
        .find(|report| report["title"] == title)
        .unwrap()["content"]
        .as_str()
        .unwrap()
}

/// The header with its `Time` line, which is now, checked for its form and taken out.
fn timeless(header: &str) -> String {
    let lines: Vec<&str> = header.lines().collect();
    let time = lines.iter().find(|line| line.starts_with("Time ")).unwrap();
    // date('r'): `Thu, 19 Nov 2026 10:00:00 +0000`.
    let date = time.strip_prefix("Time ").unwrap();
    assert_eq!(date.len(), 31, "{date}");
    assert_eq!(&date[3..5], ", ", "{date}");
    lines
        .iter()
        .filter(|line| !line.starts_with("Time "))
        .copied()
        .collect::<Vec<_>>()
        .join("\n")
}

#[tokio::test]
async fn without_a_crash_the_page_reports_nothing() {
    let lab = reporter();
    // The page skips minfree and bounds.
    crash_file(&lab, "minfree", "2048\n");
    crash_file(&lab, "bounds", "1\n");
    let page = get(&lab, None).await;
    assert_eq!(page["has_crashed"], false);
    assert_eq!(page["message"], "No issues were detected.");
    assert_eq!(page["reports"], json!([]));
    assert_eq!(page["pconfig"]["Email"], "");
}

#[tokio::test]
async fn a_crash_shows_every_report_the_page_shows() {
    let lab = reporter();
    let core = crash_file(&lab, "textdump.tar.0", "panic: boom\n\n");
    let big = crash_file(&lab, "vmcore.0", &"x".repeat(450_001));
    crash_file(&lab, "minfree", "2048\n");
    std::fs::write(&lab.state.php_errors_log, "[19-Nov-2026] PHP Warning: x\n").unwrap();
    std::fs::write(&lab.state.dmesg_boot, "Copyright (c) 1992-2026\n").unwrap();
    let page = get(&lab, Some("Mozilla/5.0 test")).await;
    assert_eq!(page["has_crashed"], true);
    assert_eq!(page["is_prod"], true);
    assert_eq!(page["message"], "An issue was detected.");
    let (core, big) = (core.display().to_string(), big.display().to_string());
    assert_eq!(
        titles(&page),
        [
            "System Information",
            "PHP Errors",
            "dmesg.boot",
            &core,
            &big
        ]
    );
    assert_eq!(
        timeless(report(&page, "System Information")),
        "User-Agent Mozilla/5.0 test\n\
         FreeBSD 15.1-RELEASE-p8 stable/26.7-n284369-650e2eeef125 SMP amd64\n\
         OPNsense 26.7.11 92892df20\n\
         Plugins os-theme-rebellion\n\
         OpenSSL 3.0.16\n\
         Python 3.13.5\n\
         PHP 8.5.8"
    );
    assert_eq!(report(&page, "PHP Errors"), "[19-Nov-2026] PHP Warning: x");
    assert_eq!(report(&page, "dmesg.boot"), "Copyright (c) 1992-2026");
    assert_eq!(report(&page, &core), "panic: boom");
    assert_eq!(
        report(&page, &big),
        "File too big to process. It will not be submitted automatically."
    );
}

#[tokio::test]
async fn a_development_deployment_cannot_send() {
    let lab = reporter();
    let path = lab.dir.path().join("config.xml");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(
        &path,
        text.replacen(
            "<system>",
            "<system><deployment>development</deployment>",
            1,
        ),
    )
    .unwrap();
    crash_file(&lab, "textdump.tar.0", "panic\n");
    let page = get(&lab, None).await;
    assert_eq!(page["is_prod"], false);
    assert_eq!(
        page["message"],
        "Development deployment is configured so crash reports cannot be sent."
    );
}

#[tokio::test]
async fn the_reporter_answers_like_the_page() {
    // new: a report to fill in, whatever there is.
    let lab = reporter();
    let page = submit(&lab, json!({"Submit": "new", "Email": "", "Desc": ""})).await;
    assert_eq!(page["has_crashed"], true);
    assert_eq!(page["message"], "An issue was detected.");
    assert_eq!(titles(&page), ["System Information"]);

    // no: everything there goes, nothing is written or sent.
    let lab = reporter();
    let core = crash_file(&lab, "textdump.tar.0", "panic\n");
    std::fs::write(&lab.state.php_errors_log, "err\n").unwrap();
    let before = config(&lab);
    let page = submit(&lab, json!({"Submit": "no", "Email": "", "Desc": ""})).await;
    assert_eq!(page["has_crashed"], false);
    assert_eq!(
        page["message"],
        "Please consider submitting a crash report if the error persists."
    );
    assert!(!core.exists());
    assert!(!lab.state.php_errors_log.exists());
    assert_eq!(config(&lab), before);
    assert!(!lab.configd.sent().contains(&UPLOAD.to_string()));

    // yes, with a crash: the contact stored, the header written, too-big files gone, the
    // helper uploads.
    let lab = reporter();
    crash_file(&lab, "textdump.tar.0", "panic\n");
    let big = crash_file(&lab, "vmcore.0", &"x".repeat(450_001));
    let page = submit(
        &lab,
        json!({"Submit": "yes", "Email": " me@example.org ", "Desc": " It broke. "}),
    )
    .await;
    assert_eq!(page["has_crashed"], false, "{page}");
    assert_eq!(
        page["message"],
        "Thank you for submitting this crash report."
    );
    assert_eq!(page["failed_steps"], json!([]));
    assert!(!big.exists());
    let header =
        std::fs::read_to_string(lab.state.crash_dir.join("crashreport_header.txt")).unwrap();
    assert!(
        header.ends_with("PHP 8.5.8\nEmail me@example.org\nDescription\n\nIt broke."),
        "{header}"
    );
    let saved = config(&lab);
    assert!(saved.contains("<contact_email>me@example.org</contact_email>"));
    assert!(saved.contains("Updated crash reporter contact email."));
    assert_eq!(lab.configd.sent().last().unwrap(), UPLOAD);

    // yes, with nothing to send: the report form again, the stored contact removed.
    let lab = reporter();
    let path = lab.dir.path().join("config.xml");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(
        &path,
        text.replacen(
            "<system>",
            "<system><contact_email>old@example.org</contact_email>",
            1,
        ),
    )
    .unwrap();
    assert_eq!(get(&lab, None).await["pconfig"]["Email"], "old@example.org");
    let page = submit(
        &lab,
        json!({"Submit": "yes", "Email": "", "Desc": "only words"}),
    )
    .await;
    assert_eq!(page["has_crashed"], true);
    assert_eq!(
        page["message"],
        "This crash report contains no actual crash information. If you want to submit a problem please fill out your e-mail and description below."
    );
    assert!(timeless(report(&page, "System Information"))
        .ends_with("PHP 8.5.8\nDescription\n\nonly words"));
    let saved = config(&lab);
    assert!(!saved.contains("old@example.org"));
    assert!(saved.contains("Removed crash reporter contact email."));
    assert!(!lab.configd.sent().contains(&UPLOAD.to_string()));
}
