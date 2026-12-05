//! Services part 3's areas with nothing of the labs configured, against the stock answers
//! recorded on the golden box (`monit_none_`): Monit off with the defaults the install
//! migrated, and its status fetch failing.

use crate::lab::{lab_with, replay_masked, ROOT_PASSWORD};

#[tokio::test]
async fn monit_with_its_defaults_answers_like_php() {
    let lab = lab_with(&[]);
    // The root password as http.sh masks it, inside the defaults' script paths too.
    let checked = replay_masked(
        &lab,
        |name| name.starts_with("monit_none_"),
        |text| text.replace(ROOT_PASSWORD, "<secret>"),
    )
    .await;
    assert_eq!(checked, 3);
}

#[tokio::test]
async fn ids_with_nothing_installed_answers_like_php() {
    let lab = lab_with(&[]);
    let checked = replay_masked(
        &lab,
        |name| name.starts_with("ids_none_"),
        |text| text.replace(ROOT_PASSWORD, "<secret>"),
    )
    .await;
    assert_eq!(checked, 3);
}

#[tokio::test]
async fn the_portal_with_nothing_configured_answers_like_php() {
    let lab = lab_with(&[]);
    // The vouchers helper on a box without a voucher server.
    lab.configd.handle(|event| {
        event
            .starts_with("ferrowall vouchers 'providers' ")
            .then(|| r#"{"provider":true,"result":[]}"#.to_string())
    });
    let checked = replay_masked(
        &lab,
        |name| name.starts_with("portal_none_"),
        |text| text.replace(ROOT_PASSWORD, "<secret>"),
    )
    .await;
    assert_eq!(checked, 6);
}
