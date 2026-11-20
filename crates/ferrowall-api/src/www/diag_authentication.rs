//! `www/diag_authentication.php`: System: Access: Tester. The GET is the servers to test
//! against (`auth_get_authserver_list()`: Local Database, then each configured server by
//! name); the POST authenticates one user through that server's connector, as the page does,
//! and answers who they are by the config the sign-in left (a directory's group sync may have
//! just saved it): their groups, the URL masks their privileges give, and what the server
//! said about them; or PHP's errors, the connector's own after "Authentication failed.".
//!
//! It is a reading POST: the page writes nothing itself, and a sync saves on its own, so no
//! lock may be held across the test.

use ferrowall_model::{Config, Document, Element, Error};
use serde_json::{json, Value};

use super::legacy::{Page, Saved, Visit};
use super::legacy_util::{empty, text};
use crate::auth::authentication_factory::{server, Server, System, LOCAL_DATABASE};

pub const PAGE: Page = Page {
    name: "diag_authentication.php",
    get,
    post,
    prefetch: &[],
    reads: true,
};

fn setting(element: &Element, key: &str) -> String {
    element.child(key).map(Element::text).unwrap_or_default()
}

/// `listServers()`: Local Database, then each server with a type and a name; a name given
/// twice keeps its first place.
fn server_names(doc: &Document) -> Vec<String> {
    let mut names = vec![LOCAL_DATABASE.to_string()];
    for found in doc
        .root
        .child("system")
        .into_iter()
        .flat_map(|system| system.children_named("authserver"))
    {
        let name = setting(found, "name");
        if setting(found, "type").is_empty() || name.is_empty() {
            continue;
        }
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

fn get(visit: &Visit) -> Result<Value, Error> {
    Ok(json!({ "servers": server_names(visit.doc) }))
}

/// A value as the page prints it: a list joined with commas.
fn shown(value: &Value) -> String {
    match value {
        Value::Array(items) => items
            .iter()
            .map(crate::php::string)
            .collect::<Vec<_>>()
            .join(","),
        other => crate::php::string(other),
    }
}

/// `getUserGroups()`: the groups listing the local user's uid, in the config's order.
fn user_groups(doc: &Document, name: Option<&str>) -> Vec<String> {
    let Some(name) = name else {
        return Vec::new();
    };
    let system = doc.root.child("system");
    let Some(uid) = system
        .into_iter()
        .flat_map(|system| system.children_named("user"))
        .find(|user| setting(user, "name") == name)
        .map(|user| setting(user, "uid"))
    else {
        return Vec::new();
    };
    system
        .into_iter()
        .flat_map(|system| system.children_named("group"))
        .filter(|group| {
            group
                .children_named("member")
                .any(|member| member.text().split(',').any(|listed| listed == uid))
        })
        .map(|group| setting(group, "name"))
        .collect()
}

fn post(visit: &mut Visit, post: &Value) -> Saved {
    let catalog = visit.catalog;
    let authmode = text(post, "authmode");
    let found = server(visit.doc, &authmode);
    let mut errors = Vec::new();
    if matches!(found, Server::Unknown) {
        errors.push(format!(
            "{authmode} {}",
            catalog.gettext("is not a valid authentication server")
        ));
    }
    if empty(post.get("username")) || empty(post.get("password")) {
        errors.push(
            catalog
                .gettext("A username and password must be specified.")
                .into(),
        );
    }
    if !errors.is_empty() {
        return Saved::Invalid(errors);
    }
    let (user, password) = (text(post, "username"), text(post, "password"));
    let name = if matches!(found, Server::Local) {
        LOCAL_DATABASE.to_string()
    } else {
        authmode
    };
    let system = System {
        config_path: visit.state.config_path.clone(),
        configd: visit.state.configd.clone(),
        revision: visit.revision.clone(),
    };
    let doc = std::sync::Arc::new(visit.doc.clone());
    let Some(mut connector) = visit.state.auth.get(doc, &name, Some(system)) else {
        // A server ferrowall can't use yet (the captive portal's vouchers) fails as an
        // unanswered test.
        return Saved::Invalid(vec![catalog.gettext("Authentication failed.").into()]);
    };
    if !connector.authenticate(&user, &password) {
        let mut errors = vec![catalog.gettext("Authentication failed.").to_string()];
        for (key, value) in connector.last_errors() {
            errors.push(format!("{key}: {}", shown(&value)));
        }
        return Saved::Invalid(errors);
    }
    // `Config::forceReload()`: the sign-in may have saved the config.
    let fresh = Config::open(&visit.state.config_path)
        .map(|config| config.document)
        .unwrap_or_else(|_| visit.doc.clone());
    let groups = user_groups(&fresh, connector.user_name(&user).as_deref());
    let masks: Vec<Value> = visit
        .state
        .acl()
        .user_url_masks(&fresh, &user)
        .into_iter()
        .map(|(mask, networks)| json!([mask, networks]))
        .collect();
    let properties: Vec<Value> = connector
        .last_properties()
        .iter()
        .map(|(key, value)| json!([key, shown(value)]))
        .collect();
    Saved::Page {
        answer: json!({
            "result": "tested",
            "user": user,
            "groups": groups,
            "masks": masks,
            "properties": properties,
        }),
        write: None,
        steps: Vec::new(),
    }
}
