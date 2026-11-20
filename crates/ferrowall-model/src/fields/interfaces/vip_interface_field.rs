//! `Interfaces/FieldTypes/VipInterfaceField.php`: the interfaces a virtual IP may sit on,
//! by description; interface groups and `enc0` can't hold one.

use serde_json::Value;

use super::super::base_list_field::{as_choices, labels, Listed, NOT_IN_LIST};
use super::super::{Context, FieldState, FieldType, Scope};
use super::{config_interfaces, described, text};
use crate::php;
use crate::validation::Validator;
use crate::{Error, OptionData};

#[derive(Debug, Clone, Default)]
pub(super) struct VipInterfaceField {
    listed: Listed,
}

impl FieldType for VipInterfaceField {
    fn class(&self) -> &'static str {
        r"OPNsense\Interfaces\FieldTypes\VipInterfaceField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn configure(&mut self, setter: &str, data: &OptionData) -> Result<bool, Error> {
        Ok(self.listed.list.configure(setter, data))
    }

    fn post_load(
        &mut self,
        _state: &mut FieldState,
        ctx: &Context,
        _scope: Scope,
    ) -> Result<(), Error> {
        let options = config_interfaces(ctx.document)
            .into_iter()
            .filter(|(_, node)| {
                let kind = text(node, "type");
                let device = text(node, "if");
                !(!php::empty(&kind) && kind == "group")
                    && !(!php::empty(&device) && device == "enc0")
            })
            .map(|(key, node)| (key.to_string(), described(key, node)));
        self.listed.options = as_choices(labels(options));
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
