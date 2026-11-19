//! System: Settings: Miscellaneous: `www/system_advanced_misc.php` at
//! `/ferrowall/www/system_advanced_misc.php`, against the stock page's saves recorded on the
//! throwaway VM (tools/goldens/legacy.sh).

use serde_json::{json, Value};

use crate::lab::{send, sign_in, ROOT_PASSWORD};
use crate::legacy::{changes, config, form, lab, pluginctl_log, post, recordings, testdata};

const PAGE: &str = "/ferrowall/www/system_advanced_misc.php";

fn saved(case: &Value) -> bool {
    case["input_errors"] == json!([])
}

#[tokio::test]
async fn miscellaneous_saves_write_what_php_writes() {
    let mut checked = 0;
    for (name, case) in recordings("misc_") {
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
        assert_eq!(answer["savemsg"], case["savemsg"], "{name}");
        assert_eq!(changes(&before, &config(&lab)), case["changes"], "{name}");
        checked += 1;
    }
    assert_eq!(checked, 6);
}

#[tokio::test]
async fn miscellaneous_messages_are_phps_in_order() {
    let mut checked = 0;
    for (name, case) in recordings("misc_") {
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
    assert_eq!(checked, 3);
}

#[tokio::test]
async fn an_invalid_save_writes_nothing_and_runs_nothing() {
    let case = testdata("misc_many_errors.json");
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
    assert_eq!(lab.configd.sent().len(), sent_before);
}

#[tokio::test]
async fn the_steps_are_phps_after_the_save() {
    let case = testdata("misc_powerd.json");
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
    // system_resolver_configure(), system_cron_configure(), then powerd and the kernel.
    assert_eq!(pluginctl_log(&lab), ["dns_reload"]);
    let sent = lab.configd.sent();
    let at = |event: &str| {
        sent.iter()
            .position(|sent| sent == event)
            .unwrap_or_else(|| panic!("{event} not in {sent:?}"))
    };
    assert!(at("cron restart") < at("ferrowall configure 'powerd'"));
    assert!(at("ferrowall configure 'powerd'") < at("ferrowall configure 'kernel'"));
}

#[tokio::test]
async fn the_module_lists_are_what_the_system_has() {
    let case = testdata("misc_unchanged.json");
    let lab = lab(&case);
    // The lab's /boot/kernel has the six the page knows of; take two away.
    let kernel = lab.dir.path().join("kernel");
    std::fs::remove_file(kernel.join("hifn.ko")).unwrap();
    std::fs::remove_file(kernel.join("amdtemp.ko")).unwrap();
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
    assert_eq!(
        page["crypto_modules"],
        json!({
            "padlock": "Crypto and RNG in VIA C3, C7 and Eden Processors",
            "qat": "Intel QuickAssist Technology",
            "safe": "SafeNet Crypto Accelerator"
        })
    );
    assert_eq!(
        page["thermal_modules"],
        json!({"coretemp": "Intel Core* CPU on-die thermal sensor"})
    );
    assert_eq!(page["pconfig"]["powerd_ac_mode"], "hadp");
    assert_eq!(page["pconfig"]["crypto_hardware"], json!([]));
}
