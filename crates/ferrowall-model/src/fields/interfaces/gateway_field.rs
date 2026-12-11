//! `Interfaces/FieldTypes/GatewayField.php` (26.7.10): the configured gateways of the field's
//! protocol (`<Protocol>`, inet by default), each by its name.

use serde_json::Value;

use super::super::base_list_field::{as_choices, Listed, NOT_IN_LIST};
use super::super::{setter_text, Context, FieldState, FieldType, Scope};
use crate::validation::Validator;
use crate::{Error, OptionData};

#[derive(Debug, Clone)]
pub(super) struct GatewayField {
    listed: Listed,
    protocol: String,
}

impl Default for GatewayField {
    fn default() -> GatewayField {
        GatewayField {
            listed: Listed::default(),
            protocol: "inet".into(),
        }
    }
}

impl FieldType for GatewayField {
    fn class(&self) -> &'static str {
        r"OPNsense\Interfaces\FieldTypes\GatewayField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn configure(&mut self, setter: &str, data: &OptionData) -> Result<bool, Error> {
        // Setters arrive lowercased (PHP method names ignore case): setProtocol().
        if setter == "protocol" {
            self.protocol = setter_text(data).to_string();
            return Ok(true);
        }
        Ok(self.listed.list.configure(setter, data))
    }

    fn post_load(
        &mut self,
        _state: &mut FieldState,
        ctx: &Context,
        _scope: Scope,
    ) -> Result<(), Error> {
        let text = |value: Option<&Value>| match value {
            Some(Value::String(text)) => text.clone(),
            _ => String::new(),
        };
        let options = crate::routing::gateway_iterator(ctx)
            .into_iter()
            .filter(|gateway| text(gateway.get("ipprotocol")) == self.protocol)
            .map(|gateway| (text(gateway.get("name")), text(gateway.get("name"))))
            .collect();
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
