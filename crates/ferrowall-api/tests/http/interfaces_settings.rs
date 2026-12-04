//! Interfaces: Settings and Neighbors: Static Assignments (`Interfaces/Api/SettingsController.php`,
//! `NeighborSettingsController.php`), against the stock API's sequences recorded on the
//! throwaway VM (`interfaces_settings_`, `interfaces_neighbor_`).

use crate::lab::{lab_with, replay, replay_masked, Lab};

/// The generated DUIDs other than LL (made from the MAC): LLT carries the time, UUID and EN
/// random bytes, so configd's recorded answer and the stock GUI's own call differ there.
fn generated(text: &str) -> String {
    regex::Regex::new(r#""(llt|uuid|en)":"[0-9A-F:]*""#)
        .unwrap()
        .replace_all(text, r#""$1":"<duid>""#)
        .into_owned()
}

fn settings_lab() -> Lab {
    let lab = lab_with(&[]);
    for action in [
        "interface settings configure",
        "interface neighbor configure",
    ] {
        // As configd answered on the VM (PHP answers it in lower case).
        lab.configd.answer(action, "OK");
    }
    lab
}

#[tokio::test]
async fn the_interface_settings_answer_like_php_in_sequence() {
    let lab = settings_lab();
    let checked = replay_masked(
        &lab,
        |name| name.starts_with("interfaces_settings_"),
        generated,
    )
    .await;
    assert_eq!(checked, 6);
}

/// An LLT or LL DUID is made from the MAC of the client's own address: configd is asked
/// with the request's remote address.
#[tokio::test]
async fn a_generated_duid_is_asked_for_the_clients_address() {
    let lab = settings_lab();
    let get = |name: &str| ["interfaces_settings_duids", "interfaces_settings_get"].contains(&name);
    replay_masked(&lab, get, generated).await;
    assert!(lab
        .configd
        .sent()
        .iter()
        .any(|sent| sent == "interface settings gen_duid '127.0.0.1'"));
}

#[tokio::test]
async fn the_neighbor_controller_answers_like_php_in_sequence() {
    let lab = settings_lab();
    let checked = replay(&lab, |name| name.starts_with("interfaces_neighbor_")).await;
    assert_eq!(checked, 12);
}
