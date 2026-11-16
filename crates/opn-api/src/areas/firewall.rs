//! Firewall pages ported from the PHP GUI (OPNsense 26.7). See `areas/mod.rs`
//! for the contract: return `Some(response)` for an action this area owns,
//! `None` otherwise. Each controller lives in its own submodule.

use axum::response::{IntoResponse, Response};

use super::Request;
use crate::App;

mod alias;
mod diag;
mod filterbase;
mod logs;
mod mvc;
mod nat;
mod natout;
mod objects;
mod rules;
mod schedule;
mod settings;
mod shaper;

/// `OPNsense\Firewall\Menu\Menu::collect()` entries (for the menu system).
pub(crate) use natout::{collect as menu_collect, Appended as MenuAppended};

/// `FilterUtilController::ruleStatsAction` (any verb): the uncached
/// `!filter rule stats` JSON, or `failed` when it does not decode.
async fn rule_stats(app: &App) -> serde_json::Value {
    let text = mvc::configd(app, "!filter rule stats").await;
    match serde_json::from_str::<serde_json::Value>(text.trim()) {
        // json_decode(..., true): an empty object is an empty PHP array, encoded as []
        Ok(serde_json::Value::Object(map)) if map.is_empty() => serde_json::json!({"status": "ok", "stats": []}),
        Ok(serde_json::Value::Null) | Err(_) => serde_json::json!({"status": "failed"}),
        Ok(stats) => serde_json::json!({"status": "ok", "stats": stats}),
    }
}

/// `/firewall_rule_lookup.php?rid=<label>` (states, sessions and live log rule links).
/// One rule's model checks: its leaves and the shaper targets in, (field, message) out.
type RuleCheck = fn(&indexmap::IndexMap<String, String>, &std::collections::BTreeMap<String, &'static str>) -> Vec<(String, String)>;

/// `Filter::performValidation()` / `DNat::performValidation()` for a
/// whole-model set: (reference, message) for every changed rule, in model order.
pub(super) fn model_issues(
    model_rel: &str,
    model: &opn_model::Model,
    document: &opn_model::Document,
    after: &opn_model::Bound,
    changed: &dyn Fn(&str) -> bool,
) -> Vec<(String, String)> {
    let sections: &[(&str, RuleCheck)] = match model_rel {
        "OPNsense/Firewall/Filter.xml" => &[("rules.rule", rules::rule_messages), ("snatrules.rule", |rule, _| nat::snat_messages(rule))],
        "OPNsense/Firewall/DNat.xml" => &[("rule", |rule, _| nat::dnat_messages(rule))],
        _ => return Vec::new(),
    };
    let targets = rules::shaper_targets(&mvc::models_dir(), document);
    let mut out = Vec::new();
    for (path, check) in sections {
        let Ok(items) = model.array(after, path) else { continue };
        for item in items {
            let reference = format!("{path}.{}", item.uuid);
            if !changed(&reference) {
                continue;
            }
            for (field, message) in check(&mvc::leaves(&item.children, ""), &targets) {
                out.push((format!("{reference}.{field}"), message));
            }
        }
    }
    out
}

pub(crate) async fn rule_lookup(app: &App, rid: &str) -> Response {
    diag::rule_lookup(app, rid).await
}

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    if request.module == "firewall" && request.controller == "filter_util" && matches!(request.action, "rule_stats" | "ruleStats") {
        return Some(axum::Json(rule_stats(app).await).into_response());
    }
    if let Some(response) = objects::answer(app, request).await {
        return Some(response);
    }
    if let Some(response) = rules::answer(app, request).await {
        return Some(response);
    }
    if let Some(response) = nat::answer(app, request).await {
        return Some(response);
    }
    if let Some(response) = alias::answer(app, request).await {
        return Some(response);
    }
    if let Some(response) = diag::answer(app, request).await {
        return Some(response);
    }
    if let Some(response) = logs::answer(app, request).await {
        return Some(response);
    }
    if let Some(response) = shaper::answer(app, request).await {
        return Some(response);
    }
    if let Some(response) = natout::answer(app, request).await {
        return Some(response);
    }
    if let Some(response) = schedule::answer(app, request).await {
        return Some(response);
    }
    settings::answer(app, request).await
}

#[cfg(test)]
mod tests {
    use crate::tests::{fake_configd, send};

    fn reply(event: &str) -> &'static str {
        if event == "!filter rule stats" {
            // captured on the 26.7 guest (`configctl filter rule stats`)
            r#"{"02f4bab031b57d1e30553ce08e0ec131":{"pf_rules":2,"evaluations":526,"packets":0,"bytes":0,"states":0},"7355b5da99f40893221b6c4140de1006":{"pf_rules":6,"evaluations":0,"packets":0,"bytes":0,"states":0}}"#
        } else {
            "Execute error"
        }
    }

    #[tokio::test]
    async fn rule_stats_is_live_from_configd() {
        let (socket, seen, thread) = fake_configd(reply, 2);
        let (app, dir) = crate::areas::system_testing_app("<opnsense/>", socket);
        let stats = send(&app, "GET", "/api/firewall/filter_util/rule_stats", "").await;
        assert_eq!(stats["status"], "ok", "{stats}");
        assert_eq!(stats["stats"]["02f4bab031b57d1e30553ce08e0ec131"], serde_json::json!({"pf_rules": 2, "evaluations": 526, "packets": 0, "bytes": 0, "states": 0}));
        let keys: Vec<&String> = stats["stats"].as_object().unwrap().keys().collect();
        assert_eq!(keys, ["02f4bab031b57d1e30553ce08e0ec131", "7355b5da99f40893221b6c4140de1006"]);
        let again = send(&app, "POST", "/api/firewall/filter_util/ruleStats", "{}").await;
        assert_eq!(again["status"], "ok");
        thread.join().unwrap();
        assert_eq!(seen.lock().unwrap().clone(), ["!filter rule stats", "!filter rule stats"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn rule_stats_fails_without_configd() {
        let (app, dir) = crate::areas::system_testing_app("<opnsense/>", std::env::temp_dir().join("opn-no-configd.sock"));
        assert_eq!(send(&app, "GET", "/api/firewall/filter_util/rule_stats", "").await, serde_json::json!({"status": "failed"}));
        let _ = std::fs::remove_dir_all(dir);
    }
}
