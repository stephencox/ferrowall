//! VPN: WireGuard's ids as a person could send them, against the stock API's answers
//! recorded on the throwaway VM (`wireguard_hostile_`): quotes, semicolons, spaces and an
//! encoded `../` in the gets, sets, deletes and toggles of instances and peers, an unknown
//! uuid, and GETs where PHP wants a POST. Nothing is written by any of them.

use crate::lab::{lab_with, replay_masked, wireguard_secrets, with_wireguard_lab};

#[tokio::test]
async fn hostile_wireguard_ids_answer_as_php_does() {
    let lab = lab_with(&[]);
    with_wireguard_lab(&lab);
    let config = lab.dir.path().join("config.xml");
    let before = std::fs::read_to_string(&config).unwrap();
    let cases = |name: &str| name.starts_with("wireguard_hostile_");
    assert_eq!(replay_masked(&lab, cases, wireguard_secrets).await, 11);
    assert_eq!(std::fs::read_to_string(&config).unwrap(), before);
}
