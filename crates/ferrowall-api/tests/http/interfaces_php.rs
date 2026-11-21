//! An interface's own page: `www/interfaces.php` at `/ferrowall/www/interfaces.php`, against
//! the stock page's saves recorded on the throwaway VM (tools/goldens/legacy.sh `ifpage_`),
//! from the lab's `opt1` (vtnet1), `opt2` (the PPPoE link) and `opt3` (the wtap clone): what
//! each save writes to the config, the page's messages, and the pending Apply it leaves in
//! `/tmp/.interfaces.apply` and `/tmp/interfaces.dirty` as the stock page does.

use std::os::unix::fs::PermissionsExt;

use serde_json::Value;

use crate::lab::{send, sign_in, Lab, ROOT_PASSWORD};
use crate::legacy::{changes, config, form, lab, post, recordings, testdata};

const PAGE: &str = "/ferrowall/www/interfaces.php";

/// The saves this task's page covers: static addresses, the generic and hardware settings,
/// the disable path, two saves before an Apply.
const SAVES: &[&str] = &[
    "static_v4",
    "static_v6",
    "both_static",
    "mtu_mss",
    "mac_upper",
    "flags",
    "hardware",
    "disable",
    "two_saves",
    "dhcp4_basic",
    "dhcp4_advanced",
    "dhcp4_override",
    "ppp_pppoe",
    "ppp_pppoe_v6",
];

fn path(case: &Value) -> String {
    let page = case["page"].as_str().unwrap_or_default();
    let query = page.split_once('?').map_or("", |(_, query)| query);
    format!("{PAGE}?{query}")
}

fn pending(lab: &Lab) -> std::path::PathBuf {
    lab.dir.path().join("tmp/.interfaces.apply")
}

fn dirty(lab: &Lab) -> std::path::PathBuf {
    lab.dir.path().join("tmp/interfaces.dirty")
}

/// The case's lab, the interfaces helper answering as on the guest: Apply and destroy
/// done, a clone wtap can't make in the mode (a test clone for an access point) not made.
fn new_lab(case: &Value) -> Lab {
    let lab = lab(case);
    lab.configd.handle(|event| {
        if event.starts_with("ferrowall interfaces clone ") {
            return Some(String::new());
        }
        (event.starts_with("ferrowall interfaces apply")
            || event.starts_with("ferrowall interfaces destroy "))
        .then(|| "OK".to_string())
    });
    lab
}

/// The case's earlier posts, then its own; the answer of the last.
async fn replay(lab: &Lab, case: &Value) -> Value {
    for posted in case["before_posted"].as_array().into_iter().flatten() {
        let (status, _) = post(lab, &path(case), "root", ROOT_PASSWORD, &form(posted), true).await;
        assert_eq!(status, 200);
    }
    let (status, answer) = post(
        lab,
        &path(case),
        "root",
        ROOT_PASSWORD,
        &form(&case["posted"]),
        true,
    )
    .await;
    assert_eq!(status, 200);
    answer
}

/// What the recorder found in a file: its mode and its content, or nothing.
fn recorded_file(case: &Value, path: &str) -> Option<(String, String)> {
    let found = case["files"][path]
        .as_str()
        .filter(|text| !text.is_empty())?;
    let (mode, content) = found.split_once('\n').unwrap_or((found, ""));
    Some((mode.to_string(), content.to_string()))
}

#[tokio::test]
async fn interface_saves_write_what_php_writes() {
    for name in SAVES {
        let case = testdata(&format!("ifpage_{name}.json"));
        let lab = new_lab(&case);
        let before = config(&lab);
        let answer = replay(&lab, &case).await;
        assert_eq!(answer["result"], "saved", "{name}: {answer}");
        assert_eq!(answer["location"], case["location"], "{name}");
        assert_eq!(changes(&before, &config(&lab)), case["changes"], "{name}");
    }
}

#[tokio::test]
async fn interface_messages_are_phps_in_order() {
    let mut checked = 0;
    for (name, case) in recordings("ifpage_") {
        if case["status"] == 302 {
            continue;
        }
        let lab = new_lab(&case);
        let before = config(&lab);
        let answer = replay(&lab, &case).await;
        assert_eq!(answer["result"], "failed", "{name}: {answer}");
        assert_eq!(answer["input_errors"], case["input_errors"], "{name}");
        assert_eq!(config(&lab), before, "{name}");
        assert!(!pending(&lab).exists(), "{name}");
        checked += 1;
    }
    assert_eq!(checked, 32);
}

#[tokio::test]
async fn a_save_marks_the_interfaces_dirty_and_records_the_running_config() {
    for name in ["static_v4", "disable", "mac_upper"] {
        let case = testdata(&format!("ifpage_{name}.json"));
        let lab = new_lab(&case);
        replay(&lab, &case).await;
        let (_, content) = recorded_file(&case, "/tmp/.interfaces.apply").unwrap();
        assert_eq!(
            std::fs::read_to_string(pending(&lab)).unwrap(),
            content,
            "{name}"
        );
        // 26.7 leaves it 0644 though it holds the PPP passwords; ferrowall writes 0600.
        let mode = std::fs::metadata(pending(&lab))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600, "{name}");
        assert!(dirty(&lab).exists(), "{name}");
    }
}

#[tokio::test]
async fn a_second_save_before_apply_keeps_the_running_config() {
    let case = testdata("ifpage_two_saves.json");
    let lab = new_lab(&case);
    replay(&lab, &case).await;
    let (_, content) = recorded_file(&case, "/tmp/.interfaces.apply").unwrap();
    assert_eq!(std::fs::read_to_string(pending(&lab)).unwrap(), content);
    assert!(
        content.contains(r#"s:5:"descr";s:9:"LABSTATIC""#),
        "the first save's"
    );
}

#[tokio::test]
async fn apply_runs_the_helper_then_redirects() {
    let case = testdata("ifpage_apply.json");
    let lab = new_lab(&case);
    let answer = replay(&lab, &case).await;
    assert_eq!(answer["location"], case["location"]);
    assert_eq!(answer["failed_steps"], serde_json::json!([]));
    let sent = lab.configd.sent();
    assert_eq!(
        sent.iter()
            .filter(|event| event.starts_with("ferrowall interfaces"))
            .collect::<Vec<_>>(),
        ["ferrowall interfaces apply"]
    );
    // Nothing pending: Apply does nothing and runs nothing, as the stock page does.
    let case = testdata("ifpage_apply_clean.json");
    let lab = new_lab(&case);
    let answer = replay(&lab, &case).await;
    assert_eq!(answer["location"], case["location"]);
    assert!(!lab
        .configd
        .sent()
        .iter()
        .any(|event| event.starts_with("ferrowall interfaces")));
}

#[tokio::test]
async fn a_failed_apply_keeps_the_pending_changes() {
    let case = testdata("ifpage_apply.json");
    let lab = lab(&case);
    lab.configd
        .answer("ferrowall interfaces apply", "Execute error");
    let answer = replay(&lab, &case).await;
    assert_eq!(
        answer["failed_steps"],
        serde_json::json!(["ferrowall interfaces apply"])
    );
    assert!(pending(&lab).exists());
    assert!(dirty(&lab).exists());
}

#[tokio::test]
async fn an_unknown_interface_is_redirected_and_never_written() {
    let case = testdata("ifpage_unknown_if.json");
    let lab = new_lab(&case);
    let (session, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let cookie = ("cookie", format!("ferrowall_session={session}"));
    for query in ["if=nope", "if=", "if=../conf", ""] {
        let answer = send(
            &lab.router,
            "GET",
            &format!("{PAGE}?{query}"),
            std::slice::from_ref(&cookie),
            "",
        )
        .await;
        let answer: Value = serde_json::from_str(&answer.body).unwrap();
        assert_eq!(answer["redirect"], "/ui/interfaces/assignment", "{query}");
    }
    // 26.7 records a pending Apply for an interface named "" (upstream-php-bugs #19);
    // ferrowall writes nothing and sends the browser to the assignments, as its GET does.
    let before = config(&lab);
    let answer = replay(&lab, &case).await;
    assert_eq!(answer["redirect"], "/ui/interfaces/assignment");
    assert_eq!(config(&lab), before);
    assert!(!pending(&lab).exists());
    assert!(!dirty(&lab).exists());
}

#[tokio::test]
async fn a_pppoe_interface_offers_pppoe_and_pppoev6_only() {
    let case = testdata("ifpage_ppp_pppoe.json");
    let lab = new_lab(&case);
    let (session, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let cookie = ("cookie", format!("ferrowall_session={session}"));
    let get = |name: &'static str| {
        let cookie = cookie.clone();
        let lab = &lab;
        async move {
            let answer = send(
                &lab.router,
                "GET",
                &format!("{PAGE}?if={name}"),
                &[cookie],
                "",
            )
            .await;
            serde_json::from_str::<Value>(&answer.body).unwrap()
        }
    };
    let keys = |list: &Value| -> Vec<String> {
        list.as_array()
            .unwrap()
            .iter()
            .map(|pair| pair[0].as_str().unwrap().to_string())
            .collect()
    };
    let ppp = get("opt2").await;
    assert_eq!(keys(&ppp["types4"]), ["none", "pppoe"]);
    assert_eq!(
        keys(&ppp["types6"]),
        [
            "none",
            "staticv6",
            "dhcp6",
            "linklocal",
            "slaac",
            "pppoev6",
            "6rd",
            "6to4",
            "idassoc6",
            "track6"
        ]
    );
    assert_eq!(ppp["pconfig"]["ports"], "vtnet2");
    assert_eq!(ppp["pppid"], 0);
    let plain = get("opt1").await;
    assert_eq!(keys(&plain["types4"]), ["none", "staticv4", "dhcp"]);
}

#[tokio::test]
async fn the_advanced_dhcp_options_are_refused_to_a_non_admin() {
    let case = testdata("ifpage_dhcp4_advanced.json");
    let lab = new_lab(&case);
    // The lab's limited user, allowed this page (page-interfaces) but not page-all.
    let file = lab.dir.path().join("config.xml");
    let xml = std::fs::read_to_string(&file).unwrap();
    let limited = "<priv>page-diagnostics-backup-restore</priv>";
    assert!(xml.contains(limited));
    let xml = xml.replacen(
        limited,
        &format!("{limited}<priv>page-interfaces</priv>"),
        1,
    );
    std::fs::write(&file, xml).unwrap();
    let before = config(&lab);
    let (status, answer) = post(
        &lab,
        &path(&case),
        "limited",
        crate::lab::LIMITED_PASSWORD,
        &form(&case["posted"]),
        true,
    )
    .await;
    assert_eq!(status, 200, "{answer}");
    // `userIsAdmin($_SESSION['Username'])`, the message as interfaces.php has it.
    assert_eq!(
        answer["input_errors"],
        serde_json::json!(["Advanced options may only be edited by system administrators due to the increased possibility of privilege escalation."])
    );
    assert_eq!(config(&lab), before);
}

#[tokio::test]
async fn ipv6_saves_write_what_php_writes() {
    let mut cases: Vec<(String, Value)> = recordings("ifpage_v6_")
        .into_iter()
        .filter(|(_, case)| case["status"] == 302)
        .collect();
    // LAN is an identity association: its save rewrites the track6 settings.
    cases.push((
        "lan_unchanged".into(),
        testdata("ifpage_lan_unchanged.json"),
    ));
    assert!(cases.len() > 8, "{}", cases.len());
    for (name, case) in cases {
        let lab = new_lab(&case);
        let before = config(&lab);
        let answer = replay(&lab, &case).await;
        assert_eq!(answer["result"], "saved", "{name}: {answer}");
        assert_eq!(changes(&before, &config(&lab)), case["changes"], "{name}");
    }
}

#[tokio::test]
async fn a_track6_prefix_id_clash_is_refused_with_phps_message() {
    for (name, message) in [
        (
            "track6_clash",
            "You specified an IPv6 prefix ID that is already in use.",
        ),
        (
            "track6_range_clash",
            "You specified an IPv6 prefix range that is already in use.",
        ),
        (
            "track6_out_of_range",
            "You specified an IPv6 prefix ID that is out of range.",
        ),
    ] {
        let case = testdata(&format!("ifpage_v6_{name}.json"));
        assert_eq!(
            case["input_errors"],
            serde_json::json!([message]),
            "{name}: the recording"
        );
        let lab = new_lab(&case);
        let answer = replay(&lab, &case).await;
        assert_eq!(answer["input_errors"], case["input_errors"], "{name}");
    }
}

#[tokio::test]
async fn wireless_saves_write_what_php_writes() {
    let mut checked = 0;
    for (name, case) in recordings("ifpage_wifi_") {
        if case["status"] != 302 {
            continue;
        }
        let lab = new_lab(&case);
        let before = config(&lab);
        let answer = replay(&lab, &case).await;
        assert_eq!(answer["result"], "saved", "{name}: {answer}");
        assert_eq!(changes(&before, &config(&lab)), case["changes"], "{name}");
        checked += 1;
    }
    assert_eq!(checked, 4);
}

#[tokio::test]
async fn a_refused_mode_change_keeps_the_mode_and_destroys_nothing() {
    let case = testdata("ifpage_wifi_mode_refused.json");
    let lab = new_lab(&case);
    let before = config(&lab);
    let answer = replay(&lab, &case).await;
    assert_eq!(answer["input_errors"], case["input_errors"]);
    assert_eq!(config(&lab), before);
    let sent = lab.configd.sent();
    assert!(
        sent.contains(
            &"ferrowall interfaces clone 'wtap0_wlan1_' 'wtap0_wlan1' 'hostap'".to_string()
        ),
        "{sent:?}"
    );
    assert!(!sent
        .iter()
        .any(|event| event.starts_with("ferrowall interfaces destroy")));
}

#[tokio::test]
async fn wireless_secrets_never_reach_configd() {
    let case = testdata("ifpage_wifi_wpa.json");
    let lab = new_lab(&case);
    let answer = replay(&lab, &case).await;
    assert_eq!(answer["result"], "saved");
    for secret in ["lab-wifi-passphrase", "lab-radius-secret"] {
        for event in lab.configd.sent() {
            assert!(!event.contains(secret), "{event}");
        }
        assert!(!answer.to_string().contains(secret));
    }
}

#[tokio::test]
async fn status_wireless_lists_what_ifconfig_lists() {
    let case = testdata("status_wireless_opt3.json");
    let lab = new_lab(&case);
    lab.configd.handle(|event| {
        event
            .starts_with("ferrowall interfaces scan ")
            .then(|| "OK".into())
    });
    let (session, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let cookie = ("cookie", format!("ferrowall_session={session}"));
    let get = |query: &'static str| {
        let cookie = cookie.clone();
        let lab = &lab;
        async move {
            let path = format!("/ferrowall/www/status_wireless.php{query}");
            serde_json::from_str::<Value>(
                &send(&lab.router, "GET", &path, &[cookie], "").await.body,
            )
            .unwrap()
        }
    };
    // The guest's radio saw no peers: both of the page's tables are empty.
    assert!(!case["answer"].as_str().unwrap().contains("<td>"));
    let page = get("?if=opt3").await;
    assert_eq!(page["scan"], serde_json::json!([]));
    assert_eq!(page["stations"], serde_json::json!([]));
    assert_eq!(get("").await["redirect"], "/index.php");
    assert_eq!(
        get("?if=opt3&rescanwifi=1").await["redirect"],
        "/status_wireless.php?if=opt3"
    );
    assert!(lab
        .configd
        .sent()
        .contains(&"ferrowall interfaces scan 'wtap0_wlan1'".to_string()));
}
