//! `Interfaces/FieldTypes/LaggInterfaceField.php`: the physical devices a LAGG may hold,
//! `<device> (<mac>)`: those `interface list ifconfig` reports that no interface is
//! assigned to.

use serde_json::Value;

use super::super::base_list_field::{as_choices, labels, Listed, NOT_IN_LIST};
use super::super::{Context, FieldState, FieldType, Scope};
use super::{config_interfaces, ifconfig, text};
use crate::php;
use crate::validation::Validator;
use crate::{Error, OptionData};

#[derive(Debug, Clone, Default)]
pub(super) struct LaggInterfaceField {
    listed: Listed,
}

impl FieldType for LaggInterfaceField {
    fn class(&self) -> &'static str {
        r"OPNsense\Interfaces\FieldTypes\LaggInterfaceField"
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
        let assigned: Vec<String> = config_interfaces(ctx.document)
            .into_iter()
            .map(|(_, node)| text(node, "if"))
            .filter(|device| !php::empty(device))
            .collect();
        let answer = ctx.backend.configd_run("interface list ifconfig")?;
        let options = ifconfig(&answer)
            .into_iter()
            .filter(|(device, details)| {
                !assigned.contains(device) && details["is_physical"].as_bool().unwrap_or(false)
            })
            .map(|(device, details)| {
                let mac = details["macaddr"].as_str().unwrap_or_default();
                let label = format!("{device} ({mac})");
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
