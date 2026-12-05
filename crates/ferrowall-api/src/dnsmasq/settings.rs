//! `Dnsmasq/Api/SettingsController.php`: `get` with the system domain as `dhcp.%domain`; the
//! hosts (with their CSV, columns named as Kea's), domain overrides, tags, DHCP ranges,
//! options (cleared by their type) and boot entries, deletes refused while in use; the
//! `tags[]` filter over hosts, ranges, options and boot entries (not domain overrides) (an interface or tag named
//! in `interface`, `set_tag` or `tag`) and over the tags themselves (by uuid); and
//! `get_tag_list`.

use hyper::Method;
use serde_json::{json, Value};

use crate::base::api_mutable_model_controller_base::{
    parameter, with_context, Failure, ModelController, Record, Saving,
};
use crate::base::csv;
use crate::mvc::router::{required, Call, Endpoints, Reply};
use crate::php;
use ferrowall_model::fields::Field;
use ferrowall_model::{Config, Error};

pub(super) const DNSMASQ: ModelController = ModelController {
    class: ferrowall_model::dnsmasq::CLASS,
    name: "dnsmasq",
    save_requires_admin: false,
};

/// Each item kind: the action's name, its post field and array, and whether its search
/// takes the interface and tag filter.
const KINDS: [(&str, &str, &str); 6] = [
    ("host", "host", "hosts"),
    ("domain", "domainoverride", "domainoverrides"),
    ("tag", "tag", "dhcp_tags"),
    ("range", "range", "dhcp_ranges"),
    ("option", "option", "dhcp_options"),
    ("boot", "boot", "dhcp_boot"),
];

pub(super) fn routes(api: &mut Endpoints) {
    api.route_prefix("dnsmasq", "settings", |call| Box::pin(dispatch(call)));
}

async fn dispatch(call: Call) -> Reply {
    let action = call.route.action.to_ascii_lowercase();
    let action = action.strip_suffix("action").unwrap_or(&action).to_string();
    match action.as_str() {
        "get" => return get(call).await,
        "set" => return DNSMASQ.set(call).await,
        "downloadhosts" => return download_hosts(call).await,
        "uploadhosts" => return upload_hosts(call).await,
        "gettaglist" => return tag_list(call).await,
        _ => {}
    }
    for verb in ["search", "get", "set", "add", "del"] {
        let Some(name) = action.strip_prefix(verb) else {
            continue;
        };
        let Some(&(_, post_field, path)) = KINDS.iter().find(|(kind, _, _)| *kind == name) else {
            continue;
        };
        return item_action(call, verb, name, post_field, path).await;
    }
    Reply::not_found()
}

async fn item_action(
    call: Call,
    verb: &str,
    name: &str,
    post_field: &'static str,
    path: &'static str,
) -> Reply {
    let uuid = call.route.params.first().cloned();
    let required = required(&call);
    match verb {
        // searchDomainAction() is the base's search: no tags filter.
        "search" if name == "domain" => DNSMASQ.search_base(call, path, None, None).await,
        "search" => search(call, path, name == "tag").await,
        "get" => DNSMASQ.get_base(call, post_field, path, uuid).await,
        "add" if name == "option" => {
            let overlay = option_overlay(&call);
            DNSMASQ
                .edit(call, move |edit| {
                    edit.add_base(post_field, path, &Saving::default(), overlay.as_ref())
                })
                .await
        }
        "add" => DNSMASQ.add_base(call, post_field, path).await,
        "set" => match required {
            Some(uuid) if name == "option" => {
                let overlay = option_overlay(&call);
                DNSMASQ
                    .edit(call, move |edit| {
                        edit.set_base(
                            post_field,
                            path,
                            Some(&uuid),
                            &Saving::default(),
                            overlay.as_ref(),
                        )
                    })
                    .await
            }
            Some(uuid) => DNSMASQ.set_base(call, post_field, path, Some(uuid)).await,
            None => Reply::not_found(),
        },
        "del" => match required {
            Some(uuid) => {
                DNSMASQ
                    .edit(call, move |edit| edit.del_base_safe(path, &uuid))
                    .await
            }
            None => Reply::not_found(),
        },
        _ => Reply::not_found(),
    }
}

/// `getOptionOverlay()`: a `set` option loses its `set_tag`, a `match` one its `tag`,
/// `interface` and `force`; anything else nothing.
fn option_overlay(call: &Call) -> Option<Value> {
    let option = call.post.get("option")?;
    match option.get("type") {
        Some(Value::String(kind)) if kind == "set" => Some(json!({"set_tag": ""})),
        Some(Value::String(kind)) if kind == "match" => {
            Some(json!({"tag": "", "interface": "", "force": ""}))
        }
        _ => None,
    }
}

/// `$this->request->get('tags') ?? []` as the filters use it: the strings of a list, `None`
/// for nothing; text is kept apart, a TypeError in in_array() once a record is filtered.
enum Tags {
    None,
    List(Vec<String>),
    Text,
}

fn tags(call: &Call) -> Tags {
    match parameter(call, "tags") {
        None | Some(Value::Null) => Tags::None,
        Some(value) if php::empty(Some(&value)) => Tags::None,
        Some(Value::Array(items)) => Tags::List(
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect(),
        ),
        Some(Value::Object(items)) => Tags::List(
            items
                .values()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect(),
        ),
        Some(_) => Tags::Text,
    }
}

/// `buildFilterFunction()`: a record naming one of `wanted` in `interface`, `set_tag` or
/// `tag` (each comma-separated, trimmed); for the tags themselves, their uuid.
fn matches(record: &Field, wanted: &[String], by_uuid: bool) -> bool {
    if by_uuid {
        return record
            .attribute("uuid")
            .is_some_and(|uuid| wanted.iter().any(|tag| tag == uuid));
    }
    ["interface", "set_tag", "tag"].iter().any(|name| {
        record.child(name).is_some_and(|field| {
            field
                .value()
                .split(',')
                .map(str::trim)
                .any(|value| wanted.iter().any(|tag| tag == value))
        })
    })
}

async fn search(call: Call, path: &'static str, by_uuid: bool) -> Reply {
    ModelController::run(call, move |state, call| {
        let wanted = match tags(call) {
            Tags::None => return DNSMASQ.search_value(state, call, path, None, None),
            Tags::List(wanted) => wanted,
            Tags::Text => {
                let doc = Config::open(&state.config_path)?.document;
                let any = with_context(state, &doc, &call.catalog, |ctx| {
                    let model = DNSMASQ.load(state, ctx)?;
                    Ok::<_, Error>(
                        model
                            .get_node_by_reference(path)
                            .is_some_and(|array| array.items().next().is_some()),
                    )
                })?;
                if any {
                    return Err(Failure::Other(Error::Model(
                        "in_array(): tags isn't an array".into(),
                    )));
                }
                return DNSMASQ.search_value(state, call, path, None, None);
            }
        };
        let filter = move |record: &Field| matches(record, &wanted, by_uuid);
        DNSMASQ.search_filtered(state, call, path, None, None, Some(&filter))
    })
    .await
}

/// `getAction()`: the base's, the system domain as `dhcp.%domain`.
async fn get(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        let mut answer = DNSMASQ.get_action(state, call)?;
        let domain = Config::open(&state.config_path)?
            .document
            .root
            .child("system")
            .and_then(|system| system.child("domain"))
            .map(ferrowall_model::Element::text)
            .unwrap_or_default();
        if !answer.get("dnsmasq").is_some_and(Value::is_object) {
            answer = json!({"dnsmasq": {}});
        }
        let nodes = &mut answer["dnsmasq"];
        if !nodes.get("dhcp").is_some_and(Value::is_object) {
            nodes["dhcp"] = json!({});
        }
        nodes["dhcp"]["%domain"] = json!(domain);
        Ok(answer)
    })
    .await
}

/// The CSV's names for the model's fields, as Kea's (and ISC DHCP's) exports name them.
const HOST_COLUMNS: [(&str, &str); 4] = [
    ("ip", "ip_address"),
    ("hwaddr", "hw_address"),
    ("host", "hostname"),
    ("descr", "description"),
];

/// `downloadHostsAction()`: on a GET, the hosts as CSV without `comments`, their columns
/// named by `HOST_COLUMNS`; anything else answers nothing.
async fn download_hosts(call: Call) -> Reply {
    if call.method != Method::GET {
        return Reply::Text(hyper::StatusCode::OK, String::new());
    }
    let reply = ModelController::run(call, |state, call| {
        let doc = Config::open(&state.config_path)?.document;
        with_context(state, &doc, &call.catalog, |ctx| {
            let model = DNSMASQ.load(state, ctx)?;
            let records: Vec<Record> = model
                .get_node_by_reference("hosts")
                .map(|hosts| {
                    hosts
                        .items()
                        .map(|(_, host)| {
                            host.recursive_leaves()
                                .into_iter()
                                .filter(|(name, _)| name != "comments")
                                .map(|(name, field)| {
                                    let column = HOST_COLUMNS
                                        .iter()
                                        .find(|(field, _)| *field == name)
                                        .map_or(name.clone(), |(_, column)| column.to_string());
                                    (column, field.value().to_string())
                                })
                                .collect()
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

/// `uploadHostsAction()`: a posted `payload` imported into the hosts keyed on host, domain
/// and ip, each record's Kea-named columns copied to the model's fields first.
async fn upload_hosts(call: Call) -> Reply {
    DNSMASQ
        .edit(call, |edit| {
            if edit.call.method != Method::POST {
                return Ok(json!({"status": "failed"}));
            }
            let Some(payload) = edit.call.post.get("payload").cloned() else {
                return Ok(json!({"status": "failed"}));
            };
            let rename = |record: &mut Record| {
                for (to, from) in HOST_COLUMNS {
                    let found = record
                        .iter()
                        .find(|(name, _)| name == from)
                        .map(|(_, value)| value.clone());
                    if let Some(value) = found {
                        match record.iter_mut().find(|(name, _)| name == to) {
                            Some(entry) => entry.1 = value,
                            None => record.push((to.to_string(), value)),
                        }
                    }
                }
            };
            edit.import_csv_with(
                "hosts",
                &php::string(&payload),
                &["host", "domain", "ip"],
                &rename,
            )
        })
        .await
}

/// `getTagListAction()`: the interfaces (but groups; each by its description, else its
/// name in capitals) and the tags, each sorted by label without regard to case.
async fn tag_list(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        let doc = Config::open(&state.config_path)?.document;
        let mut interfaces: Vec<Value> = doc
            .root
            .child("interfaces")
            .map(|interfaces| {
                interfaces
                    .elements()
                    .filter(|intf| intf.child("type").map(ferrowall_model::Element::text) != Some("group".into()))
                    .map(|intf| {
                        let descr = intf.child("descr").map(ferrowall_model::Element::text).unwrap_or_default();
                        let label = if descr.is_empty() || descr == "0" {
                            intf.name.to_uppercase()
                        } else {
                            descr
                        };
                        json!({"value": intf.name, "label": label})
                    })
                    .collect()
            })
            .unwrap_or_default();
        let mut tags: Vec<Value> = with_context(state, &doc, &call.catalog, |ctx| {
            let model = DNSMASQ.load(state, ctx)?;
            Ok::<_, Error>(
                model
                    .get_node_by_reference("dhcp_tags")
                    .map(|items| {
                        items
                            .items()
                            .map(|(uuid, tag)| {
                                json!({"value": uuid, "label": tag.child("tag").map_or("", |t| t.value())})
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
            )
        })?;
        // usort() with strcasecmp().
        let by_label = |a: &Value, b: &Value| {
            let label = |v: &Value| php::string(&v["label"]).to_ascii_lowercase();
            label(a).cmp(&label(b))
        };
        tags.sort_by(by_label);
        interfaces.sort_by(by_label);
        Ok(json!({
            "tags": {"label": call.catalog.gettext("Tags"), "icon": "fa fa-tag text-primary", "items": tags},
            "interfaces": {"label": call.catalog.gettext("Interfaces"), "icon": "fa fa-ethernet text-info", "items": interfaces},
        }))
    })
    .await
}
