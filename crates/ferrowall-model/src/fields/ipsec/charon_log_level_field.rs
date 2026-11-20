//! `IPsec/FieldTypes/CharonLogLevelField.php`: a charon log level, required, 1 unless set.

use serde_json::Value;

use super::super::base_list_field::{BaseList, Choice, NOT_IN_LIST};
use super::super::{Context, FieldState, FieldType};
use crate::validation::Validator;
use crate::{Error, OptionData};

/// The levels and their (untranslated) descriptions.
const LEVELS: [(&str, &str); 6] = [
    ("-1", "Absolutely silent"),
    ("0", "Very basic auditing logs, (e.g. SA up/SA down)"),
    ("1", "Generic control flow with errors (default)"),
    ("2", "More detailed debugging control flow"),
    ("3", "Including RAW data dumps in hex"),
    ("4", "Also include sensitive material in dumps, e.g. keys"),
];

#[derive(Debug, Clone, Default)]
pub(super) struct CharonLogLevelField {
    list: BaseList,
}

fn options(ctx: &Context) -> Vec<(String, Choice)> {
    LEVELS
        .iter()
        .map(|(key, label)| {
            (
                (*key).to_string(),
                Choice::Label(ctx.catalog.gettext(label).to_string()),
            )
        })
        .collect()
}

impl FieldType for CharonLogLevelField {
    fn class(&self) -> &'static str {
        r"OPNsense\IPsec\FieldTypes\CharonLogLevelField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn initial_value(&self) -> &'static str {
        "1"
    }

    fn initial_required(&self) -> bool {
        true
    }

    fn configure(&mut self, setter: &str, data: &OptionData) -> Result<bool, Error> {
        Ok(self.list.configure(setter, data))
    }

    fn node_data(&self, state: &FieldState, ctx: &Context) -> Value {
        self.list.node_options(state, &options(ctx), ctx.catalog)
    }

    fn description(&self, state: &FieldState, ctx: &Context) -> String {
        BaseList::description(state, &options(ctx))
    }

    fn default_message(&self) -> &'static str {
        NOT_IN_LIST
    }

    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        self.list
            .validators(state, ctx.catalog.gettext(self.default_message()), |item| {
                LEVELS.iter().any(|(key, _)| *key == item)
            })
    }
}
