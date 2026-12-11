//! System: Configuration: Backups: `www/diag_backup.php` at `/ferrowall/www/diag_backup.php`,
//! against the stock page's saves recorded on the throwaway VM (tools/goldens/legacy.sh,
//! `backup_`): its messages, and what each restore or save changed in the config. A
//! recording keeps its upload as `<upload>`: the file is rebuilt here from the lab's config
//! with the case's replacements (encrypted by ferrowall when the case names a password).

use std::time::Duration;

use serde_json::{json, Value};

use crate::lab::{send, sign_in, Lab, ROOT_PASSWORD};
use crate::legacy::{changes, config, form, lab, post, recordings};

const PAGE: &str = "/ferrowall/www/diag_backup.php";

/// The case's form, its upload rebuilt from `base` (the config the case starts from).
fn posted(case: &Value, base: &str) -> Value {
    let mut body = form(&case["posted"]);
    if let Some(upload) = case["upload"].as_object() {
        let mut content = base.to_string();
        for pair in upload["replace"].as_array().into_iter().flatten() {
            let (old, new) = (pair[0].as_str().unwrap(), pair[1].as_str().unwrap());
            assert!(content.contains(old), "{old}");
            content = content.replacen(old, new, 1);
        }
        if let Some(password) = upload.get("encrypt").and_then(Value::as_str) {
            content = ferrowall_api::backup::crypt::encrypt(
                content.as_bytes(),
                password,
                "OPNsense 26.7",
            )
            .unwrap();
        }
        let field = upload
            .get("field")
            .and_then(Value::as_str)
            .unwrap_or("conffile");
        body[field] = json!(content);
        body[format!("{field}_name")] = json!("config.xml");
    }
    body
}

#[tokio::test]
async fn backup_saves_and_restores_write_what_php_writes() {
    let mut checked = 0;
    for (name, case) in recordings("backup_") {
        let lab = lab(&case);
        let before = config(&lab);
        let (status, answer) = post(
            &lab,
            PAGE,
            "root",
            ROOT_PASSWORD,
            &posted(&case, &before),
            true,
        )
        .await;
        assert_eq!(status, 200, "{name}");
        let errors = case["input_errors"].as_array().unwrap();
        if errors.is_empty() {
            assert_eq!(answer["result"], "saved", "{name}: {answer}");
            assert_eq!(answer["savemsg"], case["savemsg"], "{name}");
        } else {
            assert_eq!(&answer["input_errors"], &case["input_errors"], "{name}");
        }
        assert_eq!(changes(&before, &config(&lab)), case["changes"], "{name}");
        checked += 1;
    }
    assert_eq!(checked, 15);
}

/// Review Focus 4: a restore waits for another writer's lock, then writes the file over
/// what that writer saved, which stays whole in the history.
#[tokio::test]
async fn a_restore_takes_the_config_lock() {
    let case = recordings("backup_restore_whole_keep_history")
        .into_iter()
        .next()
        .unwrap()
        .1;
    let lab = lab(&case);
    let before = config(&lab);
    let body = posted(&case, &before);
    let path = lab.dir.path().join("config.xml");
    let mut held = ferrowall_model::Config::open(&path).unwrap();
    held.lock().unwrap();
    let router = lab.router.clone();
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let restoring = tokio::spawn(async move {
        send(
            &router,
            "POST",
            PAGE,
            &[
                ("cookie", format!("ferrowall_session={session}")),
                ("content-type", "application/json".to_string()),
                ("x-csrftoken", token),
                ("host", "127.0.0.1:10641".to_string()),
            ],
            &body.to_string(),
        )
        .await
    });
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(
        !restoring.is_finished(),
        "restored while the config was locked"
    );
    held.document
        .root
        .append_element("holder")
        .set_text("saved first");
    held.save(&ferrowall_model::Revision::default()).unwrap();
    drop(held);
    let answer = tokio::time::timeout(Duration::from_secs(10), restoring)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(answer.status, 200);
    assert!(
        answer.body.contains("The configuration has been restored."),
        "{}",
        answer.body
    );
    let restored = config(&lab);
    assert!(restored.contains("<hostname>restoredgate</hostname>"));
    assert!(!restored.contains("<holder>"));
    let kept = std::fs::read_dir(lab.dir.path().join("backup"))
        .unwrap()
        .flatten()
        .filter(|entry| {
            std::fs::read_to_string(entry.path())
                .unwrap()
                .contains("<holder>saved first</holder>")
        })
        .count();
    assert_eq!(kept, 1, "the other writer's save is in the history");
}

/// The download is config.xml as stored (without RRD data here), named after the host and
/// the time; encrypted, it decrypts to the same with its password.
#[tokio::test]
async fn the_download_is_the_config_as_stored() {
    let lab = crate::lab::lab_with(&[]);
    let stored = config(&lab);
    let (status, plain) = post(
        &lab,
        PAGE,
        "root",
        ROOT_PASSWORD,
        &json!({"download": "Download configuration", "donotbackuprrd": "on"}),
        true,
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(plain["result"], "download");
    assert_eq!(plain["content"], json!(stored));
    let name = plain["name"].as_str().unwrap();
    assert!(
        name.starts_with("config-labgate.internal-") && name.ends_with(".xml"),
        "{name}"
    );
    assert_eq!(
        name.len(),
        "config-labgate.internal-20261121010203.xml".len()
    );
    let (_, encrypted) = post(
        &lab,
        PAGE,
        "root",
        ROOT_PASSWORD,
        &json!({"download": "Download configuration", "donotbackuprrd": "on", "encrypt": "on",
                "encrypt_password": "pass-1", "encrypt_passconf": "pass-1"}),
        true,
    )
    .await;
    let armoured = encrypted["content"].as_str().unwrap();
    assert!(armoured.starts_with("---- BEGIN config.xml ----\nVersion: OPNsense 26.7.11\n"));
    assert_eq!(
        ferrowall_api::backup::crypt::decrypt(armoured, "pass-1"),
        Some(stored.into_bytes())
    );
    let (_, mismatched) = post(
        &lab,
        PAGE,
        "root",
        ROOT_PASSWORD,
        &json!({"download": "x", "encrypt": "on", "encrypt_password": "a", "encrypt_passconf": "b"}),
        true,
    )
    .await;
    assert_eq!(
        mismatched["input_errors"],
        json!(["The passwords do not match."])
    );
}

/// The GET: the page's settings, the restore areas (the sync areas' sections among them, by
/// name), and the space the history takes.
#[tokio::test]
async fn the_get_lists_the_areas_and_the_space_used() {
    let lab: Lab = crate::lab::lab_with(&[]);
    let backups = lab.dir.path().join("backup");
    std::fs::create_dir_all(&backups).unwrap();
    std::fs::write(backups.join("config-1.1.xml"), vec![b'x'; 300_000]).unwrap();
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
    assert_eq!(page["pconfig"]["rebootafterrestore"], true);
    assert_eq!(page["pconfig"]["decrypt"], false);
    let areas: Vec<(&str, &str)> = page["areas"]
        .as_array()
        .unwrap()
        .iter()
        .map(|area| (area["id"].as_str().unwrap(), area["name"].as_str().unwrap()))
        .collect();
    assert_eq!(areas[0], ("aliases,OPNsense.Firewall.Alias", "Aliases"));
    assert!(areas.contains(&("interfaces", "Interfaces")));
    assert!(areas.contains(&("staticroutes,gateways,OPNsense.Gateways", "Static Routes")));
    let used = page["space_used"].as_str().unwrap();
    assert!(used.ends_with('K'), "{used}");
}

/// A restore carries the whole file in its body: the page takes what the stock page's
/// `post_max_size` does (200 MB, with room for the JSON), while every other request stays
/// within the usual limit.
#[tokio::test]
async fn a_large_restore_upload_is_read() {
    let lab = crate::lab::lab_with(&[]);
    let big = "x".repeat(6 * 1024 * 1024);
    let (status, answer) = post(
        &lab,
        PAGE,
        "root",
        ROOT_PASSWORD,
        &json!({"save": "Save", "backupcount": "25", "padding": big}),
        true,
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(answer["result"], "saved", "{answer}");
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let elsewhere = send(
        &lab.router,
        "POST",
        "/api/cron/settings/set",
        &[
            ("cookie", format!("ferrowall_session={session}")),
            ("content-type", "application/json".to_string()),
            ("x-csrftoken", token),
        ],
        &json!({"padding": big}).to_string(),
    )
    .await;
    assert_eq!(elsewhere.status, 413);
}
