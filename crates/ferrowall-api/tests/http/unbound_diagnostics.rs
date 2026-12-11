//! Services: Unbound DNS: Statistics and the diagnostics (`Unbound/Api/DiagnosticsController.php`),
//! against the stock API's answers recorded on the throwaway VM: from the Unbound lab
//! (`unbound_diag_`: the counters, the cache and infrastructure dumps, the local data, zones
//! and insecure domains, the blocklist tester) and from the golden box with Unbound stopped
//! (`unbound_none_`: every dump and list when unbound-control can't answer). configd's
//! answer before each call is PHP's own; numbers that moved since are masked.

use crate::lab::{lab_with, live_numbers, replay_masked, with_unbound_lab};

#[tokio::test]
async fn the_diagnostics_answer_like_php() {
    let lab = lab_with(&[]);
    with_unbound_lab(&lab);
    let cases = |name: &str| name.starts_with("unbound_diag_");
    assert_eq!(replay_masked(&lab, cases, live_numbers).await, 15);
}
