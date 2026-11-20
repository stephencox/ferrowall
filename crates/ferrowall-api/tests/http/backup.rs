//! System: Configuration: History and Defaults (`Core/Api/BackupController.php`,
//! `DefaultsController.php`), against the stock API's sequence recorded on the throwaway VM
//! (`history_`, with tools/goldens/history_seed.sh's three backups in /conf/backup).

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::lab::{lab_with, send, sign_in, Lab, ROOT_PASSWORD};

const SEEDED: [(&str, &str, u64); 3] = [
    ("backup01.old", "config-1795000001.1.xml", 1),
    ("backup01.new", "config-1795000002.2.xml", 2),
    ("backup02.new", "config-1795000003.3.xml", 3),
];

/// 2026-11-01 00:00:00 UTC, the seeded backups' time (`touch -t 202611010000.0N`).
const SEEDED_AT: u64 = 1_793_491_200;

fn backup_dir(lab: &Lab) -> PathBuf {
    lab.dir.path().join("backup")
}

/// The backups history_seed.sh puts on the VM, with their times.
fn seed(lab: &Lab) {
    let dir = backup_dir(lab);
    std::fs::create_dir_all(&dir).unwrap();
    let recorded = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/diff");
    for (source, name, second) in SEEDED {
        let path = dir.join(name);
        std::fs::copy(recorded.join(source), &path).unwrap();
        let file = std::fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(SEEDED_AT + second))
            .unwrap();
    }
}

/// The lab's backup directory as the VM's in diff's headers, and `opnsense` as http.sh
/// masks the root password in every recording.
fn masks(lab: &Lab) -> impl Fn(&str) -> String {
    let dir = backup_dir(lab).display().to_string().replace('/', "\\/");
    move |text: &str| {
        text.replace(&dir, "\\/conf\\/backup")
            .replace("opnsense", "<secret>")
    }
}

/// The clean config the revert restores (`history_seed_revert`): here the lab's own.
fn seed_revert(lab: &Lab) -> PathBuf {
    let target = backup_dir(lab).join("config-1795000004.4.xml");
    std::fs::copy(lab.dir.path().join("config.xml"), &target).unwrap();
    target
}

#[tokio::test]
async fn the_backup_controller_answers_like_php_in_sequence() {
    let lab = lab_with(&[]);
    seed(&lab);
    let checked = crate::lab::replay_masked(
        &lab,
        |name| name.starts_with("history_") && name != "history_revert",
        masks(&lab),
    )
    .await;
    assert_eq!(checked, 26);
    assert!(
        !backup_dir(&lab).join("config-1795000003.3.xml").exists(),
        "deleted"
    );
    seed_revert(&lab);
    let reverted =
        crate::lab::replay_masked(&lab, |name| name == "history_revert", masks(&lab)).await;
    assert_eq!(reverted, 1);
}

/// The download names the file after the backup's host and time, as PHP's urlencode()
/// gives it, and sends it as it is stored.
#[tokio::test]
async fn a_backup_downloads_as_stored_with_its_host_in_the_name() {
    let lab = lab_with(&[]);
    seed(&lab);
    let (session, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let answer = send(
        &lab.router,
        "GET",
        "/api/core/backup/download/this/config-1795000001.1.xml",
        &[("cookie", format!("ferrowall_session={session}"))],
        "",
    )
    .await;
    assert_eq!(answer.status, 200);
    let stored = std::fs::read_to_string(backup_dir(&lab).join("config-1795000001.1.xml")).unwrap();
    assert_eq!(answer.body, stored);
    let disposition = answer
        .headers
        .iter()
        .find(|(name, _)| name == "content-disposition")
        .map(|(_, value)| value.clone());
    assert_eq!(
        disposition.as_deref(),
        Some("attachment; filename=config-labgate.internal-1795000001.1.xml")
    );
}

/// `revertBackup` takes the config lock (Review Focus 4): while another writer holds it the
/// revert waits, then restores the backup over what that writer saved, which stays whole in
/// the history.
#[tokio::test]
async fn a_revert_takes_the_config_lock() {
    let lab = lab_with(&[]);
    seed(&lab);
    let restored = seed_revert(&lab);
    let backup = std::fs::read_to_string(&restored).unwrap();
    std::fs::write(
        &restored,
        backup.replace(
            "<hostname>labgate</hostname>",
            "<hostname>restored</hostname>",
        ),
    )
    .unwrap();
    let path = lab.dir.path().join("config.xml");
    let mut held = ferrowall_model::Config::open(&path).unwrap();
    held.lock().unwrap();
    let router = lab.router.clone();
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let reverting = tokio::spawn(async move {
        send(
            &router,
            "POST",
            "/api/core/backup/revert_backup/config-1795000004.4.xml",
            &[
                ("cookie", format!("ferrowall_session={session}")),
                ("x-csrftoken", token),
            ],
            "",
        )
        .await
    });
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(
        !reverting.is_finished(),
        "reverted while the config was locked"
    );
    held.document
        .root
        .append_element("holder")
        .set_text("saved first");
    held.save(&ferrowall_model::Revision::default()).unwrap();
    drop(held);
    let answer = tokio::time::timeout(Duration::from_secs(10), reverting)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(answer.body, r#"{"status":"reverted"}"#);
    let config = std::fs::read_to_string(Path::new(&path)).unwrap();
    assert!(config.contains("<hostname>restored</hostname>"));
    assert!(
        !config.contains("<holder>"),
        "the backup replaced the whole config"
    );
    // The other writer's save isn't lost: it is in the history, whole.
    let kept = std::fs::read_dir(backup_dir(&lab))
        .unwrap()
        .flatten()
        .map(|entry| std::fs::read_to_string(entry.path()).unwrap())
        .filter(|text| text.contains("<holder>saved first</holder>"))
        .count();
    assert_eq!(kept, 1);
    assert!(ferrowall_model::Document::parse(&config).is_ok());
}

/// The factory reset is configd's own, detached so the answer gets back first.
#[tokio::test]
async fn factory_defaults_runs_configds_reset_detached() {
    let lab = lab_with(&[]);
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let answer = send(
        &lab.router,
        "POST",
        "/api/core/defaults/factory_defaults",
        &[
            ("cookie", format!("ferrowall_session={session}")),
            ("x-csrftoken", token),
        ],
        "",
    )
    .await;
    assert_eq!(answer.body, r#"{"status":"ok"}"#);
    assert!(lab
        .configd
        .sent()
        .contains(&"&system reset_factory_defaults".to_string()));
}
