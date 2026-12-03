//! System: Settings: Administration: `www/system_advanced_admin.php` at
//! `/ferrowall/www/system_advanced_admin.php`, against the stock page's saves recorded on the
//! throwaway VM (tools/goldens/legacy.sh).

use serde_json::{json, Value};

use crate::lab::ROOT_PASSWORD;
use crate::legacy::{changes, config, form, lab, pluginctl_log, post, recordings, testdata};

const PAGE: &str = "/ferrowall/www/system_advanced_admin.php";

/// A message as the recorder reads it off the page: its tags left out.
fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for c in text.chars() {
        match c {
            '<' => tag = true,
            '>' => tag = false,
            c if !tag => out.push(c),
            _ => {}
        }
    }
    out
}

fn saved(case: &Value) -> bool {
    case["input_errors"] == json!([])
}

#[tokio::test]
async fn administration_saves_write_what_php_writes() {
    let mut checked = 0;
    for (name, case) in recordings("admin_") {
        if !saved(&case) {
            continue;
        }
        let lab = lab(&case);
        let before = config(&lab);
        let (status, answer) = post(
            &lab,
            PAGE,
            "root",
            ROOT_PASSWORD,
            &form(&case["posted"]),
            true,
        )
        .await;
        assert_eq!(status, 200, "{name}");
        assert_eq!(answer["result"], "saved", "{name}: {answer}");
        // With a web GUI restart the page shows its reload notice instead of the message.
        if let Some(message) = case["savemsg"].as_str() {
            assert_eq!(
                plain(answer["savemsg"].as_str().unwrap()),
                message,
                "{name}"
            );
        }
        assert_eq!(answer["restart_url"], case["restart_url"], "{name}");
        assert_eq!(changes(&before, &config(&lab)), case["changes"], "{name}");
        checked += 1;
    }
    assert_eq!(checked, 11);
}

#[tokio::test]
async fn administration_messages_are_phps_in_order() {
    let mut checked = 0;
    for (name, case) in recordings("admin_") {
        if saved(&case) {
            continue;
        }
        let lab = lab(&case);
        let (_, answer) = post(
            &lab,
            PAGE,
            "root",
            ROOT_PASSWORD,
            &form(&case["posted"]),
            true,
        )
        .await;
        assert_eq!(answer["result"], "failed", "{name}");
        assert_eq!(answer["input_errors"], case["input_errors"], "{name}");
        checked += 1;
    }
    assert_eq!(checked, 9);
}

#[tokio::test]
async fn an_invalid_save_writes_nothing_and_runs_nothing() {
    let case = testdata("admin_many_errors.json");
    let lab = lab(&case);
    let before = config(&lab);
    post(
        &lab,
        PAGE,
        "root",
        ROOT_PASSWORD,
        &form(&case["posted"]),
        true,
    )
    .await;
    assert_eq!(config(&lab), before);
    assert!(pluginctl_log(&lab).is_empty());
    assert!(!lab
        .configd
        .sent()
        .iter()
        .any(|event| event.contains("restart")));
}

#[tokio::test]
async fn the_web_gui_restarts_only_when_php_would() {
    for (name, case) in recordings("admin_") {
        if !saved(&case) {
            continue;
        }
        let lab = lab(&case);
        post(
            &lab,
            PAGE,
            "root",
            ROOT_PASSWORD,
            &form(&case["posted"]),
            true,
        )
        .await;
        let restarted = lab
            .configd
            .sent()
            .contains(&"&webgui restart 3".to_string());
        assert_eq!(restarted, !case["restart_url"].is_null(), "{name}");
    }
}

#[tokio::test]
async fn ssh_is_restarted_detached() {
    let case = testdata("admin_ssh_options.json");
    let lab = lab(&case);
    post(
        &lab,
        PAGE,
        "root",
        ROOT_PASSWORD,
        &form(&case["posted"]),
        true,
    )
    .await;
    let sent = lab.configd.sent();
    let at = |event: &str| {
        sent.iter()
            .position(|sent| sent == event)
            .unwrap_or_else(|| panic!("{event} not in {sent:?}"))
    };
    // 26.7.10: configd's actions after the save: the filter, the login, the resolver, DNS
    // and DHCP, then sshd detached.
    let steps = [
        "filter reload",
        "service restart login",
        "dns reload",
        "plugins configure dns",
        "plugins configure dhcp",
        "&openssh restart",
    ];
    for pair in steps.windows(2) {
        assert!(at(pair[0]) < at(pair[1]), "{pair:?} in {sent:?}");
    }
    assert!(pluginctl_log(&lab).is_empty());
}

#[tokio::test]
async fn the_get_lists_what_the_page_draws() {
    let case = testdata("admin_unchanged.json");
    let lab = lab(&case);
    let (session, _) = crate::lab::sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let answer = crate::lab::send(
        &lab.router,
        "GET",
        PAGE,
        &[("cookie", format!("ferrowall_session={session}"))],
        "",
    )
    .await;
    let page: Value = serde_json::from_str(&answer.body).unwrap();
    assert_eq!(page["pconfig"]["webguiproto"], "http");
    assert_eq!(page["pconfig"]["enablesshd"], "enabled");
    assert_eq!(page["interfaces"], json!([{"name": "lan", "descr": "LAN"}]));
    assert_eq!(page["authmodes"], json!(["Local Database"]));
    assert!(page["ssh"]["kex"]
        .as_array()
        .unwrap()
        .contains(&json!("curve25519-sha256")));
    assert!(page["ciphers"]
        .as_object()
        .unwrap()
        .contains_key("TLS_AES_128_GCM_SHA256"));
    assert_eq!(page["groups"], json!(["admins"]));
}
