//! `Firewall/FieldTypes/InterfaceField.php`: the configured interfaces but groups, each by
//! its description (or its key in capitals), sorted as `natcasesort()` sorts them.

use serde_json::Value;

use super::super::base_list_field::{as_choices, natcasesort, Listed, NOT_IN_LIST};
use super::super::interfaces::{config_interfaces, text};
use super::super::{Context, FieldState, FieldType, Scope};
use crate::validation::Validator;
use crate::{Error, OptionData};

#[derive(Debug, Clone, Default)]
pub(super) struct InterfaceField {
    listed: Listed,
}

impl FieldType for InterfaceField {
    fn class(&self) -> &'static str {
        r"OPNsense\Firewall\FieldTypes\InterfaceField"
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
        let mut options: Vec<(String, String)> = config_interfaces(ctx.document)
            .into_iter()
            .filter(|(_, node)| text(node, "type") != "group")
            .map(|(key, node)| {
                let descr = text(node, "descr");
                let label = if descr.is_empty() {
                    key.to_uppercase()
                } else {
                    descr
                };
                (key.to_string(), label)
            })
            .collect();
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
