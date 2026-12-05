//! `Ntpd/Api/ServiceController.php`: the status grid's column help and symbols (`meta`),
//! configd's `ntpd status` as PHP decodes it (`gps`, the whole answer), and its
//! `ntpq_servers` searched as a grid (`status`). Any method answers. Only `status` is in
//! Status: NTP's ACL, so a user with just that privilege is refused `meta` and `gps`.

use hyper::StatusCode;
use serde_json::{json, Map, Value};

use crate::base::search_recordset_base::search_recordset_base;
use crate::mvc::router::{Call, Endpoints, Reply};

pub(super) fn routes(api: &mut Endpoints) {
    api.route("ntpd", "service", "meta", |call| Box::pin(meta(call)));
    api.route("ntpd", "service", "gps", |call| Box::pin(gps(call)));
    api.route("ntpd", "service", "status", |call| Box::pin(status(call)));
}

/// `keyMetadata()`: each column's help, in the grid's order.
const KEYS: [(&str, &str); 10] = [
    ("server", "The remote NTP server's address or reference (IP or hostname)"),
    ("refid", "Reference ID of the server that the remote peer is synchronized to. This may be another server or a hardware device."),
    ("stratum", "Distance from the top of the time hierarchy (16 = unsynchronized, 1 = hardware device that provides true time)"),
    ("type", "Connection type"),
    ("when", "How many seconds ago the last NTP packet was received from this peer"),
    ("poll", "Poll interval (in seconds) between requests to this peer. Typically increases automatically"),
    ("reach", "An octal value showing an 8-bit shift register of the last 8 reachability checks"),
    ("delay", "Round-trip delay (in milliseconds) to the server. Lower is better"),
    ("offset", "The time difference between your system clock and the server clock (in milliseconds)"),
    ("jitter", "The variation in offset over time (in milliseconds). Lower means a more stable connection"),
];

/// `symbolMetadata()['status']`: each tally code's description and name.
const STATUS: [(&str, &str, &str); 9] = [
    ("*", "The current system peer your machine is syncing time from", "Active Peer"),
    ("+", "Candidates that could be used if the primary fails", "Candidate"),
    ("o", "Peer synchronized to a Pulse Per Second signal", "PPS Peer"),
    ("#", "A source that is selected as a \"backup\" in the pool", "Selected"),
    (".", "Peer was considered, but rejected by the intersection algorithm", "Excess Peer"),
    ("x", "The peer is deemed to be delivering incorrect time, this peer is ignored", "False Ticker"),
    ("-", "Peer responded, but statistically out of sync with the main cluster", "Outlier"),
    ("__pool", "A DNS pool as configured in Network Time: General, contains a rotation of NTP servers providing time.", "DNS Pool"),
    (" ", "Not currently considered", "Not Considered"),
];

/// `symbolMetadata()['connection_type']`.
const CONNECTION_TYPES: [(&str, &str); 6] = [
    ("u", "Unicast"),
    ("b", "Broadcast"),
    ("l", "Local"),
    ("m", "Multicast"),
    (
        "s",
        "Symmetric Active, this machine and the peer can provide time to each other",
    ),
    ("p", "This peer was discovered via an NTP pool association"),
];

async fn meta(call: Call) -> Reply {
    let text = |msgid: &str| json!(call.catalog.gettext(msgid));
    let keys: Map<String, Value> = KEYS
        .iter()
        .map(|(key, help)| ((*key).to_string(), text(help)))
        .collect();
    let status: Map<String, Value> = STATUS
        .iter()
        .map(|(code, descr, name)| {
            (
                (*code).to_string(),
                json!({"descr": text(descr), "status": text(name)}),
            )
        })
        .collect();
    let types: Map<String, Value> = CONNECTION_TYPES
        .iter()
        .map(|(code, name)| ((*code).to_string(), text(name)))
        .collect();
    Reply::Json(
        StatusCode::OK,
        json!({"key": keys, "symbols": {"status": status, "connection_type": types}}),
    )
}

/// `json_decode(configdRun('ntpd status'), true)`: `None` when configd answers nothing or
/// what isn't JSON.
async fn ntpd_status(call: &Call) -> Option<Value> {
    let answer = call.state.configd.run_async("ntpd status").await.ok()?;
    serde_json::from_str(&answer).ok()
}

async fn gps(call: Call) -> Reply {
    Reply::from_php(ntpd_status(&call).await)
}

async fn status(call: Call) -> Reply {
    let servers = ntpd_status(&call)
        .await
        .and_then(|status| status.get("ntpq_servers").cloned())
        .unwrap_or(Value::Null);
    Reply::Json(
        StatusCode::OK,
        search_recordset_base(&call.post, &servers, None, None, None),
    )
}
