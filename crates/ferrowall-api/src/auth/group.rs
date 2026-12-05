//! `controllers/OPNsense/Auth/Api/GroupController.php`: the groups, each change synced by
//! `auth sync group <name>`, and the caller kept from locking themselves out.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use hyper::{Method, StatusCode};
use serde_json::json;

use crate::backend::configdp;
use crate::base::api_mutable_model_controller_base::{Failure, Hooked, ModelController, Saving};
use crate::mvc::router::{Call, Endpoints, Reply};

pub(crate) const GROUP: ModelController = ModelController {
    class: r"OPNsense\Auth\Group",
    name: "group",
    save_requires_admin: false,
};

type Action = Pin<Box<dyn Future<Output = Reply> + Send>>;

pub fn routes(api: &mut Endpoints) {
    api.route("auth", "group", "search", |call| {
        Box::pin(GROUP.search_base(call, "group", None, None))
    });
    api.route("auth", "group", "get", |call| {
        let uuid = param(&call);
        Box::pin(GROUP.get_base(call, "group", "group", uuid))
    });
    api.route("auth", "group", "add", add);
    api.route("auth", "group", "set", set);
    api.route("auth", "group", "del", del);
}

fn param(call: &Call) -> Option<String> {
    call.route.params.first().cloned()
}

/// `$this->getUserName()`.
pub(crate) fn user_name(call: &Call) -> String {
    call.user
        .as_ref()
        .map(|user| user.name.clone())
        .unwrap_or_default()
}

/// `isPageAccessible($this->getUserName(), $uri)` over the config as it will be saved: a
/// change that would lock the caller out of the page they made it on is refused.
pub(crate) fn lock_out_check(
    state: &crate::AppState,
    call: &Call,
    document: &ferrowall_model::Document,
    uri: &str,
) -> Result<(), Failure> {
    let caller = user_name(call);
    if state
        .acl()
        .is_page_accessible(document, &caller, call.remote, uri, false)
    {
        return Ok(());
    }
    Err(Failure::User {
        message: ferrowall_model::sprintf(
            call.catalog.gettext("User %s can not lock itself out"),
            &[&caller],
        ),
        title: call.catalog.gettext("Usermanager").into(),
    })
}

/// `setBaseHook()`: the group as it will be saved, then the lock-out check.
fn group_hook(hooked: &mut Hooked) -> Result<(), Failure> {
    hooked
        .model
        .serialize_to_config(hooked.document, hooked.ctx, false, true)?;
    lock_out_check(
        hooked.state,
        hooked.call,
        hooked.document,
        "/api/auth/group",
    )
}

fn posted_name(call: &Call) -> String {
    call.post
        .get("group")
        .and_then(|group| group.get("name"))
        .map(crate::php::string)
        .unwrap_or_default()
}

fn saved(reply: &Reply) -> bool {
    matches!(reply, Reply::Json(_, answer) if answer.get("result") != Some(&json!("failed")))
}

async fn sync(state: &crate::AppState, name: &str) {
    let _ = state
        .configd
        .run_async(&configdp("auth sync group", &[name]))
        .await;
}

fn add(call: Call) -> Action {
    let name = posted_name(&call);
    let state = Arc::clone(&call.state);
    let saving = Saving {
        hook: Some(group_hook),
        audit: Some(format!("group \"{name}\" created")),
    };
    Box::pin(async move {
        let reply = GROUP.add_base_with(call, "group", "group", saving).await;
        if saved(&reply) {
            sync(&state, &name).await;
        }
        reply
    })
}

fn set(call: Call) -> Action {
    let name = posted_name(&call);
    let uuid = param(&call);
    let state = Arc::clone(&call.state);
    let saving = Saving {
        hook: Some(group_hook),
        audit: Some(format!("group \"{name}\" changed")),
    };
    Box::pin(async move {
        let reply = GROUP
            .set_base_with(call, "group", "group", uuid, saving)
            .await;
        if saved(&reply) && !name.is_empty() {
            sync(&state, &name).await;
        }
        reply
    })
}

fn del(call: Call) -> Action {
    let uuids = param(&call).unwrap_or_default();
    let state = Arc::clone(&call.state);
    Box::pin(async move {
        if call.method != Method::POST {
            return Reply::Json(StatusCode::OK, json!({"result": "failed"}));
        }
        let names = Arc::new(Mutex::new(Vec::<String>::new()));
        let seen = Arc::clone(&names);
        let reply = GROUP
            .edit(call, move |edit| {
                let mut found = Vec::new();
                for uuid in uuids.split(',').filter(|uuid| !uuid.is_empty()) {
                    let reference = format!("group.{uuid}");
                    let value = |tag: &str| {
                        edit.model
                            .get_node_by_reference(&format!("{reference}.{tag}"))
                            .map(|field| field.value().to_string())
                            .unwrap_or_default()
                    };
                    if value("scope") == "system" {
                        return Err(Failure::user(ferrowall_model::sprintf(
                            edit.call
                                .catalog
                                .gettext("Not allowed to delete system group %s"),
                            &[&value("name")],
                        )));
                    }
                    if edit.model.get_node_by_reference(&reference).is_some() {
                        found.push(value("name"));
                    }
                }
                edit.audit = Some(format!(
                    "The group \"{}\" was successfully removed.",
                    found.join(",")
                ));
                *seen.lock().expect("one writer") = found;
                edit.del_base("group", &uuids)
            })
            .await;
        let names = names.lock().expect("one writer").clone();
        for name in names {
            sync(&state, &name).await;
        }
        reply
    })
}
