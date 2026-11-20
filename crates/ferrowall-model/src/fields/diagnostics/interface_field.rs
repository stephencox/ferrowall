//! `Diagnostics/FieldTypes/InterfaceField.php`: every device `interface list ifconfig`
//! reports, with the description of the interface assigned to it, `vtnet0 [LAN]`.

use serde_json::Value;

use super::super::base_list_field::{as_choices, labels, Listed, NOT_IN_LIST};
use super::super::interfaces::{config_interfaces, described, ifconfig, text};
use super::super::{Context, FieldState, FieldType, Scope};
use crate::validation::Validator;
use crate::{Error, OptionData};

#[derive(Debug, Clone, Default)]
pub(super) struct InterfaceField {
    listed: Listed,
}

impl FieldType for InterfaceField {
    fn class(&self) -> &'static str {
        r"OPNsense\Diagnostics\FieldTypes\InterfaceField"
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
        let names = labels(
            config_interfaces(ctx.document)
                .into_iter()
                .map(|(key, node)| (text(node, "if"), described(key, node))),
        );
        let answer = ctx.backend.configd_run("interface list ifconfig")?;
        let options = ifconfig(&answer).into_iter().map(|(device, _)| {
            let label = match names
                .iter()
                .find(|(key, name)| *key == device && !name.is_empty())
            {
                Some((_, name)) => format!("{device} [{name}]"),
                None => device.clone(),
            };
            (device, label)
        });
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
