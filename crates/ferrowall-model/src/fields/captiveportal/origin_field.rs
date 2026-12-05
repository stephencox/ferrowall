//! `CaptivePortal/FieldTypes/OriginField.php`: a CSV list of HTTP origins, each one stored
//! normalised (`scheme://host[:port]`: lower case, the default port dropped) when it is one,
//! as given otherwise — and then refused, the first such item named in the message.
//!
//! An origin is what `filter_var(FILTER_VALIDATE_URL)` accepts and `parse_url()` splits into
//! nothing but a scheme (http or https), a host and a port from 1 to 65535: no user, path,
//! query or fragment, not even an empty one.

use serde_json::Value;

use super::super::csv_list_field::CSVListField;
use super::super::{Context, FieldState, FieldType};
use crate::validation::Validator;
use crate::{Error, OptionData};

#[derive(Debug, Clone, Default)]
pub(in crate::fields) struct OriginField {
    list: CSVListField,
}

/// `normalizeOrigin()`.
pub(crate) fn normalize_origin(origin: &str) -> Option<String> {
    if !crate::validation::url::validate(origin) {
        return None;
    }
    let (scheme, rest) = origin.split_once("://")?;
    // parse_url(): the authority runs to the first `/`, `?` or `#`; anything after it is a
    // path, query or fragment part (an empty one counts).
    if rest.contains(['/', '?', '#']) {
        return None;
    }
    if rest.contains('@') {
        return None;
    }
    let (host, port) = if let Some(end) = rest.strip_prefix('[').and_then(|inner| inner.find(']')) {
        let host = &rest[..end + 2];
        let after = &rest[end + 2..];
        (host, after.strip_prefix(':'))
    } else {
        match rest.rsplit_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (rest, None),
        }
    };
    if host.is_empty() {
        return None;
    }
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return None;
    }
    // parse_url() drops an empty port, and refuses one that isn't a number up to 65535.
    let port = match port {
        None | Some("") => None,
        Some(port) => {
            if !port.bytes().all(|byte| byte.is_ascii_digit()) {
                return None;
            }
            let number: u32 = port.parse().ok()?;
            if number > 65535 {
                return None;
            }
            Some(number)
        }
    };
    if port == Some(0) {
        return None;
    }
    let mut result = format!("{scheme}://{}", host.to_ascii_lowercase());
    if let Some(port) = port {
        if !((scheme == "http" && port == 80) || (scheme == "https" && port == 443)) {
            result.push_str(&format!(":{port}"));
        }
    }
    Some(result)
}

impl OriginField {
    /// `iterateInput()`: the value split on the separator, every item kept.
    fn items(value: &str) -> Vec<&str> {
        value.split(',').collect()
    }
}

impl FieldType for OriginField {
    fn class(&self) -> &'static str {
        r"OPNsense\CaptivePortal\FieldTypes\OriginField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn configure(&mut self, setter: &str, data: &OptionData) -> Result<bool, Error> {
        self.list.configure(setter, data)
    }

    fn set_value(&self, state: &mut FieldState, value: &str) {
        let origins: Vec<String> = Self::items(value)
            .into_iter()
            .map(|origin| normalize_origin(origin).unwrap_or_else(|| origin.to_string()))
            .collect();
        self.list.set_value(state, &origins.join(","));
    }

    fn node_data(&self, state: &FieldState, ctx: &Context) -> Value {
        self.list.node_data(state, ctx)
    }

    fn default_message(&self) -> &'static str {
        "Enter an HTTP origin using scheme, hostname and optional port without a path."
    }

    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        let mut validators = self.list.validators(state, ctx);
        if !state.value.is_empty() {
            let message = state.validation_message(ctx.catalog.gettext(self.default_message()));
            let messages = Self::items(&state.value)
                .into_iter()
                .find(|origin| normalize_origin(origin).is_none())
                .map(|origin| {
                    crate::php::sprintf(
                        ctx.catalog.gettext("\"%s\" is invalid. %s"),
                        &[origin, &message],
                    )
                })
                .into_iter()
                .collect();
            validators.push(Validator::Callback { messages });
        }
        validators
    }
}
