//! `OPNsense\Ntpd\Api\ServiceController`: `meta`, `gps`, and `status`
//! (`ntpd status` from configd, as a recordset).

use serde_json::{json, Value};

use super::service::run;
use crate::areas::Request;
use crate::App;

pub async fn answer(app: &App, request: &Request<'_>, action: &str) -> Option<Value> {
    if request.controller != "service" {
        return None;
    }
    Some(match action {
        "meta" => meta(),
        "gps" => serde_json::from_str(run(app, "ntpd status").await.trim()).unwrap_or(Value::Null),
        "status" => {
            let status: Value = serde_json::from_str(run(app, "ntpd status").await.trim()).unwrap_or(Value::Null);
            let records = status.get("ntpq_servers").and_then(Value::as_array).cloned().unwrap_or_default();
            super::mvc::search_recordset(records, &super::ctl::params(request), None)
        }
        _ => return None,
    })
}

fn meta() -> Value {
    json!({
        "key": {
            "server": "The remote NTP server's address or reference (IP or hostname)",
            "refid": "Reference ID of the server that the remote peer is synchronized to. This may be another server or a hardware device.",
            "stratum": "Distance from the top of the time hierarchy (16 = unsynchronized, 1 = hardware device that provides true time)",
            "type": "Connection type",
            "when": "How many seconds ago the last NTP packet was received from this peer",
            "poll": "Poll interval (in seconds) between requests to this peer. Typically increases automatically",
            "reach": "An octal value showing an 8-bit shift register of the last 8 reachability checks",
            "delay": "Round-trip delay (in milliseconds) to the server. Lower is better",
            "offset": "The time difference between your system clock and the server clock (in milliseconds)",
            "jitter": "The variation in offset over time (in milliseconds). Lower means a more stable connection"
        },
        "symbols": {
            "status": {
                "*": {"descr": "The current system peer your machine is syncing time from", "status": "Active Peer"},
                "+": {"descr": "Candidates that could be used if the primary fails", "status": "Candidate"},
                "o": {"descr": "Peer synchronized to a Pulse Per Second signal", "status": "PPS Peer"},
                "#": {"descr": "A source that is selected as a \"backup\" in the pool", "status": "Selected"},
                ".": {"descr": "Peer was considered, but rejected by the intersection algorithm", "status": "Excess Peer"},
                "x": {"descr": "The peer is deemed to be delivering incorrect time, this peer is ignored", "status": "False Ticker"},
                "-": {"descr": "Peer responded, but statistically out of sync with the main cluster", "status": "Outlier"},
                "__pool": {"descr": "A DNS pool as configured in Network Time: General, contains a rotation of NTP servers providing time.", "status": "DNS Pool"},
                " ": {"descr": "Not currently considered", "status": "Not Considered"}
            },
            "connection_type": {
                "u": "Unicast",
                "b": "Broadcast",
                "l": "Local",
                "m": "Multicast",
                "s": "Symmetric Active, this machine and the peer can provide time to each other",
                "p": "This peer was discovered via an NTP pool association"
            }
        }
    })
}
