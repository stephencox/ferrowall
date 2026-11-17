//! `FieldTypes/AuthenticationServerField.php`: an authentication server by name, as
//! `AuthenticationFactory::listServers()` lists them: the local database first, then each
//! `system/authserver` with a type and a name. Single sign-on providers come from plugins;
//! core has none.

use serde_json::Value;

use super::base_list_field::{as_choices, labels, natcasesort, Filters, Listed, NOT_IN_LIST};
use super::{Context, FieldState, FieldType, Scope};
use crate::validation::Validator;
use crate::{php, Element, Error, OptionData};

#[derive(Debug, Clone, Default)]
pub(super) struct AuthenticationServerField {
    listed: Listed,
    filters: Filters,
}

/// `listServers()`: each server's settings by name, in order.
fn servers(ctx: &Context) -> Vec<(String, Vec<(String, String)>)> {
    let mut servers = vec![(
        "Local Database".to_string(),
        vec![
            ("name".into(), "Local Database".into()),
            ("type".into(), "local".into()),
        ],
    )];
    let system = ctx.document.root.child("system");
    for server in system
        .into_iter()
        .flat_map(|system| system.children_named("authserver"))
    {
        if php::empty_child(server, "type") || php::empty_child(server, "name") {
            continue;
        }
        let settings: Vec<(String, String)> = server
            .elements()
            .map(|item| (item.name.clone(), item.text()))
            .collect();
        let name = server.child("name").map(Element::text).unwrap_or_default();
        match servers.iter_mut().find(|(existing, _)| *existing == name) {
            Some(entry) => entry.1 = settings,
            None => servers.push((name, settings)),
        }
    }
    servers
}

impl FieldType for AuthenticationServerField {
    fn class(&self) -> &'static str {
        r"OPNsense\Base\FieldTypes\AuthenticationServerField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn configure(&mut self, setter: &str, data: &OptionData) -> Result<bool, Error> {
        match setter {
            "filters" => self.filters = Filters::parse(data)?,
            // The service only selects single sign-on providers, which core doesn't have.
            "service" => {}
            _ => return Ok(self.listed.list.configure(setter, data)),
        }
        Ok(true)
    }

    fn post_load(
        &mut self,
        _state: &mut FieldState,
        ctx: &Context,
        _scope: Scope,
    ) -> Result<(), Error> {
        let setting = |settings: &[(String, String)], name: &str| {
            settings
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.clone())
        };
        let mut options = labels(
            servers(ctx)
                .into_iter()
                .filter(|(_, settings)| {
                    self.filters
                        .matches(|name| setting(settings, name), Some("0"))
                })
                .map(|(key, settings)| (key, setting(&settings, "name").unwrap_or_default())),
        );
        natcasesort(&mut options);
        self.listed.options = as_choices(options);
        Ok(())
    }

    fn node_data(&self, state: &FieldState, ctx: &Context) -> Value {
        self.listed.node_data(state, ctx.catalog)
    }

    fn description(&self, state: &FieldState, _ctx: &Context) -> String {
        self.listed.description(state)
    }

    fn default_message(&self) -> &'static str {
        NOT_IN_LIST
    }

    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        self.listed
            .validators(state, ctx.catalog.gettext(self.default_message()))
    }
}
