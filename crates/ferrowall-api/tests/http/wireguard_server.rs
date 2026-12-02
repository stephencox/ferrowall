//! VPN: WireGuard: Instances (`Wireguard/Api/ServerController.php`), against the stock API's
//! sequence recorded on the throwaway VM (`wireguard_server_`) from the WireGuard lab:
//! searches, gets, a generated key pair, adds (one PHP refuses field by field, one with a
//! gateway but routes on), a set, toggles, deletes (keys masked as the recorder masks them).

use crate::lab::{lab_with, replay_masked, wireguard_secrets, with_wireguard_lab};

#[tokio::test]
async fn the_server_controller_answers_like_php_in_sequence() {
    let lab = lab_with(&[]);
    with_wireguard_lab(&lab);
    let cases = |name: &str| name.starts_with("wireguard_server_");
    assert_eq!(replay_masked(&lab, cases, wireguard_secrets).await, 16);
}
