//! `Interfaces/FieldTypes/BridgeMemberField.php`: the interfaces a bridge may hold, by
//! description.

use serde_json::Value;

use super::super::base_list_field::{as_choices, labels, Listed, NOT_IN_LIST};
use super::super::{Context, FieldState, FieldType, Scope};
use super::{config_interfaces, described, text};
use crate::php;
use crate::validation::Validator;
use crate::{Error, OptionData};

#[derive(Debug, Clone, Default)]
pub(super) struct BridgeMemberField {
    listed: Listed,
}

impl FieldType for BridgeMemberField {
    fn class(&self) -> &'static str {
        r"OPNsense\Interfaces\FieldTypes\BridgeMemberField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn configure(&mut self, setter: &str, data: &OptionData) -> Result<bool, Error> {
        Ok(self.listed.list.configure(setter, data))
    }

    /// Every interface but the virtual ones. PHP means to skip GRE and loopback devices too,
    /// but calls `str_starts_with('gre', $node->if)` with its arguments swapped, so only a
    /// device named a prefix of "gre" or "lo" is skipped; ferrowall does the same.
    fn post_load(
        &mut self,
        _state: &mut FieldState,
        ctx: &Context,
        _scope: Scope,
    ) -> Result<(), Error> {
        let options = config_interfaces(ctx.document)
            .into_iter()
            .filter(|(_, node)| {
                let device = text(node, "if");
                php::empty(&text(node, "virtual"))
                    && !(!php::empty(&device) && "gre".starts_with(device.as_str()))
                    && !(!php::empty(&device) && "lo".starts_with(device.as_str()))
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
