//! `Unbound/FieldTypes/AliasReflector.php`: a host override's aliases, a HostnameField list
//! whose value mirrors the model's `aliases.alias` items that point at the host. Loading
//! fills it from those items (`actionPostLoadingEvent()`); setting it adds and deletes items
//! (`setValue()`), which `crate::unbound::reflect_aliases()` does over the model.

use serde_json::Value;

use super::super::hostname_field::{php_trim, HostnameField};
use super::super::{Context, FieldState, FieldType, Scope};
use crate::validation::Validator;
use crate::{php, Error, OptionData};

#[derive(Debug, Clone, Default)]
pub(super) struct AliasReflector {
    host: HostnameField,
    /// `$postLoadValue`: the names loading found. An item added later is a copy of the
    /// array's first item, this list included, as PHP's `clone` copies it.
    post_load: Vec<String>,
}

/// The host's uuid from its field's reference (`hosts.host.<uuid>.aliases`), empty for the
/// array's template.
fn host_uuid(reference: &str) -> &str {
    let mut parts = reference.rsplit('.');
    parts.next();
    parts.next().filter(|uuid| uuid.len() == 36).unwrap_or("")
}

impl FieldType for AliasReflector {
    fn class(&self) -> &'static str {
        r"OPNsense\Unbound\FieldTypes\AliasReflector"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn configure(&mut self, setter: &str, data: &OptionData) -> Result<bool, Error> {
        self.host.configure(setter, data)
    }

    /// `actionPostLoadingEvent()`: `<hostname>.<domain>` of each stored alias of this host,
    /// the host's own domain where the alias has none (`getHostAliases()`, which reads the
    /// model's items as stored).
    fn post_load(
        &mut self,
        state: &mut FieldState,
        ctx: &Context,
        scope: Scope,
    ) -> Result<(), Error> {
        let uuid = host_uuid(&state.reference);
        let own_domain = scope
            .siblings
            .iter()
            .find(|(tag, _)| tag == "domain")
            .map(|(_, value)| value.clone())
            .unwrap_or_default();
        self.post_load = crate::unbound::stored_aliases(ctx.document)
            .into_iter()
            .filter(|alias| alias.host == uuid)
            .map(|alias| {
                let mut name = if php::empty(&alias.hostname) {
                    String::new()
                } else {
                    format!("{}.", alias.hostname)
                };
                name.push_str(if php::empty(&alias.domain) {
                    &own_domain
                } else {
                    &alias.domain
                });
                name
            })
            .collect();
        // `setValues()`: the names that aren't empty, joined.
        let joined = self
            .post_load
            .iter()
            .filter(|name| !name.is_empty())
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(self.host.separator());
        self.set_value(state, &joined);
        Ok(())
    }

    fn post_load_value(&self) -> Option<&[String]> {
        Some(&self.post_load)
    }

    fn set_value(&self, state: &mut FieldState, value: &str) {
        state.store(php_trim(value));
    }

    fn node_data(&self, state: &FieldState, ctx: &Context) -> Value {
        self.host.node_data(state, ctx)
    }

    fn default_message(&self) -> &'static str {
        "[%s] is not a valid host/domain name."
    }

    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        self.host
            .validators_with(state, ctx.catalog.gettext(self.default_message()))
    }
}

#[cfg(test)]
mod tests {
    use super::host_uuid;

    #[test]
    fn the_host_uuid_comes_from_the_reference() {
        assert_eq!(
            host_uuid("hosts.host.6b100000-0000-4000-8000-000000000001.aliases"),
            "6b100000-0000-4000-8000-000000000001"
        );
        assert_eq!(host_uuid("hosts.host.aliases"), "");
    }
}
