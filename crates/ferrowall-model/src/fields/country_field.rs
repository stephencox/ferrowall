//! `FieldTypes/CountryField.php`: an ISO 3166 country code from the tzdata list, and with
//! `AddInverted` its negation (`!NZ`).

use serde_json::Value;

use super::base_list_field::{BaseList, Choice, NOT_IN_LIST};
use super::{setter_flag, Context, FieldState, FieldType};
use crate::validation::Validator;
use crate::{php, Error, OptionData};

#[derive(Debug, Clone, Default)]
pub(super) struct CountryField {
    list: BaseList,
    add_inverse: bool,
}

impl CountryField {
    /// `actionPostLoadingEvent()`: each line's code and name, sorted by name with
    /// `natcasesort()`.
    fn options(&self, ctx: &Context) -> Vec<(String, Choice)> {
        let mut options: Vec<(String, String)> = Vec::new();
        for line in ctx.system.countries().split('\n') {
            let line = line.trim_matches([' ', '\t', '\n', '\r', '\0', '\x0b']);
            if line.len() > 3 && !line.starts_with('#') {
                let (code, name) = line.split_at(2);
                let name = name.trim_matches([' ', '\t', '\n', '\r', '\0', '\x0b']);
                options.push((code.to_string(), name.to_string()));
                if self.add_inverse {
                    options.push((format!("!{code}"), format!("{name} (not)")));
                }
            }
        }
        options.sort_by(|(_, a), (_, b)| php::strnatcasecmp(a, b));
        options
            .into_iter()
            .map(|(code, name)| (code, Choice::Label(name)))
            .collect()
    }
}

impl FieldType for CountryField {
    fn class(&self) -> &'static str {
        r"OPNsense\Base\FieldTypes\CountryField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn configure(&mut self, setter: &str, data: &OptionData) -> Result<bool, Error> {
        if setter == "addinverted" {
            self.add_inverse = setter_flag(data);
            return Ok(true);
        }
        Ok(self.list.configure(setter, data))
    }

    fn node_data(&self, state: &FieldState, ctx: &Context) -> Value {
        self.list
            .node_options(state, &self.options(ctx), ctx.catalog)
    }

    fn description(&self, state: &FieldState, ctx: &Context) -> String {
        BaseList::description(state, &self.options(ctx))
    }

    fn default_message(&self) -> &'static str {
        NOT_IN_LIST
    }

    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        let options = self.options(ctx);
        self.list
            .validators(state, ctx.catalog.gettext(self.default_message()), |item| {
                options.iter().any(|(key, _)| key == item)
            })
    }
}
