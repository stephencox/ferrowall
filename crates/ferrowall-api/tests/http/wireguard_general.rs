//! VPN: WireGuard's switch (`Wireguard/Api/GeneralController.php`), against the stock API's
//! sequence recorded on the throwaway VM (`wireguard_general_`): get, a value PHP refuses,
//! off and on again.

use crate::lab::{lab_with, replay, with_wireguard_lab};

#[tokio::test]
async fn the_general_controller_answers_like_php_in_sequence() {
    let lab = lab_with(&[]);
    with_wireguard_lab(&lab);
    let cases = |name: &str| name.starts_with("wireguard_general_");
    assert_eq!(replay(&lab, cases).await, 5);
}
