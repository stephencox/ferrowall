//! VPN: OpenVPN: Client Specific Overrides (`OpenVPN/Api/ClientOverwritesController.php`),
//! against the stock API's sequence recorded on the throwaway VM (`openvpn_cso_`) from the
//! OpenVPN lab: search, get, adds (one server, two, none, a client's uuid as a server, and
//! every field's message), sets, toggles (one, then two at once), deletes.

use crate::lab::{lab_with, replay, with_openvpn_lab};

#[tokio::test]
async fn the_client_overwrites_controller_answers_like_php_in_sequence() {
    let lab = lab_with(&[]);
    with_openvpn_lab(&lab);
    let cso = |name: &str| name.starts_with("openvpn_cso_");
    assert_eq!(replay(&lab, cso).await, 22);
}
