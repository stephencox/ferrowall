//! `models/OPNsense/TrafficShaper/TrafficShaper.php`: the numbers new pipes and queues get
//! (`generateNewId()` over the stored ones), the next rule sequence
//! (`getMaxRuleSequence()`), and `performValidation()`'s bandwidth limit.

use crate::fields::Context;
use crate::fields::Field;
use crate::validation::Message;

/// The fastest a pipe may be, in bit/s.
const MAX_BANDWIDTH: i128 = 4_294_967_295;

const OVER: &str = "%d %s/s exceeds the maximum bandwidth of %d %s/s.";

/// `generateNewId($startAt, $allIds)` over the ids sorted: past the last id at or above the
/// one so far, unless a gap follows an id above it (so a gap right after `start_at` is
/// missed, as PHP misses it).
pub fn generate_new_id(start_at: i64, ids: &[i64]) -> i64 {
    let mut new_id = start_at;
    for (at, &id) in ids.iter().enumerate() {
        if let (true, Some(&next)) = (id > new_id, ids.get(at + 1)) {
            if next - id > 1 {
                new_id = id + 1;
                break;
            }
        } else if id >= new_id {
            new_id = id + 1;
        }
    }
    new_id
}

/// `newPipeNumber()` and `newQueueNumber()`: the next number for `pipes.pipe` or
/// `queues.queue`, from 10000.
pub fn new_number(items: &Field) -> i64 {
    let mut ids: Vec<i64> = items
        .items()
        .map(|(_, item)| {
            item.child("number")
                .map_or(0, |number| crate::php::intval(number.value()))
        })
        .collect();
    ids.sort_unstable();
    generate_new_id(10000, &ids)
}

/// PHP 8's `$a > $b` of two strings: as numbers when both are numeric, else as text.
fn greater(a: &str, b: &str) -> bool {
    if crate::php::is_numeric(a) && crate::php::is_numeric(b) {
        let number = |text: &str| text.trim().parse::<f64>().unwrap_or(0.0);
        number(a) > number(b)
    } else {
        a > b
    }
}

/// `getMaxRuleSequence()`: the highest sequence (0 for none), as PHP compares them.
pub fn max_rule_sequence(sequences: &[&str]) -> i64 {
    // `$seq` starts as the integer 0, which compares with a string as "0".
    let mut highest = "0";
    for &sequence in sequences {
        if greater(sequence, highest) {
            highest = sequence;
        }
    }
    crate::php::intval(highest)
}

/// The limit a bandwidth breaks, if it does: `asInt()` of it against 4294967295 bit/s in its
/// unit, both as `%d` prints them. In integers: the bandwidth is over `max / unit` exactly
/// when `bandwidth * unit` is over `max`, and `%d` of `max / unit` is its integer quotient.
fn over_limit(bandwidth: &str, metric: &str) -> Option<(i64, i128)> {
    let current = crate::php::intval(bandwidth);
    let unit: i128 = match metric {
        "Kbit" => 1_000,
        "Mbit" => 1_000_000,
        "Gbit" => 1_000_000_000,
        _ => 1,
    };
    (i128::from(current) * unit > MAX_BANDWIDTH).then_some((current, MAX_BANDWIDTH / unit))
}

/// The message for a bandwidth over the limit, untranslated.
pub fn max_bandwidth_message(bandwidth: &str, metric: &str) -> Option<String> {
    over_limit(bandwidth, metric).map(|(current, maximum)| {
        crate::sprintf(
            OVER,
            &[&current.to_string(), metric, &maximum.to_string(), metric],
        )
    })
}

/// `TrafficShaper::performValidation()`'s own check: each changed (with `full`, every)
/// bandwidth or unit field of a pipe, its pipe's bandwidth against the limit.
pub(crate) fn validation(root: &Field, ctx: &Context, full: bool) -> Vec<Message> {
    let mut messages = Vec::new();
    for node in root.flat_nodes() {
        if !matches!(node.state.tag.as_str(), "bandwidth" | "bandwidthMetric")
            || !(full || node.is_changed())
        {
            continue;
        }
        let Some((parent, _)) = node.state.reference.rsplit_once('.') else {
            continue;
        };
        let Some(item) = root.find(parent) else {
            continue;
        };
        let value = |tag: &str| {
            item.child(tag)
                .map(|field| field.value().to_string())
                .unwrap_or_default()
        };
        let metric = value("bandwidthMetric");
        if let Some((current, maximum)) = over_limit(&value("bandwidth"), &metric) {
            messages.push(Message {
                field: node.state.reference.clone(),
                message: crate::sprintf(
                    ctx.catalog.gettext(OVER),
                    &[&current.to_string(), &metric, &maximum.to_string(), &metric],
                ),
            });
        }
    }
    messages
}
