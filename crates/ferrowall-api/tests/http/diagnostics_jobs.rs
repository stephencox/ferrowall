//! Interfaces: Diagnostics: Ping and Packet Capture (`Diagnostics/Api/PingController.php`,
//! `PacketCaptureController.php`), against the stock API's sequences recorded on the
//! throwaway VM (`diagnostics_jobs_`): a job set up, started, stopped, looked at and
//! removed, with the job file PHP left behind.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use crate::lab::{lab_with, recording, replay, replay_masked, send, sign_in, Lab, ROOT_PASSWORD};

/// The lab, configd answering each job command on any job id with what PHP passed on
/// (`remove` once only, as configd fails a job already removed).
fn jobs_lab(kind: &str) -> Lab {
    let lab = lab_with(&[]);
    let body = |name: &str| recording(name)["body"].as_str().unwrap().to_string();
    let prefix = format!("diagnostics_jobs_{kind}_");
    let configd = if kind == "ping" {
        "interface ping"
    } else {
        "interface capture"
    };
    let start = body(&format!("{prefix}start"));
    let stop = body(&format!("{prefix}stop"));
    let remove = body(&format!("{prefix}remove"));
    let removed = Arc::new(AtomicUsize::new(0));
    let configd = configd.to_string();
    lab.configd.handle(move |action| {
        let job = |command: &str| action.starts_with(&format!("{configd} {command} '"));
        if job("start") {
            return Some(start.clone());
        }
        if job("stop") {
            return Some(stop.clone());
        }
        if job("remove") {
            let first = removed.fetch_add(1, Ordering::SeqCst) == 0;
            return Some(if first { remove.clone() } else { String::new() });
        }
        None
    });
    lab
}

fn the_sequence(kind: &'static str) -> impl Fn(&str) -> bool {
    move |name| {
        name.starts_with(&format!("diagnostics_jobs_{kind}_")) && !name.ends_with("_download")
    }
}

/// The recordings' `<uuid>` stands for a job id in configd's answers too, which the API
/// escapes as it escapes any answer for a session client.
fn placeholder(text: &str) -> String {
    text.replace("&lt;uuid&gt;", "<uuid>")
}

#[tokio::test]
async fn the_ping_jobs_answer_like_php_in_sequence() {
    let lab = jobs_lab("ping");
    assert_eq!(
        replay_masked(&lab, the_sequence("ping"), placeholder).await,
        9
    );
}

#[tokio::test]
async fn the_capture_jobs_answer_like_php_in_sequence() {
    let lab = jobs_lab("capture");
    assert_eq!(
        replay_masked(&lab, the_sequence("capture"), placeholder).await,
        10
    );
}

/// The settings a job's file holds, byte for byte as `json_encode()` wrote them on the
/// throwaway (an option list as its selected keys; `/` and non-ASCII escaped).
#[tokio::test]
async fn a_job_file_holds_what_php_writes() {
    for (kind, dir) in [("ping", "ping"), ("capture", "captures")] {
        let lab = jobs_lab(kind);
        replay(&lab, |name| name == format!("diagnostics_jobs_{kind}_set")).await;
        let dir = lab.state.system.tmp_dir().join(dir);
        let files: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().collect();
        assert_eq!(files.len(), 1, "{kind}");
        let ours = std::fs::read_to_string(files[0].path()).unwrap();
        let php = recording(&format!("diagnostics_jobs_{kind}_file"));
        assert_eq!(ours, php["body"].as_str().unwrap(), "{kind}");
    }
}

async fn download(lab: &Lab, session: &str, job: &str) -> crate::lab::Answer {
    send(
        &lab.router,
        "GET",
        &format!("/api/diagnostics/packet_capture/download/{job}"),
        &[("cookie", format!("ferrowall_session={session}"))],
        "",
    )
    .await
}

/// Review Focus 4: the download sends the file configd's archive names, with PHP's
/// headers; a job id reaches configd as one quoted parameter, and when configd names no
/// file (or one that isn't there) nothing is sent.
#[tokio::test]
async fn a_capture_download_streams_only_what_configd_names() {
    let lab = lab_with(&[]);
    let archive = lab.dir.path().join("lab-capture.zip");
    std::fs::write(&archive, "PK\u{3}\u{4} the capture").unwrap();
    lab.configd.answer(
        "interface capture archive 'job1'",
        &serde_json::json!({ "filename": archive, "status": "ok" }).to_string(),
    );
    lab.configd.answer(
        "interface capture archive 'gone'",
        r#"{"filename":"/nonexistent/gone.zip","status":"ok"}"#,
    );
    lab.configd.answer(
        "interface capture archive 'x;cat'",
        r#"{"status":"failed"}"#,
    );
    let (session, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let sent = download(&lab, &session, "job1").await;
    assert_eq!(sent.body, "PK\u{3}\u{4} the capture");
    let header = |name: &str| {
        sent.headers
            .iter()
            .find(|(found, _)| found == name)
            .map(|(_, value)| value.as_str())
    };
    assert_eq!(header("content-type"), Some("application/octet-stream"));
    assert_eq!(
        header("content-disposition"),
        Some("attachment; filename=lab-capture.zip")
    );
    assert_eq!(header("content-length"), Some("16"));
    for job in ["x;cat", "gone"] {
        let refused = download(&lab, &session, job).await;
        assert_eq!(refused.body, "", "{job}");
        assert_eq!(
            refused.content_type.as_deref(),
            Some("text/html; charset=UTF-8"),
            "{job}"
        );
    }
    assert!(lab
        .configd
        .sent()
        .contains(&"interface capture archive 'x;cat'".to_string()));
}
