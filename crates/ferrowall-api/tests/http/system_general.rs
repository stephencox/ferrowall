//! System: Settings: General: `www/system_general.php` at `/ferrowall/www/system_general.php`,
//! against the stock page's saves recorded on the throwaway VM (tools/goldens/legacy.sh):
//! its messages, and what each save changed in the config.

use std::time::Duration;

use serde_json::{json, Value};

use crate::lab::{send, sign_in, LIMITED_PASSWORD, ROOT_PASSWORD};
use crate::legacy::{changes, config, form, lab, pluginctl_log, recordings, testdata};

const PAGE: &str = "/ferrowall/www/system_general.php";

#[tokio::test]
async fn general_settings_saves_write_what_php_writes() {
    let mut checked = 0;
    for (name, case) in recordings("general_") {
        if case["status"] != 302 {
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
        assert_eq!(answer["savemsg"], case["savemsg"], "{name}");
        assert_eq!(answer["failed_steps"], json!([]), "{name}");
        assert_eq!(changes(&before, &config(&lab)), case["changes"], "{name}");
        checked += 1;
    }
    assert_eq!(checked, 9);
}

#[tokio::test]
async fn general_settings_messages_are_phps_in_order() {
    let mut checked = 0;
    for (name, case) in recordings("general_") {
        if case["status"] == 302 {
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
    assert_eq!(checked, 12);
}

#[tokio::test]
async fn an_invalid_save_writes_nothing_and_runs_nothing() {
    let case = testdata("general_many_errors.json");
    let lab = lab(&case);
    let before = config(&lab);
    let sent_before = lab.configd.sent().len();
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
    let sent = lab.configd.sent();
    // Only what the validation reads.
    for event in &sent[sent_before..] {
        assert!(
            event.starts_with("interface ") || event.starts_with("system list"),
            "{event}"
        );
    }
}

#[tokio::test]
async fn the_steps_run_in_phps_order_after_the_save() {
    let case = testdata("general_dns_stale_route.json");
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
    // 26.7.10: the old server's host route by its family, then configd's actions in
    // order, all after the save.
    let steps = [
        "interface route del 'ipv4' '198.51.100.53'",
        "service restart timezone",
        "service restart hostname",
        "dns reload",
        "plugins configure dns",
        "plugins configure dhcp",
        "filter reload",
    ];
    for pair in steps.windows(2) {
        assert!(at(pair[0]) < at(pair[1]), "{pair:?} in {sent:?}");
    }
    assert!(pluginctl_log(&lab).is_empty());
}

#[tokio::test]
async fn a_failed_reload_is_reported_after_the_save() {
    let case = testdata("general_hostname.json");
    let lab = lab(&case);
    lab.configd.answer("dns reload", "Execute error\n");
    let (_, answer) = post(
        &lab,
        PAGE,
        "root",
        ROOT_PASSWORD,
        &form(&case["posted"]),
        true,
    )
    .await;
    assert_eq!(answer["result"], "saved");
    assert_eq!(answer["failed_steps"], json!(["dns reload"]));
    assert!(config(&lab).contains("<hostname>fw2</hostname>"));
    // The later steps ran all the same.
    let sent = lab.configd.sent();
    assert!(sent.contains(&"plugins configure dhcp".to_string()));
    assert_eq!(sent.last().unwrap(), "filter reload");
}

#[tokio::test]
async fn a_user_without_the_pages_privilege_is_refused() {
    let case = testdata("general_hostname.json");
    let lab = lab(&case);
    let before = config(&lab);
    let (status, answer) = post(
        &lab,
        PAGE,
        "limited",
        LIMITED_PASSWORD,
        &form(&case["posted"]),
        true,
    )
    .await;
    assert_eq!(status, 403);
    assert_eq!(answer, json!({"status": 403, "message": "Forbidden"}));
    assert_eq!(config(&lab), before);
    assert!(pluginctl_log(&lab).is_empty());
}

#[tokio::test]
async fn a_post_without_the_csrf_token_is_refused() {
    let case = testdata("general_hostname.json");
    let lab = lab(&case);
    let before = config(&lab);
    let (status, answer) = post(
        &lab,
        PAGE,
        "root",
        ROOT_PASSWORD,
        &form(&case["posted"]),
        false,
    )
    .await;
    assert_eq!(status, 403);
    assert_eq!(answer["message"], "CSRF check failed");
    assert_eq!(config(&lab), before);
}

#[tokio::test]
async fn a_legacy_save_waits_for_the_config_lock() {
    let case = testdata("general_hostname.json");
    let lab = lab(&case);
    let path = lab.dir.path().join("config.xml");
    let mut held = ferrowall_model::Config::open(&path).unwrap();
    held.lock().unwrap();
    let router = lab.router.clone();
    let body = form(&case["posted"]);
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let saving = tokio::spawn(async move {
        send(
            &router,
            "POST",
            PAGE,
            &[
                ("cookie", format!("ferrowall_session={session}")),
                ("content-type", "application/json".to_string()),
                ("x-csrftoken", token),
            ],
            &body.to_string(),
        )
        .await
    });
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(!saving.is_finished(), "saved while the config was locked");
    assert!(!config(&lab).contains("<hostname>fw2</hostname>"));
    // What the save validates against was asked of configd before the lock was taken, so
    // a slow configd holds up no other writer.
    let sent = lab.configd.sent();
    for event in ["system list timezones", "interface list ifconfig"] {
        assert!(
            sent.contains(&event.to_string()),
            "{event} not asked first: {sent:?}"
        );
    }
    // The other writer saves a change of its own; the page's save keeps it.
    held.document.root.append_element("holder").set_text("kept");
    held.save(&ferrowall_model::Revision::default()).unwrap();
    let answer = tokio::time::timeout(Duration::from_secs(10), saving)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(answer.status, 200);
    let saved = config(&lab);
    assert!(saved.contains("<hostname>fw2</hostname>"));
    assert!(saved.contains("<holder>kept</holder>"));
}

#[tokio::test]
async fn a_save_fails_when_configd_cannot_answer() {
    // configd's error for what the save validates against: the request fails, logged,
    // rather than validating against an empty list.
    let case = testdata("general_hostname.json");
    let lab = lab(&case);
    lab.configd
        .answer("system list timezones", "Execute error\n");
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
    assert_eq!(status, 500);
    assert_eq!(
        answer,
        json!({"status": 500, "message": "Unexpected error, check log for details"})
    );
    assert_eq!(config(&lab), before);
    assert!(pluginctl_log(&lab).is_empty());
}

#[tokio::test]
async fn a_failed_configd_step_is_reported_after_the_save() {
    // A configd step answering Execute error: the save stays, the step is named, the
    // later steps run.
    let case = testdata("general_hostname.json");
    let lab = lab(&case);
    lab.configd
        .answer("service restart timezone", "Execute error\n");
    let (_, answer) = post(
        &lab,
        PAGE,
        "root",
        ROOT_PASSWORD,
        &form(&case["posted"]),
        true,
    )
    .await;
    assert_eq!(answer["result"], "saved");
    assert_eq!(answer["failed_steps"], json!(["service restart timezone"]));
    assert!(config(&lab).contains("<hostname>fw2</hostname>"));
    let sent = lab.configd.sent();
    assert!(sent.contains(&"service restart hostname".to_string()));
    assert_eq!(sent.last().unwrap(), "filter reload");
}

#[tokio::test]
async fn the_get_lists_what_the_page_draws() {
    let case = testdata("general_dns_gateway.json");
    let lab = lab(&case);
    let (session, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let answer = send(
        &lab.router,
        "GET",
        PAGE,
        &[("cookie", format!("ferrowall_session={session}"))],
        "",
    )
    .await;
    let page: Value = serde_json::from_str(&answer.body).unwrap();
    let pconfig = &page["pconfig"];
    assert_eq!(pconfig["hostname"], "labgate");
    assert_eq!(pconfig["domain"], "internal");
    assert_eq!(pconfig["timezone"], "Etc/UTC");
    assert_eq!(pconfig["dnsallowoverride"], true);
    assert_eq!(pconfig["dns1"], Value::Null);
    assert_eq!(pconfig["dns1gw"], "none");
    assert_eq!(page["themes"], json!(["opnsense"]));
    assert!(page["timezones"]
        .as_array()
        .unwrap()
        .contains(&json!("Pacific/Auckland")));
    assert_eq!(page["languages"]["de_DE"], "German");
    assert_eq!(page["interfaces"], json!([{"name": "lan", "descr": "LAN"}]));
    assert_eq!(
        page["gateways"],
        json!([
            {"name": "GW6", "label": "GW6 - lan - fd00::1"},
            {"name": "GW4", "label": "GW4 - lan - 10.0.2.1"}
        ])
    );
}

/// write_config() writes the whole config from PHP's array: repeated elements together at
/// the first one's place (the users added after the others among them), and a key in the
/// order the page first set it (`dnsserver` before the `dns<n>gw` keys). The order is the
/// stock page's, from the same save on the throwaway VM.
#[tokio::test]
async fn a_save_writes_the_config_in_phps_order() {
    let case = testdata("general_unchanged.json");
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
    let doc = ferrowall_model::Document::parse(&config(&lab)).unwrap();
    let order: Vec<&str> = doc
        .root
        .child("system")
        .unwrap()
        .elements()
        .map(|e| e.name.as_str())
        .collect();
    assert_eq!(
        order,
        [
            "optimization",
            "hostname",
            "domain",
            "dnsallowoverride",
            "dnsallowoverride_exclude",
            "group",
            "user",
            "user",
            "user",
            "user",
            "timezone",
            "timeservers",
            "webgui",
            "disablenatreflection",
            "usevirtualterminal",
            "disableconsolemenu",
            "powerd_ac_mode",
            "powerd_battery_mode",
            "powerd_normal_mode",
            "bogons",
            "pf_share_forward",
            "lb_use_sticky",
            "ssh",
            "firmware",
            "primaryconsole",
            "secondaryconsole",
            "serialspeed",
            "serialusb",
            "language",
            "dnsserver",
            "dns1gw",
            "dns2gw",
            "dns3gw",
            "dns4gw",
            "dns5gw",
            "dns6gw",
            "dns7gw",
            "dns8gw"
        ]
    );
}

async fn post(
    lab: &crate::lab::Lab,
    page: &str,
    user: &str,
    password: &str,
    body: &Value,
    csrf: bool,
) -> (u16, Value) {
    crate::legacy::post(lab, page, user, password, body, csrf).await
}

/// The DNS gateways are the model's (`gatewaysIndexedByName()`), as the stock page reads
/// them: a gateway added a moment ago is offered and accepted, though configd's cached
/// gateway list doesn't name it yet.
#[tokio::test]
async fn a_gateway_added_just_now_is_accepted_as_a_dns_gateway() {
    let case = testdata("general_dns_gateway.json");
    let lab = lab(&case);
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let added = send(
        &lab.router,
        "POST",
        "/api/routing/settings/add_gateway",
        &[
            ("cookie", format!("ferrowall_session={session}")),
            ("content-type", "application/json".to_string()),
            ("x-csrftoken", token),
        ],
        &json!({"gateway_item": {"name": "NEW_GW", "interface": "lan", "ipprotocol": "inet",
                "gateway": "10.0.2.7", "monitor_disable": "1"}})
        .to_string(),
    )
    .await;
    assert_eq!(added.status, 200);
    assert!(added.body.contains("\"saved\""), "{}", added.body);
    let mut posted = form(&case["posted"]);
    posted["dns1"] = json!("192.0.2.53");
    posted["dns1gw"] = json!("NEW_GW");
    let (status, answer) = post(&lab, PAGE, "root", ROOT_PASSWORD, &posted, true).await;
    assert_eq!(status, 200);
    assert_eq!(answer["result"], "saved", "{answer}");
    assert!(config(&lab).contains("<dns1gw>NEW_GW</dns1gw>"));
    assert!(
        !lab.configd
            .sent()
            .iter()
            .any(|sent| sent.starts_with("interface gateways list")),
        "the gateways are read from the model, not configd's cached list"
    );
}

/// 26.7.10: the picture must be a GIF, JPEG or PNG (`getimagesize()`), and under 10 MB.
#[tokio::test]
async fn only_a_gif_jpeg_or_png_picture_is_kept() {
    use base64::Engine;
    let b64 = |bytes: &[u8]| base64::engine::general_purpose::STANDARD.encode(bytes);
    // A 1x1 PNG.
    let png: &[u8] = &[
        0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13, b'I', b'H', b'D', b'R', 0, 0,
        0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1f, 0x15, 0xc4, 0x89, 0, 0, 0, 0, b'I', b'E', b'N',
        b'D', 0xae, 0x42, 0x60, 0x82,
    ];
    let case = testdata("general_hostname.json");
    for (bytes, refused) in [
        (
            b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>".to_vec(),
            true,
        ),
        (b"GIF89a".to_vec(), true),
        (png.to_vec(), false),
    ] {
        let lab = lab(&case);
        let mut body = form(&case["posted"]);
        body["picture"] = serde_json::json!(b64(&bytes));
        body["picture_filename"] = serde_json::json!("logo.png");
        let (_, answer) = post(&lab, PAGE, "root", ROOT_PASSWORD, &body, true).await;
        if refused {
            assert_eq!(
                answer["input_errors"],
                json!(["Only GIF, JPEG, and PNG images are supported."]),
                "{answer}"
            );
            assert!(!config(&lab).contains("<picture>"));
        } else {
            assert_eq!(answer["result"], "saved", "{answer}");
            assert!(config(&lab).contains(&format!("<picture>{}</picture>", b64(png))));
        }
    }
}

/// `?getpic=true` (any non-empty `getpic`): the saved picture inline, its type
/// `getimagesizefromstring()`'s, as the page's preview shows it; without a picture PHP's
/// `exit` (200, empty). Found by the release rehearsal, where the page's own preview got the
/// shell's HTML.
#[tokio::test]
async fn the_picture_is_downloaded_as_php_sends_it() {
    use base64::Engine;
    let png: &[u8] = &[
        0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13, b'I', b'H', b'D', b'R', 0, 0,
        0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1f, 0x15, 0xc4, 0x89, 0, 0, 0, 0, b'I', b'E', b'N',
        b'D', 0xae, 0x42, 0x60, 0x82,
    ];
    let case = testdata("general_hostname.json");
    let lab = lab(&case);
    let (session, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let cookie = [("cookie", format!("ferrowall_session={session}"))];
    let none = send(
        &lab.router,
        "GET",
        "/system_general.php?getpic=true",
        &cookie,
        "",
    )
    .await;
    assert_eq!((none.status, none.body.as_str()), (200, ""));
    let mut body = form(&case["posted"]);
    body["picture"] = json!(base64::engine::general_purpose::STANDARD.encode(png));
    body["picture_filename"] = json!("logo.png");
    let (_, answer) = post(&lab, PAGE, "root", ROOT_PASSWORD, &body, true).await;
    assert_eq!(answer["result"], "saved", "{answer}");
    let got = send(
        &lab.router,
        "GET",
        "/system_general.php?getpic=true",
        &cookie,
        "",
    )
    .await;
    assert_eq!(got.status, 200);
    assert_eq!(got.content_type.as_deref(), Some("image/png"));
    let header = |name: &str| {
        got.headers
            .iter()
            .find(|(found, _)| found == name)
            .map(|(_, value)| value.as_str())
    };
    assert_eq!(
        header("content-disposition"),
        Some("inline; filename=\"logo.png\"")
    );
    assert_eq!(got.raw, png);
    // A user without the page's privilege gets no picture.
    let (limited, _) = sign_in(&lab.router, "limited", LIMITED_PASSWORD).await;
    let refused = send(
        &lab.router,
        "GET",
        "/system_general.php?getpic=true",
        &[("cookie", format!("ferrowall_session={limited}"))],
        "",
    )
    .await;
    assert_ne!(refused.raw, png);
}
