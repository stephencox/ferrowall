//! The checks a model class's own `performValidation()` adds after its fields' own, for the
//! classes that override it here in the model layer.

use crate::fields::Context;
use crate::validation::Message;
use crate::Field;

/// The messages `class`'s own `performValidation()` adds over `root`.
pub(crate) fn validation(class: &str, root: &Field, ctx: &Context, full: bool) -> Vec<Message> {
    match class {
        r"OPNsense\Auth\User" => users(root, ctx, full),
        _ => Vec::new(),
    }
}

/// `User::performValidation()`: root keeps its name, and every user has a password (or a
/// scrambled one), for each changed user (every one with `full`).
fn users(root: &Field, ctx: &Context, full: bool) -> Vec<Message> {
    let mut messages = Vec::new();
    let Some(users) = root.child("user") else {
        return messages;
    };
    for (_, user) in users.items() {
        if !full && !user.is_changed() {
            continue;
        }
        let value = |tag: &str| {
            user.child(tag)
                .map(|field| field.value().to_string())
                .unwrap_or_default()
        };
        let key = &user.state.reference;
        if value("uid") == "0" && value("name") != "root" {
            messages.push(Message {
                field: format!("{key}.name"),
                message: ctx
                    .catalog
                    .gettext("The name of the root user can not be changed")
                    .into(),
            });
        }
        if crate::php::empty(&value("password")) && crate::php::empty(&value("scrambled_password"))
        {
            messages.push(Message {
                field: format!("{key}.password"),
                message: ctx.catalog.gettext("A password is required").into(),
            });
        }
    }
    messages
}
