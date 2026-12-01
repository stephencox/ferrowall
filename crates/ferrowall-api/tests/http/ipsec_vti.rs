//! VPN: IPsec: Virtual Tunnel Interfaces (`IPsec/Api/VtiController.php`) and the manual SPD
//! entries of the SPD page (`IPsec/Api/ManualSpdController.php`), against the stock API's
//! sequences recorded on the throwaway VM (`ipsec_vti_`, `ipsec_manualspd_`) from the IPsec
//! lab: search, get, adds, sets, toggles, deletes; for the SPDs the legacy phase 2's static
//! items too, which can be read but not saved, toggled or deleted.

use crate::lab::{ipsec_secrets, lab_with, replay_masked, with_ipsec_lab};

#[tokio::test]
async fn the_vti_controller_answers_like_php_in_sequence() {
    let lab = lab_with(&[]);
    with_ipsec_lab(&lab);
    let vti = |name: &str| name.starts_with("ipsec_vti_");
    assert_eq!(replay_masked(&lab, vti, ipsec_secrets).await, 10);
}

#[tokio::test]
async fn the_manual_spd_controller_answers_like_php_in_sequence() {
    let lab = lab_with(&[]);
    with_ipsec_lab(&lab);
    let spd = |name: &str| name.starts_with("ipsec_manualspd_");
    assert_eq!(replay_masked(&lab, spd, ipsec_secrets).await, 13);
}
