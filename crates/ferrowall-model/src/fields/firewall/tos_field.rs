//! `Firewall/FieldTypes/TosField.php`: the TOS and DSCP values pf takes: the names, EF,
//! AF11 to AF43, CS0 to CS7, then 0x0 to 0xff.

use serde_json::Value;

use super::super::base_list_field::{as_choices, Listed, NOT_IN_LIST};
use super::super::{Context, FieldState, FieldType, Scope};
use crate::validation::Validator;
use crate::{Error, OptionData};

#[derive(Debug, Clone, Default)]
pub(super) struct TosField {
    listed: Listed,
}

fn values(ctx: &Context) -> Vec<(String, String)> {
    let mut values: Vec<(String, String)> = [
        ("", "Any"),
        ("lowdelay", "lowdelay"),
        ("critical", "critical"),
        ("inetcontrol", "inetcontrol"),
        ("netcontrol", "netcontrol"),
        ("throughput", "throughput"),
        ("reliability", "reliability"),
    ]
    .iter()
    .map(|(key, label)| ((*key).to_string(), ctx.catalog.gettext(label).to_string()))
    .collect();
    values.push(("ef".into(), "EF".into()));
    for af in [11, 12, 13, 21, 22, 23, 31, 32, 33, 41, 42, 43] {
        values.push((format!("af{af}"), format!("AF{af}")));
    }
    for cs in 0..=7 {
        values.push((format!("cs{cs}"), format!("CS{cs}")));
    }
    for byte in 0..=255 {
        values.push((format!("0x{byte:x}"), format!("0x{byte:02X}")));
    }
    values
}

impl FieldType for TosField {
    fn class(&self) -> &'static str {
        r"OPNsense\Firewall\FieldTypes\TosField"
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
        self.listed.options = as_choices(values(ctx));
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
