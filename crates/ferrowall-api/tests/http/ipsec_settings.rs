//! VPN: IPsec: Mobile & Advanced Settings (`IPsec/Api/SettingsController.php`), against the
//! stock API's sequence recorded on the throwaway VM (`ipsec_settings_`) from the IPsec lab:
//! get (`general` and `charon` only), a set refused for a GET, a set, one PHP refuses, and
//! the lab's own values set back.

use crate::lab::{ipsec_secrets, lab_with, replay_masked, with_ipsec_lab};

#[tokio::test]
async fn the_settings_controller_answers_like_php_in_sequence() {
    let lab = lab_with(&[]);
    with_ipsec_lab(&lab);
    let settings = |name: &str| name.starts_with("ipsec_settings_");
    assert_eq!(replay_masked(&lab, settings, ipsec_secrets).await, 7);
}
