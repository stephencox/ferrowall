//! Services: Network Time's API (`Ntpd/Api/ServiceController.php`) against the stock answers
//! recorded on the throwaway VM in the `ntp` state (tools/goldens/recipes.txt: the lab's
//! TEST-NET servers and pool, ntpd running, nothing answering): the grid's column help
//! (`meta`), configd's `ntpd status` passed through (`gps`) and searched (`status`), a user
//! with only Status: NTP's privilege (whose ACL names neither `meta` nor `gps`), and the
//! answers with ntpd stopped. The live columns need no masking: with no server answering,
//! ntpq shows `.INIT.`, reach 0 and zeros.

use crate::lab::{lab_with, recording, replay, replay_with_guests, with_ntp_lab, Lab};

fn ntp_lab() -> Lab {
    let lab = lab_with(&[]);
    with_ntp_lab(&lab);
    lab
}

#[tokio::test]
async fn the_ntpd_service_answers_like_php() {
    let lab = ntp_lab();
    let checked = replay(&lab, |name| name.starts_with("ntpd_service_")).await;
    assert_eq!(checked, 7);
}

#[tokio::test]
async fn a_status_only_user_reaches_status_but_not_meta_or_gps() {
    let lab = ntp_lab();
    // configd's answer as the `ntpd_service_` run recorded it in the same state.
    let answer = recording("ntpd_service_status_answer");
    lab.configd
        .answer("ntpd status", answer["body"].as_str().unwrap());
    let path = lab.dir.path().join("config.xml");
    let checked = replay_with_guests(
        &lab,
        |name| name.starts_with("ntpd_status_"),
        |name| {
            // The guest steps swap `limited`'s privilege for Status: NTP's, and back.
            let (from, to) = match name {
                "ntpd_status_user_swap" => ("page-diagnostics-backup-restore", "page-status-ntp"),
                "ntpd_status_user_back" => ("page-status-ntp", "page-diagnostics-backup-restore"),
                other => panic!("unknown guest step {other}"),
            };
            let config = std::fs::read_to_string(&path).unwrap();
            let (from, to) = (format!("<priv>{from}</priv>"), format!("<priv>{to}</priv>"));
            assert!(config.contains(&from), "{name}");
            std::fs::write(&path, config.replacen(&from, &to, 1)).unwrap();
        },
    )
    .await;
    assert_eq!(checked, 4);
}

#[tokio::test]
async fn with_ntpd_stopped_status_and_gps_are_empty() {
    let lab = ntp_lab();
    let checked = replay_with_guests(&lab, |name| name.starts_with("ntpd_stopped_"), |_| {}).await;
    assert_eq!(checked, 2);
}
