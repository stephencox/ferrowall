//! `IPsec/FieldTypes/PoolsField.php`: the pools a connection may hand out, the model's own
//! by uuid and the plugins' `radius`, in natural order of their names. PHP builds the list
//! once (a static) when the model first loads.

use serde_json::Value;

use super::super::base_list_field::{as_choices, labels, natcasesort, Listed, NOT_IN_LIST};
use super::super::{Context, FieldState, FieldType};
use crate::validation::Validator;
use crate::{Error, OptionData};

#[derive(Debug, Clone, Default)]
pub(super) struct PoolsField {
    listed: Listed,
    related: bool,
}

impl FieldType for PoolsField {
    fn class(&self) -> &'static str {
        r"OPNsense\IPsec\FieldTypes\PoolsField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn configure(&mut self, setter: &str, data: &OptionData) -> Result<bool, Error> {
        Ok(self.listed.list.configure(setter, data))
    }

    /// The pools, as the model loaded them.
    fn relate_to_own_model(&mut self, content: &Value) -> bool {
        if self.related {
            return false;
        }
        self.related = true;
        let mut pairs = Vec::new();
        if let Some(Value::Object(pools)) = content.pointer("/Pools/Pool") {
            for (uuid, node) in pools {
                pairs.push((
                    uuid.clone(),
                    node["name"].as_str().unwrap_or_default().to_string(),
                ));
            }
        }
        pairs.push(("radius".to_string(), "radius".to_string()));
        let mut options = labels(pairs);
        natcasesort(&mut options);
        self.listed.options = as_choices(options);
        false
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
