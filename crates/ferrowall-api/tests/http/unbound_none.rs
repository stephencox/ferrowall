//! Unbound's diagnostics and Reporting overview on the golden box with Unbound stopped
//! (`unbound_none_`, recorded after `configctl unbound stop`): what every dump, list, count
//! and search answers when Unbound and its statistics can't. configd's answer before each
//! call is PHP's own; numbers that moved since are masked.

use crate::lab::{lab_with, live_numbers, replay_masked, with_unbound_stopped_lab};

#[tokio::test]
async fn the_diagnostics_answer_like_php_with_unbound_stopped() {
    let lab = lab_with(&[]);
    with_unbound_stopped_lab(&lab);
    let cases = |name: &str| {
        name.starts_with("unbound_none_") && !name.starts_with("unbound_none_overview_")
    };
    assert_eq!(replay_masked(&lab, cases, live_numbers).await, 6);
}

#[tokio::test]
async fn the_overview_answers_like_php_with_unbound_stopped() {
    let lab = lab_with(&[]);
    with_unbound_stopped_lab(&lab);
    let cases = |name: &str| name.starts_with("unbound_none_overview_");
    assert_eq!(replay_masked(&lab, cases, live_numbers).await, 6);
}
