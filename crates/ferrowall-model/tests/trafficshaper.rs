//! `TrafficShaper`'s own PHP: `generateNewId()` (new pipe and queue numbers, as
//! `newPipeNumber()` sorts the stored ones), `getMaxRuleSequence()` and the bandwidth limit
//! of `performValidation()`.

use ferrowall_model::trafficshaper::{generate_new_id, max_bandwidth_message, max_rule_sequence};

#[test]
fn new_numbers_are_made_as_generate_new_id_makes_them() {
    let ids = |list: &[i64]| list.to_vec();
    assert_eq!(generate_new_id(10000, &ids(&[])), 10000);
    assert_eq!(generate_new_id(10000, &ids(&[10000])), 10001);
    assert_eq!(generate_new_id(10000, &ids(&[9000])), 10000);
    assert_eq!(generate_new_id(10000, &ids(&[10001, 10003])), 10002);
    // A gap is only looked for after an id above the one so far: 10001 is missed.
    assert_eq!(generate_new_id(10000, &ids(&[10000, 10002])), 10003);
    assert_eq!(generate_new_id(10000, &ids(&[10000, 10002, 10005])), 10003);
    assert_eq!(generate_new_id(10000, &ids(&[10000, 10002, 10003])), 10004);
}

#[test]
fn the_next_rule_sequence_is_one_past_the_highest() {
    assert_eq!(max_rule_sequence(&[]), 0);
    assert_eq!(max_rule_sequence(&["5", "10", "9"]), 10);
    // A sequence that isn't a number compares as PHP 8 compares it with a number.
    assert_eq!(max_rule_sequence(&["", "3"]), 3);
}

#[test]
fn a_bandwidth_over_the_limit_is_refused_in_its_own_unit() {
    // 4294967295 bit/s, divided by the unit, printed with %d.
    assert_eq!(max_bandwidth_message("1000", "Mbit"), None);
    assert_eq!(
        max_bandwidth_message("5", "Gbit").as_deref(),
        Some("5 Gbit/s exceeds the maximum bandwidth of 4 Gbit/s.")
    );
    assert_eq!(
        max_bandwidth_message("4295", "Mbit").as_deref(),
        Some("4295 Mbit/s exceeds the maximum bandwidth of 4294 Mbit/s.")
    );
    assert_eq!(
        max_bandwidth_message("4294967296", "bit").as_deref(),
        Some("4294967296 bit/s exceeds the maximum bandwidth of 4294967295 bit/s.")
    );
    // asInt(): what isn't a number is 0.
    assert_eq!(max_bandwidth_message("x", "Kbit"), None);
}

#[test]
fn sprintf_fills_d_with_the_arguments_integer() {
    // `%d` as PHP prints it: the argument's integer, a float's truncated.
    assert_eq!(
        ferrowall_model::sprintf("ARC size %d MB", &["12.75"]),
        "ARC size 12 MB"
    );
    assert_eq!(
        ferrowall_model::sprintf("%d %s/s", &["5", "Gbit"]),
        "5 Gbit/s"
    );
    assert_eq!(
        ferrowall_model::sprintf("%s and %d left", &["a"]),
        "a and %d left"
    );
}
