//! VPN: IPsec: Pre-Shared Keys (`IPsec/Api/PreSharedKeysController.php`), against the stock
//! API's sequence recorded on the throwaway VM (`ipsec_psk_`) from the IPsec lab: search,
//! get, adds (an EAP secret, the lab's identifiers again, a bad identifier), a set, deletes
//! (each key's value masked as the recorder masks it).

use crate::lab::{ipsec_secrets, lab_with, replay_masked, with_ipsec_lab};

#[tokio::test]
async fn the_pre_shared_keys_controller_answers_like_php_in_sequence() {
    let lab = lab_with(&[]);
    with_ipsec_lab(&lab);
    let keys = |name: &str| name.starts_with("ipsec_psk_");
    assert_eq!(replay_masked(&lab, keys, ipsec_secrets).await, 12);
}
