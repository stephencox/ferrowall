//! `FieldTypes/NetworkAliasField.php`: a rule's source or destination: `any`, the firewall
//! itself, an interface's network or address, a network alias, or an IP address or subnet.

use serde_json::Value;

use super::base_list_field::{as_choices, Listed};
use super::{Context, FieldState, FieldType, Scope};
use crate::validation::Validator;
use crate::{php, Element, Error, OptionData};

#[derive(Debug, Clone, Default)]
pub(super) struct NetworkAliasField(Listed);

impl FieldType for NetworkAliasField {
    fn class(&self) -> &'static str {
        r"OPNsense\Base\FieldTypes\NetworkAliasField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn configure(&mut self, setter: &str, data: &OptionData) -> Result<bool, Error> {
        Ok(self.0.list.configure(setter, data))
    }

    fn post_load(
        &mut self,
        _state: &mut FieldState,
        ctx: &Context,
        _scope: Scope,
    ) -> Result<(), Error> {
        let gettext = |msgid| ctx.catalog.gettext(msgid);
        let mut options = vec![
            ("any".to_string(), gettext("any").to_string()),
            ("(self)".to_string(), gettext("This Firewall").to_string()),
        ];
        let root = &ctx.document.root;
        for interface in root
            .child("interfaces")
            .into_iter()
            .flat_map(Element::elements)
        {
            let descr = match interface.child("descr").map(Element::text) {
                Some(descr) if !php::empty(&descr) => descr,
                _ => interface.name.to_ascii_uppercase(),
            };
            let descr = php::htmlspecialchars(&descr);
            options.push((
                interface.name.clone(),
                format!("{descr} {}", gettext("net")),
            ));
            if interface.child("virtual").is_none() {
                let address = format!("{descr} {}", gettext("address"));
                options.push((format!("{}ip", interface.name), address));
            }
        }
        // Alias::getCachedData(): every alias but the port aliases.
        for alias in ctx.document.find("//OPNsense/Firewall/Alias/aliases/alias") {
            let text = |name: &str| alias.child(name).map(Element::text).unwrap_or_default();
            if text("type") != "port" {
                options.push((text("name"), text("name")));
            }
        }
        self.0.options = as_choices(super::base_list_field::labels(options));
        Ok(())
    }

    /// `getNodeOptions()` returns the value itself, not the option list.
    fn node_data(&self, state: &FieldState, _ctx: &Context) -> Value {
        Value::String(state.value.clone())
    }

    fn description(&self, state: &FieldState, _ctx: &Context) -> String {
        self.0.description(state)
    }

    fn default_message(&self) -> &'static str {
        "%s is not a valid source IP address or alias."
    }

    /// `getValidators()` first adds the value to the options when it is an address or a
    /// subnet. `defaultValidationMessage()` already holds the value, put into the translation.
    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        let value = state.value.as_str();
        let address = php::filter_ip(value, true, true) || php::is_subnet(value);
        let message = ctx
            .catalog
            .gettext(self.default_message())
            .replacen("%s", value, 1);
        self.0.list.validators(state, &message, |item| {
            self.0.is_option(item) || (address && item == value)
        })
    }
}
