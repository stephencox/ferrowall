//! `FieldTypes/UsernameField.php`: a user name, by the rules for a shell account or, without
//! one, letters, digits and `.-_@` or an e-mail address.

use std::sync::OnceLock;

use super::super::{Context, Field, FieldState, FieldType};
use crate::validation::Validator;

#[derive(Debug, Clone)]
pub(super) struct UsernameField;

const SHELL_MESSAGE: &str = "A username must contain a maximum of 32 alphanumeric characters.";
const PLAIN_MESSAGE: &str =
    "A username must contain alphanumeric characters or a valid email address.";

fn word(name: &str, longest: usize, extra: &[u8]) -> bool {
    (1..=longest).contains(&name.len())
        && name.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || b".-_".contains(&byte) || extra.contains(&byte)
        })
}

/// `/^[a-z0-9._%+-]+@[a-z0-9.-]+\.[a-z]{2,}$/i`.
fn email(name: &str) -> bool {
    static PATTERN: OnceLock<regex::Regex> = OnceLock::new();
    PATTERN
        .get_or_init(|| {
            regex::Regex::new(r"(?i)^[a-z0-9._%+-]+@[a-z0-9.-]+\.[a-z]{2,}$").expect("valid")
        })
        .is_match(name)
}

impl FieldType for UsernameField {
    fn class(&self) -> &'static str {
        r"OPNsense\Auth\FieldTypes\UsernameField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn parent_validators(
        &self,
        state: &FieldState,
        ctx: &Context,
        parent: &Field,
    ) -> Vec<Validator> {
        let name = state.value.as_str();
        if name.is_empty() {
            return Vec::new();
        }
        let shell = parent
            .child("shell")
            .is_some_and(|shell| !shell.value().is_empty());
        let valid = if shell {
            word(name, 32, b"")
        } else if name.contains('@') {
            email(name)
        } else {
            word(name, 320, b"@")
        };
        let default = if shell { SHELL_MESSAGE } else { PLAIN_MESSAGE };
        vec![Validator::Callback {
            messages: if valid {
                Vec::new()
            } else {
                vec![state.validation_message(ctx.catalog.gettext(default))]
            },
        }]
    }
}
