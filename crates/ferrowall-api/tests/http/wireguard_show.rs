//! VPN: WireGuard: Status (`Wireguard/Api/ServiceController.php`'s `showAction()`), against
//! the stock API's answers recorded on the throwaway VM: `wireguard_show_` over the running
//! lab (every record, each type, a search, a sort and a page, a plain-value type, which PHP
//! answers with a 500, #54, and a GET), and `wireguard_showlab_` over crafted answers
//! (`wireguard_seed.sh status`): a device no instance owns, a device down, peers last seen
//! 10 and 1000 seconds before and never, an unknown type, and configd answering no records,
//! a failure and nothing. The times and counters that move between two calls are masked,
//! and online and stale read as one; the unit test of `show_records()` checks them with the
//! clock fixed.

use crate::lab::{lab_with, replay_guided, with_wireguard_lab};

/// What moves between the recorder's configd call and the stock GUI's own: handshake times
/// (and so their age and date) and the byte counters; and, as ferrowall replays the answer
/// later than PHP gave it, whether a peer seen is still online or by now stale (offline,
/// no handshake at all, doesn't depend on the clock).
fn moving(text: &str) -> String {
    let rules = [
        (
            r#""peer-status":"(online|stale)""#,
            r#""peer-status":"seen""#,
        ),
        (r#""latest-handshake":\d+"#, r#""latest-handshake":0"#),
        (
            r#""latest-handshake-age":\d+"#,
            r#""latest-handshake-age":0"#,
        ),
        (
            r#""latest-handshake-epoch":"[^"]*""#,
            r#""latest-handshake-epoch":"<date>""#,
        ),
        (r#""transfer-(rx|tx)":\d+"#, r#""transfer-$1":0"#),
    ];
    rules
        .iter()
        .fold(text.to_string(), |text, (pattern, mask)| {
            regex::Regex::new(pattern)
                .unwrap()
                .replace_all(&text, *mask)
                .into_owned()
        })
}

#[tokio::test]
async fn the_show_answer_matches_php_in_sequence() {
    let lab = lab_with(&[]);
    with_wireguard_lab(&lab);
    let cases = |name: &str| name.starts_with("wireguard_show_");
    assert_eq!(replay_guided(&lab, cases, moving, |_| {}).await, 7);
}

#[tokio::test]
async fn show_answers_as_php_does() {
    let lab = lab_with(&[]);
    with_wireguard_lab(&lab);
    let cases = |name: &str| name.starts_with("wireguard_showlab_");
    // The guest steps switch the crafted answer, which the configd cases then record.
    assert_eq!(replay_guided(&lab, cases, moving, |_| {}).await, 7);
}
