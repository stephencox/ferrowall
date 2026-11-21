//! `Firewall/FieldTypes/GroupNameField.php`: an interface group name: letters, digits and
//! underscores, at most 15 characters, no digit first or last, and not taken.

use std::sync::LazyLock;

use regex::Regex;

use super::super::{Context, FieldState, FieldType};
use crate::firewall::present;
use crate::validation::Validator;

#[derive(Debug, Clone, Copy)]
pub(super) struct GroupNameField;

impl FieldType for GroupNameField {
    fn class(&self) -> &'static str {
        r"OPNsense\Firewall\FieldTypes\GroupNameField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(*self)
    }

    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        static ALLOWED: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"[^a-zA-Z0-9_]+").expect("the pattern is valid"));
        // PCRE's `$` also matches before a final newline.
        static DIGIT_END: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"^[0-9]|[0-9]\n?$").expect("the pattern is valid"));
        let value = state.value.as_str();
        let mut messages = Vec::new();
        if ALLOWED.is_match(value) {
            messages.push(
                ctx.catalog
                    .gettext("Only letters, digits and underscores are allowed as the group name.")
                    .to_string(),
            );
        }
        if !crate::php::empty(value) && value.len() > 15 {
            messages.push(
                ctx.catalog
                    .gettext("The group name shall not be longer than 15 characters.")
                    .to_string(),
            );
        }
        if DIGIT_END.is_match(value) {
            messages.push(
                ctx.catalog
                    .gettext("The group name shall not start or end with a digit.")
                    .to_string(),
            );
        }
        // `$cnf->$value`: a top-level config section of that name, not an interface
        // (upstream-php-bugs).
        let taken = ctx.document.root.child(value);
        if present(taken) && !present(taken.and_then(|section| section.child("virtual"))) {
            messages.push(
                ctx.catalog
                    .gettext("The specified group name is already used by an interface. Please choose another name.")
                    .to_string(),
            );
        }
        vec![Validator::Callback { messages }]
    }
}
