//! Services: Monit's API (`Monit/Api/{Settings,Service,Status}Controller.php`) against the
//! stock answers recorded on the throwaway VM in the `monit` state (tools/goldens/recipes.txt:
//! the lab's alerts, tests and services, Monit and its httpd running): every settings action,
//! the model's own messages, a save refused to a user without page-all once it validates,
//! the service, and Monit's status page as XML and text, refused formats, a wrong httpd
//! password (401) and Monit stopped.

use crate::lab::{lab_with, replay_guided, with_monit_lab, Lab};

fn monit_lab() -> Lab {
    let lab = lab_with(&[]);
    with_monit_lab(&lab);
    lab
}

/// The guest steps' equivalents: `limited` given Services: Monit's privilege; the httpd
/// password changed and Monit stopped show only in configd's recorded answers.
fn guests(lab: &Lab) -> impl FnMut(&str) + '_ {
    let path = lab.dir.path().join("config.xml");
    move |name| match name {
        "monit_settings_user_swap" => {
            let config = std::fs::read_to_string(&path).unwrap();
            let from = "<priv>page-diagnostics-backup-restore</priv>";
            assert!(config.contains(from));
            std::fs::write(
                &path,
                config.replacen(from, "<priv>page-services-monit</priv>", 1),
            )
            .unwrap();
        }
        "monit_status_wrong_password" | "monit_stopped_stop" => {}
        other => panic!("unknown guest step {other}"),
    }
}

/// The root password as http.sh masks it everywhere, inside the defaults' script paths
/// (`/usr/local/opnsense/…`) too.
fn root_masked(text: &str) -> String {
    text.replace(crate::lab::ROOT_PASSWORD, "<secret>")
}

/// Monit's live values (times, counters, ids) as `0`, in both answers: the configd answer
/// replayed was recorded moments before the stock one.
fn live(text: &str) -> String {
    let text = root_masked(text);
    let mut out = String::with_capacity(text.len());
    let mut digits = false;
    for c in text.chars() {
        if c.is_ascii_digit() {
            if !digits {
                out.push('0');
            }
            digits = true;
        } else {
            digits = false;
            out.push(c);
        }
    }
    out
}

#[tokio::test]
async fn the_monit_settings_answer_like_php_in_sequence() {
    let lab = monit_lab();
    let checked = replay_guided(
        &lab,
        |name| name.starts_with("monit_settings_"),
        root_masked,
        guests(&lab),
    )
    .await;
    assert_eq!(checked, 35);
}

#[tokio::test]
async fn the_monit_service_and_status_answer_like_php() {
    let lab = monit_lab();
    // What reconfigure asks besides the recorded status: the template and Monit's reload.
    lab.configd.answer("template reload 'OPNsense/Monit'", "OK");
    lab.configd.answer("'monit' reload", "OK");
    let checked = replay_guided(
        &lab,
        |name| {
            name.starts_with("monit_service_")
                || name.starts_with("monit_status_")
                || name.starts_with("monit_stopped_")
        },
        live,
        guests(&lab),
    )
    .await;
    assert_eq!(checked, 9);
}

/// setBase() validates the whole model, and Monit's pass stores every test's type from its
/// condition: an unrelated service's set rewrites a test whose stored type is stale.
#[tokio::test]
async fn set_service_rederives_test_types() {
    let lab = monit_lab();
    let path = lab.dir.path().join("config.xml");
    let config = std::fs::read_to_string(&path).unwrap();
    // LabCustom ("lab custom condition", Custom) stored as UID.
    let stale = config.replacen(
        "<name>LabCustom</name>\n        <type>Custom</type>",
        "<name>LabCustom</name>\n        <type>UID</type>",
        1,
    );
    assert_ne!(stale, config);
    std::fs::write(&path, stale).unwrap();
    let (session, token) =
        crate::lab::sign_in(&lab.router, "root", crate::lab::ROOT_PASSWORD).await;
    let answer = crate::lab::send(
        &lab.router,
        "POST",
        "/api/monit/settings/set_service/a4595526-ffc7-4f37-acae-92a09edad94e",
        &[
            ("cookie", format!("ferrowall_session={session}")),
            ("x-csrftoken", token),
            ("content-type", "application/json".into()),
        ],
        r#"{"service":{"description":"lab process changed"}}"#,
    )
    .await;
    assert_eq!(answer.body, r#"{"result":"saved"}"#);
    let saved = std::fs::read_to_string(&path).unwrap();
    assert!(saved.contains("<name>LabCustom</name>\n        <type>Custom</type>"));
}
