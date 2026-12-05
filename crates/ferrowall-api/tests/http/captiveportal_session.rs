//! Services: Captive Portal's sessions (`CaptivePortal/Api/SessionController.php`) against
//! the stock answers recorded on the throwaway VM in the `portal` state (four sessions in
//! zone 0: the allowed MAC and address, two users), replayed with configd's recorded answers.

use crate::lab::{lab_with, recording, replay, with_portal_lab, Lab};

pub(crate) fn portal_lab() -> Lab {
    let lab = lab_with(&[]);
    with_portal_lab(&lab);
    lab
}

#[tokio::test]
async fn the_portal_sessions_answer_like_php_in_sequence() {
    let lab = portal_lab();
    // connectAction() passes configd's answer to `captiveportal allow` on as it came.
    let allowed = recording("portal_session_connect_new")["body"]
        .as_str()
        .unwrap()
        .to_string();
    lab.configd.answer(
        "captiveportal allow '0' 'apiuser' '192.0.2.53' 'API'",
        &allowed,
    );
    let checked = replay(&lab, |name| name.starts_with("portal_session_")).await;
    assert_eq!(checked, 13);
}
