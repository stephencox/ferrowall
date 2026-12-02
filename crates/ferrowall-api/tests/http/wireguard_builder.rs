//! VPN: WireGuard: the Peer generator (`ClientController.php`'s `getClientBuilder`,
//! `addClientBuilder` and `getServerInfo`), against the stock API's sequences recorded on the
//! throwaway VM: `wireguard_builder_` from the WireGuard lab (the new peer's defaults, each
//! instance's details and next free addresses, a GET and a POST where PHP wants the other,
//! a stored peer and the addresses after it, a refused one, one for an unknown instance
//! and one with none, which PHP stores on no instance, and the instance's endpoint saved),
//! and `wireguard_info_` on instances made for it (a /32 with nothing free, a /31, two
//! subnets of each family where only the first counts, a peer address written in capitals).

use crate::lab::{lab_with, replay_masked, wireguard_secrets, with_wireguard_lab};

#[tokio::test]
async fn the_peer_generator_answers_like_php_in_sequence() {
    let lab = lab_with(&[]);
    with_wireguard_lab(&lab);
    let cases = |name: &str| name.starts_with("wireguard_builder_");
    assert_eq!(replay_masked(&lab, cases, wireguard_secrets).await, 17);
}

#[tokio::test]
async fn server_info_answers_as_php_does() {
    let lab = lab_with(&[]);
    with_wireguard_lab(&lab);
    let cases = |name: &str| name.starts_with("wireguard_info_");
    assert_eq!(replay_masked(&lab, cases, wireguard_secrets).await, 8);
}

/// `wireguard_any_`: an instance and a peer whose tunnel address is `any` (which
/// `NetworkField` accepts): PHP's `inet_ntop(false)` is no error, and `any` is no subnet.
#[tokio::test]
async fn any_tunnel_addresses_answer_as_php_does() {
    let lab = lab_with(&[]);
    with_wireguard_lab(&lab);
    let cases = |name: &str| name.starts_with("wireguard_any_");
    assert_eq!(replay_masked(&lab, cases, wireguard_secrets).await, 4);
}
