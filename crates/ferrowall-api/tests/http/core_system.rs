//! Power: `Core/Api/SystemController.php` (reboot, halt, the system status behind every
//! page's header) against the stock answers recorded on the throwaway VM: `power_system_` in
//! the `power` state (power_seed.sh's pf load error, crash dump and Unbound override),
//! `power_none_` on the golden box. configd's `system status` answers are recorded cases;
//! each entry's `age` moves with the clock and is masked on both sides (the wording is
//! `system.rs`'s own unit test). Reboot and halt are never sent to a box: their POSTs are
//! checked against the fake configd only.

use serde_json::json;

use crate::lab::{lab_with, replay_guided, send, sign_in, Lab, ROOT_PASSWORD};

/// `"age":"…"` as `<age>`.
pub(crate) fn without_age(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find("\"age\":\"") {
        let start = at + "\"age\":\"".len();
        out.push_str(&rest[..start]);
        out.push_str("<age>");
        let end = rest[start..]
            .find('"')
            .map_or(rest.len(), |close| start + close);
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// The `power` state: the golden config (the statuses are files configd reads, answered by
/// the recorded configd cases), and configd's answer to a dismissal (a script action:
/// `OK`), which isn't recorded since running it would dismiss before the HTTP case.
pub(crate) fn with_power_lab(lab: &Lab) {
    lab.configd.answer("system dismiss status firewall", "OK\n");
}

#[tokio::test]
async fn the_system_status_answers_like_php_in_sequence() {
    let lab = lab_with(&[]);
    with_power_lab(&lab);
    let path = lab.dir.path().join("config.xml");
    let (backup, status, cron, crash) = (
        "page-diagnostics-backup-restore",
        "page-system-status",
        "page-system-cron",
        "page-diagnostics-crash-reporter",
    );
    let checked = replay_guided(
        &lab,
        |name| name.starts_with("power_system_"),
        without_age,
        |name| {
            // The guest's sed steps: `limited` given System: Status, `deutsch` it added to
            // its own; `limited` the crash reporter too; both back.
            let pairs: Vec<(String, String)> = match name {
                "power_system_user_swap" => vec![
                    (
                        format!("<priv>{backup}</priv>"),
                        format!("<priv>{status}</priv>"),
                    ),
                    (
                        format!("<priv>{backup},{cron}</priv>"),
                        format!("<priv>{backup},{cron},{status}</priv>"),
                    ),
                ],
                "power_system_user_crash" => vec![(
                    format!("<priv>{status}</priv>"),
                    format!("<priv>{status}</priv><priv>{crash}</priv>"),
                )],
                "power_system_user_back" => vec![
                    (
                        format!("<priv>{status}</priv><priv>{crash}</priv>"),
                        format!("<priv>{backup}</priv>"),
                    ),
                    (
                        format!("<priv>{backup},{cron},{status}</priv>"),
                        format!("<priv>{backup},{cron}</priv>"),
                    ),
                ],
                other => panic!("unknown guest step {other}"),
            };
            let mut config = std::fs::read_to_string(&path).unwrap();
            for (from, to) in pairs {
                assert!(config.contains(&from), "{name}: {from}");
                config = config.replace(&from, &to);
            }
            std::fs::write(&path, config).unwrap();
        },
    )
    .await;
    assert_eq!(checked, 18);
}

/// `configdRun('system reboot', true)` and `('system halt', true)`: started detached on a
/// POST, `{"status":"ok"}` whatever configd says; a GET sends nothing.
#[tokio::test]
async fn reboot_and_halt_start_detached_and_answer_ok() {
    let lab = lab_with(&[]);
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let headers = [
        ("cookie", format!("ferrowall_session={session}")),
        ("x-csrftoken", token),
        ("content-type", "application/json".into()),
    ];
    for action in ["reboot", "halt"] {
        let path = format!("/api/core/system/{action}");
        let get = send(&lab.router, "GET", &path, &headers, "").await;
        assert_eq!(get.body, r#"{"status":"failed"}"#);
        assert!(!lab.configd.sent().iter().any(|sent| sent.contains(action)));
        let post = send(&lab.router, "POST", &path, &headers, "{}").await;
        assert_eq!(post.status, 200);
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&post.body).unwrap(),
            json!({"status": "ok"})
        );
        let sent = lab.configd.sent();
        assert_eq!(
            sent.iter()
                .filter(|event| event.as_str() == format!("&system {action}"))
                .count(),
            1,
            "{sent:?}"
        );
    }
}
