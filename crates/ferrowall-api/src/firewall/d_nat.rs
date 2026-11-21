//! `controllers/OPNsense/Firewall/Api/DNatController.php`: the port forwards (the DNat model,
//! over the legacy `<nat><rule>` elements). Each save stamps the rule's `updated` (and, the
//! first time, `created`) with the time, the user and the script; a posted `created` is
//! dropped. The list is sorted by sequence, with the anti-lockout rules first; the toggle
//! works on `disabled`.

use ferrowall_model::Config;
use hyper::{Method, StatusCode};
use serde_json::{json, Value};

use super::filter_base::{self, requested_categories, split, Networks, RuleSet};
use super::param;
use crate::base::api_mutable_model_controller_base::{
    failed, with_context, Failure, Hooked, ModelController, Saving,
};
use crate::mvc::router::{Call, Endpoints, Reply};

const DNAT: ModelController = ModelController {
    class: r"OPNsense\Firewall\DNat",
    name: "DNat",
};

const PATH: &str = "rule";

const RULES: RuleSet = RuleSet {
    controller: DNAT,
    path: PATH,
    categories: Some(PATH),
};

const META: &[&str] = &[
    "source.network",
    "source.port",
    "destination.network",
    "destination.port",
    "target",
    "local-port",
];

const VOLATILE: &[&str] = &["sort_order", "prio_group"];

pub(super) fn routes(api: &mut Endpoints) {
    api.route("firewall", "d_nat", "search_rule", |call| {
        Box::pin(search(call))
    });
    api.route("firewall", "d_nat", "get_rule", |call| {
        let uuid = param(&call, 0);
        Box::pin(RULES.get(call, uuid))
    });
    api.route("firewall", "d_nat", "set_rule", |call| {
        let uuid = param(&call, 0);
        Box::pin(DNAT.set_base_with(without_created(call), "rule", PATH, uuid, stamped()))
    });
    api.route("firewall", "d_nat", "add_rule", |call| {
        Box::pin(DNAT.add_base_with(without_created(call), "rule", PATH, stamped()))
    });
    api.route("firewall", "d_nat", "del_rule", |call| {
        let uuid = param(&call, 0).unwrap_or_default();
        Box::pin(DNAT.del_base(call, PATH, uuid))
    });
    api.route("firewall", "d_nat", "toggle_rule", |call| {
        let uuid = param(&call, 0);
        let disabled = param(&call, 1);
        Box::pin(toggle(call, uuid, disabled))
    });
    api.route("firewall", "d_nat", "move_rule_before", |call| {
        let selected = param(&call, 0).unwrap_or_default();
        let target = param(&call, 1).unwrap_or_default();
        Box::pin(RULES.move_before(call, selected, target))
    });
    api.route("firewall", "d_nat", "toggle_rule_log", |call| {
        let uuid = param(&call, 0).unwrap_or_default();
        let log = param(&call, 1).unwrap_or_default();
        Box::pin(RULES.toggle_log(call, uuid, log))
    });
    api.route("firewall", "d_nat", "download_rules", |call| {
        Box::pin(RULES.download(call, VOLATILE, &[]))
    });
    api.route("firewall", "d_nat", "upload_rules", |call| {
        Box::pin(RULES.upload(call, VOLATILE, &[]))
    });
    api.route("firewall", "d_nat", "list_categories", |call| {
        Box::pin(RULES.list_categories(call))
    });
    api.route("firewall", "d_nat", "list_network_select_options", |call| {
        Box::pin(filter_base::network_options(call))
    });
    api.route("firewall", "d_nat", "list_port_select_options", |call| {
        Box::pin(filter_base::port_options(call))
    });
    api.route("firewall", "d_nat", "apply", |call| {
        Box::pin(filter_base::apply(call))
    });
}

/// `unset($_POST['rule']['created'])`: the creation stamp can't be posted.
fn without_created(mut call: Call) -> Call {
    if let Some(Value::Object(rule)) = call.post.get_mut("rule") {
        rule.shift_remove("created");
    }
    call
}

/// `$_SERVER['SCRIPT_NAME']` for an API call: the web server hands every `/api/` request
/// to the one script, so it is the same whatever the endpoint.
const SCRIPT_NAME: &str = "/api/api.php";

fn stamped() -> Saving {
    Saving {
        hook: Some(stamp),
        audit: None,
    }
}

/// `setBaseHook($node)`: `updated` set to now (`%0.2f` of `microtime(true)`), the user and
/// "<script> made changes"; `created` the same when it has no time yet.
fn stamp(hooked: &mut Hooked) -> Result<(), Failure> {
    let time = format!("{:.2}", microtime());
    let username = crate::auth::group::user_name(hooked.call);
    let description = format!("{SCRIPT_NAME} made changes");
    let mut set = |path: &str, value: &str| {
        if let Some(field) = hooked
            .model
            .get_node_by_reference_mut(&format!("{}.{path}", hooked.reference))
        {
            field.set_value(value);
        }
    };
    set("updated.time", &time);
    set("updated.username", &username);
    set("updated.description", &description);
    let created = hooked
        .model
        .get_node_by_reference(&format!("{}.created.time", hooked.reference))
        .is_some_and(|field| crate::php::empty_text(field.value()));
    if created {
        let mut set = |path: &str, value: &str| {
            if let Some(field) = hooked
                .model
                .get_node_by_reference_mut(&format!("{}.{path}", hooked.reference))
            {
                field.set_value(value);
            }
        };
        set("created.time", &time);
        set("created.username", &username);
        set("created.description", &description);
    }
    Ok(())
}

/// `microtime(true)`.
fn microtime() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |since| since.as_secs_f64())
}

/// `toggleRuleAction($uuid, $disabled)`: `disabled` set to 0 or 1 as given, or flipped,
/// answered `Enabled` or `Disabled`, and saved unvalidated.
async fn toggle(call: Call, uuid: Option<String>, disabled: Option<String>) -> Reply {
    if call.method != Method::POST || uuid.is_none() {
        return Reply::Json(StatusCode::OK, failed());
    }
    let uuid = uuid.unwrap_or_default();
    DNAT.edit(call, move |edit| {
        let reference = format!("{PATH}.{uuid}.disabled");
        let Some(field) = edit.model.get_node_by_reference_mut(&reference) else {
            return Ok(failed());
        };
        let value = match disabled.as_deref() {
            Some(wanted @ ("0" | "1")) => wanted.to_string(),
            _ if field.value() == "1" => "0".into(),
            _ => "1".into(),
        };
        field.set_value(&value);
        let answer = if crate::php::empty_text(field.value()) {
            "Enabled"
        } else {
            "Disabled"
        };
        edit.save_unvalidated()?;
        Ok(json!({ "result": answer }))
    })
    .await
}

/// `searchRuleAction()`: the rules in a requested category, by sequence, each with its
/// colours, its networks' and ports' alias details, and the interface rules' sort keys,
/// after the anti-lockout rules (unlisted in the counts).
async fn search(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        let wanted = requested_categories(call);
        let filter = move |item: &ferrowall_model::fields::Field| {
            let ids: Vec<String> = item
                .child("categories")
                .map(|field| field.value().to_string())
                .filter(|value| !value.is_empty())
                .map(|value| value.split(',').map(str::to_string).collect())
                .unwrap_or_default();
            wanted.is_empty() || ids.iter().any(|id| wanted.contains(id))
        };
        let mut result =
            DNAT.search_filtered(state, call, PATH, None, Some("sequence"), Some(&filter))?;
        let doc = Config::open(&state.config_path)?.document;
        with_context(state, &doc, &call.catalog, |ctx| {
            let networks = Networks::new(ctx, &call.catalog);
            let Some(Value::Array(rows)) = result.get_mut("rows") else {
                return;
            };
            for row in rows.iter_mut() {
                let ids = split(row, "categories");
                let ids: Vec<&str> = if ids.is_empty() {
                    vec![""]
                } else {
                    ids.iter().map(String::as_str).collect()
                };
                let colors = filter_base::category_colors(ctx, &ids);
                let Value::Object(row) = row else { continue };
                row.insert("category_colors".into(), colors);
                for field in META {
                    let value = row.get(*field).map(crate::php::string).unwrap_or_default();
                    if !crate::php::empty_text(&value) {
                        row.insert(format!("alias_meta_{field}"), networks.meta(&value));
                    }
                }
                let sequence = row
                    .get("sequence")
                    .map(crate::php::string)
                    .unwrap_or_default();
                let sequence: i64 = crate::php::whole(crate::php::number(Some(&json!(sequence))))
                    .parse()
                    .unwrap_or(0);
                row.insert("sort_order".into(), json!(format!("400000.0{sequence:06}")));
                row.insert("prio_group".into(), json!("400000"));
            }
            if let Some((interface, ports)) = ferrowall_model::firewall::util::anti_lockout(&doc) {
                let name = interface.to_uppercase();
                for (index, port) in ports.iter().enumerate() {
                    let address = format!("{interface}ip");
                    rows.insert(
                        0,
                        json!({
                            "uuid": format!("lockout_{index}"),
                            "ipprotocol": "",
                            "protocol": "tcp",
                            "%protocol": "TCP",
                            "disabled": "0",
                            "nordr": "1",
                            "interface": interface,
                            "%interface": name,
                            "destination.network": address,
                            "destination.port": port,
                            "alias_meta_destination.port": networks.meta(port),
                            "alias_meta_destination.network": networks.meta(&address),
                            "descr": call.catalog.gettext("Anti-Lockout Rule"),
                            "is_automatic": true,
                            "sort_order": format!("100000.0{index:06}"),
                            "prio_group": "100000",
                        }),
                    );
                }
            }
        });
        Ok(result)
    })
    .await
}
