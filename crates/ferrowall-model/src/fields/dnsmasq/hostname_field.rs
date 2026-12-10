//! `Dnsmasq/FieldTypes/HostnameField.php`: a host label, or with `IsDomain` dot-separated
//! labels (255 characters at most), each 1–63 letters, digits, `-` or `_` not starting with
//! `-` or `_`; `*` only with `IsWildcardAllowed`. A list with `AsList`. With `IsLegacyXML` a
//! stored `<item>` list (host, domain, description) is flattened to its FQDNs, the
//! descriptions given to the item's `comments`. (Before 26.7.11 the setter was
//! `setLegacyXML()`, so the model's own `<IsLegacyXML>` never took effect.)

use serde_json::Value;

use super::super::base_set_field::BaseSet;
use super::super::{setter_flag, Context, FieldState, FieldType};
use crate::validation::Validator;
use crate::{php, Element, Error, OptionData};

#[derive(Debug, Clone)]
pub(super) struct HostnameField {
    set: BaseSet,
    domain: bool,
    wildcard: bool,
    legacy_xml: bool,
}

impl Default for HostnameField {
    fn default() -> Self {
        HostnameField {
            set: BaseSet::new(false),
            domain: false,
            wildcard: false,
            legacy_xml: false,
        }
    }
}

/// `/^(?![_-])[A-Za-z0-9_-]{1,63}$/` (a final newline allowed, as PCRE's `$` allows it).
fn valid_label(label: &str) -> bool {
    let label = label.strip_suffix('\n').unwrap_or(label);
    !label.is_empty()
        && label.len() <= 63
        && !label.starts_with(['_', '-'])
        && label
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

fn child_text(element: &Element, tag: &str) -> String {
    element.child(tag).map(Element::text).unwrap_or_default()
}

impl FieldType for HostnameField {
    fn class(&self) -> &'static str {
        r"OPNsense\Dnsmasq\FieldTypes\HostnameField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn configure(&mut self, setter: &str, data: &OptionData) -> Result<bool, Error> {
        match setter {
            "isdomain" => self.domain = setter_flag(data),
            "iswildcardallowed" => self.wildcard = setter_flag(data),
            "islegacyxml" => self.legacy_xml = setter_flag(data),
            _ => return Ok(self.set.configure(setter, data)),
        }
        Ok(true)
    }

    fn node_data(&self, state: &FieldState, _ctx: &Context) -> Value {
        self.set.node_data(state)
    }

    /// `setValue()` of the stored XML: with `IsLegacyXML` and `<item>`s, their FQDNs joined by
    /// commas (an item without a domain skipped), and `[fqdn] description` lines for the
    /// item's `comments`.
    fn load(&self, state: &mut FieldState, stored: &[&Element]) {
        let Some(first) = stored.first() else {
            return;
        };
        let items: Vec<&Element> = first.children_named("item").collect();
        if !self.legacy_xml || items.is_empty() {
            state.store(&first.text());
            return;
        }
        let mut fqdns = Vec::new();
        let mut comments = Vec::new();
        for item in items {
            let domain = child_text(item, "domain");
            if php::empty(&domain) {
                continue;
            }
            let host = child_text(item, "host");
            let fqdn = if php::empty(&host) {
                domain
            } else {
                format!("{host}.{domain}")
            };
            let description = child_text(item, "description");
            if !php::empty(&description) {
                comments.push(format!("[{fqdn}] {description}"));
            }
            fqdns.push(fqdn);
        }
        state.assigns.push(("comments".into(), comments.join("\n")));
        state.store(&fqdns.join(","));
    }

    fn default_message(&self) -> &'static str {
        "Labels must be 1–63 characters, start with a letter or digit, and may contain only letters, digits, '-' or '_'. "
    }

    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        let invalid = || state.validation_message(ctx.catalog.gettext(self.default_message()));
        let mut messages = Vec::new();
        for item in self.set.items(&state.value) {
            if item.is_empty() {
                continue;
            }
            if item == "*" {
                if !self.wildcard {
                    messages.push(
                        ctx.catalog
                            .gettext("Wildcards are not allowed.")
                            .to_string(),
                    );
                }
                break;
            }
            if self.domain && item.len() > 255 {
                messages.push(
                    ctx.catalog
                        .gettext("All labels combined may not exceed 255 characters.")
                        .to_string(),
                );
                break;
            }
            let labels: Vec<&str> = if self.domain {
                item.split('.').collect()
            } else {
                vec![item]
            };
            if !labels.into_iter().all(valid_label) {
                messages.push(invalid());
                break;
            }
        }
        vec![Validator::Callback { messages }]
    }
}
