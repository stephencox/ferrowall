//! VPN: IPsec: the pools of the Connections page (`IPsec/Api/PoolsController.php`), against
//! the stock API's sequence recorded on the throwaway VM (`ipsec_pools_`) from the IPsec lab:
//! search, get, adds, a set, a toggle, a connection listing the new pool, a delete.

use crate::lab::{ipsec_secrets, lab_with, replay_masked, with_ipsec_lab};

#[tokio::test]
async fn the_pools_controller_answers_like_php_in_sequence() {
    let lab = lab_with(&[]);
    with_ipsec_lab(&lab);
    let pools = |name: &str| name.starts_with("ipsec_pools_");
    assert_eq!(replay_masked(&lab, pools, ipsec_secrets).await, 10);
}
