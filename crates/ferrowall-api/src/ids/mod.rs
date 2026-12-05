//! `controllers/OPNsense/IDS/Api`: Intrusion Detection's settings (installed rules and their
//! adjustments, rulesets, user defined rules, policies) and the service (rules, alerts).

mod service;
mod settings;

use std::sync::LazyLock;

use regex::Regex;

use crate::base::api_mutable_model_controller_base::ModelController;
use crate::mvc::router::{Call, Endpoints, Reply};
use crate::AppState;

/// `$internalModelClass` IDS, `$internalModelName` `ids`.
const IDS: ModelController = ModelController {
    class: ferrowall_model::ids::CLASS,
    name: "ids",
    save_requires_admin: false,
};

pub fn routes(api: &mut Endpoints) {
    settings::routes(api);
    service::routes(api);
}

fn param(call: &Call, at: usize) -> Option<String> {
    call.route.params.get(at).cloned()
}

/// `SanitizeFilter::filter_query()`: digits, letters, spaces, `,*-_.#` and nothing else.
fn query(text: &str) -> String {
    static OTHER: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"[^0-9,a-zA-Z *\-_.#]").expect("the pattern is valid"));
    OTHER.replace_all(text, "").into_owned()
}

/// `date('Y/m/d G:i', $timestamp)` in the box's zone.
fn ymd_gi(state: &AppState, timestamp: i64) -> String {
    jiff::Timestamp::from_second(timestamp)
        .map(|at| {
            at.to_zoned(state.zone.clone())
                .strftime("%Y/%m/%d %-H:%M")
                .to_string()
        })
        .unwrap_or_default()
}

/// An answer a controller writes itself (`setContent(json_encode(...))`): as it is, as
/// JSON, not escaped.
async fn raw_json(text: String) -> Reply {
    let (sender, chunks) = tokio::sync::mpsc::channel(1);
    let _ = sender.send(bytes::Bytes::from(text)).await;
    Reply::Stream(crate::mvc::stream::Streamed {
        headers: vec![("content-type", "application/json; charset=UTF-8".into())],
        chunks,
    })
}
