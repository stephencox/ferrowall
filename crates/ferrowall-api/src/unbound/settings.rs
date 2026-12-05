//! `controllers/OPNsense/Unbound/Api/SettingsController.php`: the model's get and set, the
//! base's actions over its lists (forwards and DNS over TLS in one list split by `type`,
//! host overrides with their aliases, access lists, blocklist policies), the host overrides'
//! CSV, the overview's blocklist quick action and the system's name servers.

use hyper::Method;
use serde_json::{json, Map, Value};

use super::{param, UNBOUND};
use crate::backend::configdp;
use crate::base::api_mutable_model_controller_base::{
    failed, parameter, throw_read_only, with_context, Edit, Failure, ModelController, Outcome,
    Saving,
};
use crate::base::csv;
use crate::mvc::router::{required, Call, Endpoints, Reply};
use crate::php;
use ferrowall_model::fields::Field;
use ferrowall_model::{Backend, Config};

const DOTS: &str = "dots.dot";
const HOSTS: &str = "hosts.host";
const ALIASES: &str = "aliases.alias";
const ACLS: &str = "acls.acl";
const BLOCKLISTS: &str = "dnsbl.blocklist";

/// The controller's `$type`: what its forward actions keep apart in `dots.dot`. `__call()`
/// sends every `*Dot*` action to its `*Forward*` twin as `dot`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForwardType {
    Forward,
    Dot,
}

impl ForwardType {
    fn name(self) -> &'static str {
        match self {
            ForwardType::Forward => "forward",
            ForwardType::Dot => "dot",
        }
    }
}

/// The forward actions, as PHP names them, that `__call()` can reach.
const FORWARD_ACTIONS: [&str; 6] = [
    "searchForwardAction",
    "getForwardAction",
    "addForwardAction",
    "delForwardAction",
    "setForwardAction",
    "toggleForwardAction",
];

pub(super) fn routes(api: &mut Endpoints) {
    // ApiMutableModelControllerBase's getAction() and setAction().
    api.route("unbound", "settings", "get", |call| {
        Box::pin(UNBOUND.get(call))
    });
    api.route("unbound", "settings", "set", |call| {
        Box::pin(UNBOUND.set(call))
    });
    api.route("unbound", "settings", "search_forward", |call| {
        Box::pin(forward(call, "searchForwardAction", ForwardType::Forward))
    });
    api.route("unbound", "settings", "get_forward", |call| {
        Box::pin(forward(call, "getForwardAction", ForwardType::Forward))
    });
    api.route("unbound", "settings", "add_forward", |call| {
        Box::pin(forward(call, "addForwardAction", ForwardType::Forward))
    });
    api.route("unbound", "settings", "del_forward", |call| {
        Box::pin(forward(call, "delForwardAction", ForwardType::Forward))
    });
    api.route("unbound", "settings", "set_forward", |call| {
        Box::pin(forward(call, "setForwardAction", ForwardType::Forward))
    });
    api.route("unbound", "settings", "toggle_forward", |call| {
        Box::pin(forward(call, "toggleForwardAction", ForwardType::Forward))
    });
    api.route_prefix("unbound", "settings", |call| Box::pin(dispatch(call)));
    host_routes(api);
    api.route("unbound", "settings", "search_acl", |call| {
        Box::pin(UNBOUND.search_base(call, ACLS, None, None))
    });
    api.route("unbound", "settings", "get_acl", |call| {
        let uuid = param(&call, 0);
        Box::pin(UNBOUND.get_base(call, "acl", ACLS, uuid))
    });
    api.route("unbound", "settings", "add_acl", |call| {
        Box::pin(UNBOUND.add_base(call, "acl", ACLS))
    });
    api.route("unbound", "settings", "del_acl", |call| {
        let Some(uuid) = required(&call) else {
            return Box::pin(async { Reply::not_found() });
        };
        Box::pin(UNBOUND.del_base(call, ACLS, uuid))
    });
    api.route("unbound", "settings", "set_acl", |call| {
        let Some(uuid) = required(&call) else {
            return Box::pin(async { Reply::not_found() });
        };
        Box::pin(UNBOUND.set_base(call, "acl", ACLS, Some(uuid)))
    });
    api.route("unbound", "settings", "toggle_acl", |call| {
        let Some(uuid) = required(&call) else {
            return Box::pin(async { Reply::not_found() });
        };
        let enabled = param(&call, 1);
        Box::pin(UNBOUND.toggle_base(call, ACLS, uuid, enabled))
    });
    api.route("unbound", "settings", "search_dnsbl", |call| {
        Box::pin(UNBOUND.search_base(
            call,
            BLOCKLISTS,
            Some(&["enabled", "list", "source_net", "description"]),
            None,
        ))
    });
    api.route("unbound", "settings", "get_dnsbl", |call| {
        let uuid = param(&call, 0);
        Box::pin(UNBOUND.get_base(call, "blocklist", BLOCKLISTS, uuid))
    });
    api.route("unbound", "settings", "add_dnsbl", |call| {
        Box::pin(UNBOUND.add_base(call, "blocklist", BLOCKLISTS))
    });
    api.route("unbound", "settings", "del_dnsbl", |call| {
        let Some(uuid) = required(&call) else {
            return Box::pin(async { Reply::not_found() });
        };
        Box::pin(UNBOUND.del_base(call, BLOCKLISTS, uuid))
    });
    api.route("unbound", "settings", "set_dnsbl", |call| {
        let Some(uuid) = required(&call) else {
            return Box::pin(async { Reply::not_found() });
        };
        Box::pin(UNBOUND.set_base(call, "blocklist", BLOCKLISTS, Some(uuid)))
    });
    api.route("unbound", "settings", "toggle_dnsbl", |call| {
        let Some(uuid) = required(&call) else {
            return Box::pin(async { Reply::not_found() });
        };
        let enabled = param(&call, 1);
        Box::pin(UNBOUND.toggle_base(call, BLOCKLISTS, uuid, enabled))
    });
    api.route("unbound", "settings", "update_blocklist", |call| {
        Box::pin(update_blocklist(call))
    });
    api.route("unbound", "settings", "get_nameservers", |call| {
        Box::pin(get_nameservers(call))
    });
}

fn host_routes(api: &mut Endpoints) {
    api.route("unbound", "settings", "search_host_override", |call| {
        Box::pin(search_host_override(call))
    });
    api.route("unbound", "settings", "get_host_override", |call| {
        let uuid = param(&call, 0);
        Box::pin(UNBOUND.get_base(call, "host", HOSTS, uuid))
    });
    api.route("unbound", "settings", "add_host_override", |call| {
        Box::pin(UNBOUND.add_base(call, "host", HOSTS))
    });
    api.route("unbound", "settings", "del_host_override", |call| {
        if required(&call).is_none() {
            return Box::pin(async { Reply::not_found() });
        }
        Box::pin(del_host_override(call))
    });
    api.route("unbound", "settings", "set_host_override", |call| {
        let Some(uuid) = required(&call) else {
            return Box::pin(async { Reply::not_found() });
        };
        Box::pin(UNBOUND.set_base(call, "host", HOSTS, Some(uuid)))
    });
    api.route("unbound", "settings", "toggle_host_override", |call| {
        let Some(uuid) = required(&call) else {
            return Box::pin(async { Reply::not_found() });
        };
        let enabled = param(&call, 1);
        Box::pin(UNBOUND.toggle_base(call, HOSTS, uuid, enabled))
    });
    api.route("unbound", "settings", "download_host_overrides", |call| {
        Box::pin(download_host_overrides(call))
    });
    api.route("unbound", "settings", "upload_host_overrides", |call| {
        Box::pin(upload_host_overrides(call))
    });
    api.route("unbound", "settings", "search_host_alias", |call| {
        Box::pin(search_host_alias(call))
    });
    api.route("unbound", "settings", "get_host_alias", |call| {
        Box::pin(get_host_alias(call))
    });
    api.route("unbound", "settings", "add_host_alias", |call| {
        Box::pin(UNBOUND.add_base(call, "alias", ALIASES))
    });
    api.route("unbound", "settings", "del_host_alias", |call| {
        let Some(uuid) = required(&call) else {
            return Box::pin(async { Reply::not_found() });
        };
        Box::pin(UNBOUND.del_base(call, ALIASES, uuid))
    });
    api.route("unbound", "settings", "set_host_alias", |call| {
        let Some(uuid) = required(&call) else {
            return Box::pin(async { Reply::not_found() });
        };
        Box::pin(UNBOUND.set_base(call, "alias", ALIASES, Some(uuid)))
    });
    api.route("unbound", "settings", "toggle_host_alias", |call| {
        let Some(uuid) = required(&call) else {
            return Box::pin(async { Reply::not_found() });
        };
        let enabled = param(&call, 1);
        Box::pin(UNBOUND.toggle_base(call, ALIASES, uuid, enabled))
    });
}

/// `__call()`: an action with `dot` in its name (any case) whose name with each `Dot`
/// read as `Forward` is a forward action goes there as `dot`; any other action the
/// controller has no method for answers nothing.
async fn dispatch(call: Call) -> Reply {
    let method = call.route.action.clone();
    let twin = method.replace("Dot", "Forward");
    let known = FORWARD_ACTIONS
        .iter()
        .find(|action| action.eq_ignore_ascii_case(&twin));
    match known {
        Some(action) if method.to_ascii_lowercase().contains("dot") => {
            forward(call, action, ForwardType::Dot).await
        }
        _ => Reply::from_php(None),
    }
}

/// One of the forward actions, over `type`.
async fn forward(call: Call, action: &str, kind: ForwardType) -> Reply {
    // del, set and toggle take a required `$uuid`: without one the router finds no action
    // (404), and `__call()`'s call_user_func_array() with no arguments throws (500).
    if matches!(
        action,
        "delForwardAction" | "setForwardAction" | "toggleForwardAction"
    ) && required(&call).is_none()
    {
        return match kind {
            ForwardType::Forward => Reply::not_found(),
            ForwardType::Dot => Reply::unexpected(),
        };
    }
    let uuid = param(&call, 0);
    let overlay = json!({"type": kind.name()});
    match action {
        "searchForwardAction" => {
            UNBOUND
                .search_base_with(call, DOTS, move |record: &Field| {
                    record
                        .child("type")
                        .is_some_and(|field| field.value() == kind.name())
                })
                .await
        }
        "getForwardAction" => UNBOUND.get_base(call, "dot", DOTS, uuid).await,
        "addForwardAction" => {
            UNBOUND
                .edit(call, move |edit| {
                    edit.add_base("dot", DOTS, &Saving::default(), Some(&overlay))
                })
                .await
        }
        "delForwardAction" => UNBOUND.del_base(call, DOTS, uuid.unwrap_or_default()).await,
        "setForwardAction" => {
            UNBOUND
                .edit(call, move |edit| {
                    edit.set_base(
                        "dot",
                        DOTS,
                        uuid.as_deref(),
                        &Saving::default(),
                        Some(&overlay),
                    )
                })
                .await
        }
        _ => {
            let enabled = param(&call, 1);
            UNBOUND
                .toggle_base(call, DOTS, uuid.unwrap_or_default(), enabled)
                .await
        }
    }
}

/// `searchHostOverrideAction()`: the hosts as the base searches them, each marked
/// `isAlias` false, with its aliases (as the model loaded them) as `_children`: the host's
/// row with the alias's uuid, `enabled`, `hostname`, `domain` and `description`, marked
/// `isAlias` true and without `aliases`.
async fn search_host_override(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        let mut result = UNBOUND.search_value(state, call, HOSTS, None, None)?;
        let doc = Config::open(&state.config_path)?.document;
        let aliases = with_context(state, &doc, &call.catalog, |ctx| {
            let model = UNBOUND.load(state, ctx)?;
            Ok::<_, Failure>(host_aliases(&model))
        })?;
        if let Some(Value::Array(rows)) = result.get_mut("rows") {
            for host in rows.iter_mut() {
                let Value::Object(row) = host else {
                    continue;
                };
                let mut child = row.clone();
                row.insert("isAlias".into(), json!(false));
                let uuid = php::string(&row["uuid"]);
                let mut children = Vec::new();
                for (alias_uuid, values) in aliases.iter().filter(|(_, v)| v.0 == uuid) {
                    child.insert("uuid".into(), json!(alias_uuid));
                    child.insert("isAlias".into(), json!(true));
                    for (key, value) in [
                        ("enabled", &values.1),
                        ("hostname", &values.2),
                        ("domain", &values.3),
                        ("description", &values.4),
                    ] {
                        child.insert(key.into(), json!(value));
                    }
                    child.shift_remove("aliases");
                    children.push(Value::Object(child.clone()));
                }
                if !children.is_empty() {
                    row.insert("_children".into(), Value::Array(children));
                }
            }
        }
        Ok(result)
    })
    .await
}

/// `getHostAliases()`: each alias's uuid with its host, `enabled`, `hostname`, `domain` and
/// `description`, in order.
type Alias = (String, String, String, String, String);

fn host_aliases(model: &ferrowall_model::Model) -> Vec<(String, Alias)> {
    let Some(aliases) = model.get_node_by_reference(ALIASES) else {
        return Vec::new();
    };
    aliases
        .items()
        .map(|(uuid, alias)| {
            let value = |tag: &str| {
                alias
                    .child(tag)
                    .map(|field| field.value().to_string())
                    .unwrap_or_default()
            };
            (
                uuid.to_string(),
                (
                    value("host"),
                    value("enabled"),
                    value("hostname"),
                    value("domain"),
                    value("description"),
                ),
            )
        })
        .collect()
}

/// `delHostOverrideAction($uuid)`: each alias of the host deleted (and saved) one by one
/// with `delBase()`, then the host.
async fn del_host_override(call: Call) -> Reply {
    let uuid = param(&call, 0).unwrap_or_default();
    UNBOUND
        .edit(call, move |edit| {
            if edit.call.method != Method::POST {
                return Ok(failed());
            }
            let linked: Vec<String> = host_aliases(&edit.model)
                .into_iter()
                .filter(|(_, alias)| alias.0 == uuid)
                .map(|(alias_uuid, _)| alias_uuid)
                .collect();
            for alias_uuid in linked {
                edit.del_base(ALIASES, &alias_uuid)?;
            }
            edit.del_base(HOSTS, &uuid)
        })
        .await
}

/// `downloadHostOverridesAction()`: on a GET, every host as `asRecordSet()` gives it (each
/// field's value, the volatile `aliases` too), its `@uuid` first, as CSV.
async fn download_host_overrides(call: Call) -> Reply {
    if call.method != Method::GET {
        return Reply::Text(hyper::StatusCode::OK, String::new());
    }
    let reply = ModelController::run(call, |state, call| {
        let doc = Config::open(&state.config_path)?.document;
        with_context(state, &doc, &call.catalog, |ctx| {
            let model = UNBOUND.load(state, ctx)?;
            let records: Vec<Vec<(String, String)>> = model
                .get_node_by_reference(HOSTS)
                .map(|hosts| {
                    hosts
                        .items()
                        .map(|(uuid, host)| {
                            let mut record = vec![("@uuid".to_string(), uuid.to_string())];
                            record.extend(
                                host.recursive_leaves()
                                    .into_iter()
                                    .map(|(name, field)| (name, field.display())),
                            );
                            record
                        })
                        .collect()
                })
                .unwrap_or_default();
            Ok(json!(csv::export(&records)))
        })
    })
    .await;
    match reply {
        Reply::Json(_, Value::String(text)) => csv::reply(text).await,
        other => other,
    }
}

/// `uploadHostOverridesAction()`: a posted `payload` imported into the hosts by `@uuid`.
async fn upload_host_overrides(call: Call) -> Reply {
    UNBOUND
        .edit(call, |edit| {
            if edit.call.method != Method::POST {
                return Ok(json!({"status": "failed"}));
            }
            let Some(payload) = edit.call.post.get("payload").cloned() else {
                return Ok(json!({"status": "failed"}));
            };
            edit.import_csv(HOSTS, &php::string(&payload), &["@uuid"])
        })
        .await
}

/// `searchHostAliasAction()`: the aliases, only the given `host`'s when one is asked for.
async fn search_host_alias(call: Call) -> Reply {
    let host = parameter(&call, "host")
        .map(|value| php::string(&value))
        .unwrap_or_default();
    if php::empty_text(&host) {
        return UNBOUND.search_base(call, ALIASES, None, None).await;
    }
    UNBOUND
        .search_base_with(call, ALIASES, move |record: &Field| {
            record
                .child("host")
                .is_some_and(|field| field.value() == host)
        })
        .await
}

/// `getHostAliasAction($uuid)`: the base's get; for a new alias with a `host` asked for,
/// that host is the one selected.
async fn get_host_alias(call: Call) -> Reply {
    let uuid = param(&call, 0);
    ModelController::run(call, move |state, call| {
        let host = parameter(call, "host")
            .map(|value| php::string(&value))
            .unwrap_or_default();
        let mut result = UNBOUND.get_value(state, call, "alias", ALIASES, uuid.as_deref())?;
        if uuid.as_deref().is_none_or(php::empty_text) && !php::empty_text(&host) {
            if let Some(Value::Object(options)) = result.pointer_mut("/alias/host") {
                for (key, option) in options.iter_mut() {
                    option["selected"] = json!(i32::from(*key == host));
                }
            }
        }
        Ok(result)
    })
    .await
}

/// `updateBlocklistAction()`: a domain the overview's query log blocks or allows, put in
/// the policy's `type` list (out of the other list), saved, then given to Unbound with
/// `unbound dnsblquick`; its answer, or a UserException when the blocklist script was
/// locked (`99`).
async fn update_blocklist(call: Call) -> Reply {
    UNBOUND.edit(call, update_blocklist_now).await
}

fn update_blocklist_now(edit: &mut Edit) -> Outcome {
    let mut result = Map::new();
    result.insert("status".into(), json!("failed"));
    let call = edit.call;
    let posted = |name: &str| {
        (call.method == Method::POST)
            .then(|| call.post.get(name))
            .flatten()
            .map(php::string)
    };
    let (Some(domain), Some(kind), Some(uuid)) = (posted("domain"), posted("type"), posted("uuid"))
    else {
        return Ok(Value::Object(result));
    };
    let (_, _, state, _, _) = edit.parts();
    throw_read_only(state, call)?;
    let Some(node) = edit
        .model
        .get_node_by_reference_mut(&format!("{BLOCKLISTS}.{uuid}"))
    else {
        return Ok(Value::Object(result));
    };
    let value = domain.trim_end_matches('.').to_string();
    let list = |tag: &str| {
        node.child(tag)
            .map(|field| field.value().to_string())
            .unwrap_or_default()
    };
    // `$node->$type`: a field that isn't there reads as nothing, and can't be set.
    let existing: Vec<String> = list(&kind).split(',').map(String::from).collect();
    if existing.iter().any(|item| php::loose_eq(item, &value)) {
        return Ok(Value::Object(result));
    }
    let remove = |csv: Vec<String>| -> String {
        csv.into_iter()
            .filter(|item| !php::loose_eq(item, &value))
            .collect::<Vec<_>>()
            .join(",")
    };
    let allowed: Vec<String> = list("allowlists").split(',').map(String::from).collect();
    let blocked: Vec<String> = list("blocklists").split(',').map(String::from).collect();
    let mut set = |tag: &str, text: &str| -> Result<(), Failure> {
        match node.child_mut(tag) {
            Some(field) => {
                field.set_value(text);
                Ok(())
            }
            None => Err(Failure::Other(ferrowall_model::Error::Model(format!(
                "{tag} not an attribute of {}",
                node.state.reference
            )))),
        }
    };
    if kind == "allowlists" && blocked.iter().any(|item| php::loose_eq(item, &value)) {
        set("blocklists", &remove(blocked))?;
    } else if kind == "blocklists" && allowed.iter().any(|item| php::loose_eq(item, &value)) {
        set("allowlists", &remove(allowed))?;
    }
    let mut list: Vec<String> = existing
        .into_iter()
        .filter(|item| !php::empty_text(item))
        .collect();
    list.push(value);
    set(&kind, &list.join(","))?;
    edit.save()?;
    let action = if kind == "allowlists" {
        "allow"
    } else {
        "block"
    };
    let (_, _, state, call, _) = edit.parts();
    let answer = state
        .configd
        .configd_run(&configdp("unbound dnsblquick", &[&uuid, &domain, action]))
        .unwrap_or_default();
    let status = php::trim(&answer).to_string();
    if status != "OK" && status.contains("99") {
        let catalog = &call.catalog;
        return Err(Failure::User {
            message: catalog
                .gettext(
                    "The action was successfully applied, but could not be loaded into Unbound \
                     because another update process is already active. \
                     Please re-apply the Unbound blocklists settings manually.",
                )
                .into(),
            title: catalog.gettext("Blocklist error").into(),
        });
    }
    result.insert("status".into(), json!(status));
    Ok(Value::Object(result))
}

/// `getNameserversAction()`: on a GET, `system list nameservers` decoded (objects as
/// objects); a message when it isn't JSON or the method isn't GET.
async fn get_nameservers(call: Call) -> Reply {
    if call.method == Method::GET {
        let state = std::sync::Arc::clone(&call.state);
        let answer = tokio::task::spawn_blocking(move || {
            state.configd.configd_run("system list nameservers")
        })
        .await
        .ok()
        .and_then(Result::ok)
        .unwrap_or_default();
        if let Ok(value) = serde_json::from_str::<Value>(php::trim(&answer)) {
            if !value.is_null() {
                return Reply::from_php(Some(value));
            }
        }
    }
    Reply::Json(
        hyper::StatusCode::OK,
        json!({"message": "Unable to run configd action"}),
    )
}
