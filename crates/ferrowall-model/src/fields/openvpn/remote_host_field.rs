//! `OpenVPN/FieldTypes/RemoteHostField.php`: a client's remotes, `host[:port]` separated by
//! commas, an IPv6 address in brackets when it has a port.

use serde_json::{json, Value};

use super::super::base_field::php_array;
use super::super::{Context, FieldState, FieldType};
use crate::php;
use crate::validation::Validator;

#[derive(Debug, Clone, Default)]
pub(super) struct RemoteHostField;

/// Each remote's messages, as the callback gives them.
fn messages(value: &str, ctx: &Context) -> Vec<String> {
    let mut errors = Vec::new();
    for remote in value.split(',') {
        let parts: Vec<String> = if remote.matches(':').count() > 1 {
            remote
                .split(']')
                .map(|part| part.trim_start_matches(['[', ':']).to_string())
                .collect()
        } else {
            remote.split(':').map(str::to_string).collect()
        };
        let host = &parts[0];
        if !php::filter_domain(host, true) && !php::filter_ip(host, true, true) {
            errors.push(php::sprintf(
                ctx.catalog.gettext("hostname %s is not a valid hostname."),
                &[host],
            ));
        } else if let Some(port) = parts.get(1) {
            let valid = php::filter_int(port)
                && (1..=65535).contains(&php::intval(port.trim_matches(TRIMMED)));
            if !valid {
                errors.push(php::sprintf(
                    ctx.catalog.gettext("port %s not valid."),
                    &[port],
                ));
            }
        }
    }
    errors
}

/// What `FILTER_VALIDATE_INT` trims.
const TRIMMED: [char; 6] = [' ', '\t', '\n', '\r', '\x0b', '\0'];

impl FieldType for RemoteHostField {
    fn class(&self) -> &'static str {
        r"OPNsense\OpenVPN\FieldTypes\RemoteHostField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    /// Every remote, selected.
    fn node_data(&self, state: &FieldState, _ctx: &Context) -> Value {
        let mut entries: Vec<(String, Value)> = Vec::new();
        for remote in state.value.split(',') {
            let entry = json!({"value": remote, "selected": 1});
            match entries.iter_mut().find(|(key, _)| key == remote) {
                Some(existing) => existing.1 = entry,
                None => entries.push((remote.to_string(), entry)),
            }
        }
        php_array(entries)
    }

    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        if state.value.is_empty() {
            return Vec::new();
        }
        vec![Validator::Callback {
            messages: messages(&state.value, ctx),
        }]
    }
}
