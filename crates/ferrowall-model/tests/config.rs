use std::fs::{self, File, Permissions};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use ferrowall_model::{Config, Revision};

const CONFIG: &str = "<?xml version=\"1.0\"?>\n<opnsense>\n  <system>\n    <hostname>fw</hostname>\n  </system>\n  <revision>\n    <username>old</username>\n    <time>1.00</time>\n    <description>old</description>\n  </revision>\n  <interfaces/>\n</opnsense>\n";

fn config_dir(contents: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.xml");
    fs::write(&path, contents).unwrap();
    (dir, path)
}

fn revision() -> Revision {
    Revision {
        username: "root@10.0.2.2".into(),
        uri: "/api/cron/settings/set".into(),
        extra: vec![("impersonated_by".into(), "admin".into())],
        description: None,
        api_token: None,
    }
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().mode() & 0o777
}

#[test]
fn save_writes_the_revision_block() {
    let (_dir, path) = config_dir(CONFIG);
    let mut config = Config::open(&path).unwrap();
    config.save(&revision()).unwrap();

    let written = fs::read_to_string(&path).unwrap();
    let start = written.find("  <revision>").unwrap();
    let block = &written[start..written.find("</revision>").unwrap()];
    let time_at = block.find("<time>").unwrap() + "<time>".len();
    let time = &block[time_at..block[time_at..].find('<').unwrap() + time_at];
    assert_eq!(
        block,
        format!(
            "  <revision>\n    <username>root@10.0.2.2</username>\n    <description>/api/cron/settings/set made changes</description>\n    <impersonated_by>admin</impersonated_by>\n    <time>{time}</time>\n  "
        )
    );
    let (whole, fraction) = time.split_once('.').unwrap();
    assert!(whole.parse::<u64>().unwrap() > 1_700_000_000);
    assert_eq!(fraction.len(), 2, "{time}");
    // The block is refilled where it was, not moved to the end.
    assert!(start < written.find("<interfaces/>").unwrap());
}

/// `ApiMutableModelControllerBase::save()` passes its audit message (`user "x" created`) as
/// the revision's description, which `array_merge()` puts in place of `... made changes`.
#[test]
fn a_description_given_with_the_revision_replaces_made_changes() {
    let (_dir, path) = config_dir(CONFIG);
    let mut config = Config::open(&path).unwrap();
    let revision = Revision {
        description: Some(r#"user "x" created"#.into()),
        ..revision()
    };
    config.save(&revision).unwrap();

    let written = fs::read_to_string(&path).unwrap();
    assert!(
        written.contains(
            "    <username>root@10.0.2.2</username>\n    <description>user \"x\" created</description>\n    <impersonated_by>"
        ),
        "{written}"
    );
}

#[test]
fn save_appends_a_revision_block_when_there_is_none() {
    let (_dir, path) = config_dir("<opnsense><system/></opnsense>");
    let mut config = Config::open(&path).unwrap();
    config.save(&revision()).unwrap();
    let written = fs::read_to_string(&path).unwrap();
    assert!(written.find("<system/>").unwrap() < written.find("<revision>").unwrap());
}

#[test]
fn save_keeps_the_file_mode_and_inode() {
    let (_dir, path) = config_dir(CONFIG);
    fs::set_permissions(&path, Permissions::from_mode(0o600)).unwrap();
    let inode = fs::metadata(&path).unwrap().ino();

    let mut config = Config::open(&path).unwrap();
    config.save(&revision()).unwrap();

    assert_eq!(mode(&path), 0o640);
    assert_eq!(fs::metadata(&path).unwrap().ino(), inode);
}

#[test]
fn save_writes_a_backup() {
    let (dir, path) = config_dir(CONFIG);
    let mut config = Config::open(&path).unwrap();
    let backup = config.save(&revision()).unwrap();

    assert_eq!(backup.parent().unwrap(), dir.path().join("backup"));
    assert_eq!(mode(&dir.path().join("backup")), 0o750);
    assert_eq!(mode(&backup), 0o640);
    assert_eq!(fs::read(&backup).unwrap(), fs::read(&path).unwrap());

    // config-<microtime(true) as PHP prints it>.xml: 14 significant digits.
    let name = backup.file_name().unwrap().to_str().unwrap();
    let stamp = name
        .strip_prefix("config-")
        .unwrap()
        .strip_suffix(".xml")
        .unwrap();
    let (whole, fraction) = stamp.split_once('.').unwrap_or((stamp, ""));
    assert_eq!(whole.len(), 10, "{name}");
    assert!(fraction.len() <= 4 && !fraction.ends_with('0'), "{name}");
    assert_eq!(config.backups(), vec![backup]);
}

#[test]
fn backups_beyond_backupcount_are_removed() {
    let (dir, path) =
        config_dir("<opnsense><system><backupcount>3</backupcount></system></opnsense>");
    let backups = dir.path().join("backup");
    fs::create_dir(&backups).unwrap();
    for n in 1..=5 {
        fs::write(
            backups.join(format!("config-100000000{n}.5.xml")),
            "<opnsense/>",
        )
        .unwrap();
    }

    let mut config = Config::open(&path).unwrap();
    let newest = config.save(&revision()).unwrap();

    assert_eq!(
        config.backups(),
        vec![
            newest,
            backups.join("config-1000000005.5.xml"),
            backups.join("config-1000000004.5.xml"),
        ]
    );
}

#[test]
fn backupcount_defaults_to_100() {
    let (dir, path) = config_dir("<opnsense><system/></opnsense>");
    let backups = dir.path().join("backup");
    fs::create_dir(&backups).unwrap();
    for n in 0..100 {
        fs::write(backups.join(format!("config-1{n:09}.5.xml")), "<opnsense/>").unwrap();
    }

    let mut config = Config::open(&path).unwrap();
    config.save(&revision()).unwrap();

    let kept = config.backups();
    assert_eq!(kept.len(), 100);
    assert!(!kept.contains(&backups.join("config-1000000000.5.xml")));
}

#[test]
fn save_waits_for_a_held_config_lock() {
    let (_dir, path) = config_dir(CONFIG);
    let mut config = Config::open(&path).unwrap();

    let holder = File::open(&path).unwrap();
    holder.lock().unwrap();

    let (done, finished) = mpsc::channel();
    let saver = thread::spawn(move || {
        config.save(&revision()).unwrap();
        done.send(()).unwrap();
    });

    assert!(finished.recv_timeout(Duration::from_millis(500)).is_err());
    holder.unlock().unwrap();
    finished.recv_timeout(Duration::from_secs(5)).unwrap();
    saver.join().unwrap();
}

#[test]
fn open_refuses_an_empty_or_broken_file() {
    for (contents, message) in [
        ("  \n", "empty file"),
        ("<opnsense><system>", "invalid config xml"),
    ] {
        let (_dir, path) = config_dir(contents);
        let err = Config::open(&path).expect_err(message);
        assert_eq!(err.to_string(), message);
        assert_eq!(fs::read_to_string(&path).unwrap(), contents);
    }
}

/// An API key client's save: `setRevisionContext(['username', 'user_apitoken'])` comes first,
/// so the key sits between the username and the description.
#[test]
fn revisions_carry_the_api_token_where_php_puts_it() {
    let (_dir, path) = config_dir(CONFIG);
    let mut config = Config::open(&path).unwrap();
    let revision = Revision {
        api_token: Some("KEY".into()),
        ..revision()
    };
    config.save(&revision).unwrap();
    let written = fs::read_to_string(&path).unwrap();
    assert!(
        written.contains("<username>root@10.0.2.2</username>\n    <user_apitoken>KEY</user_apitoken>\n    <description>"),
        "{written}"
    );
}
