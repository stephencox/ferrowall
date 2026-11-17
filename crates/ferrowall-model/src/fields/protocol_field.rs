//! `FieldTypes/ProtocolField.php`: an IP protocol from `/etc/protocols`, upper case by
//! default, with the common ones first and `any` when the field is required.

use serde_json::Value;

use super::base_list_field::{BaseList, Choice, NOT_IN_LIST};
use super::{Case, Context, FieldState, FieldType};
use crate::validation::Validator;
use crate::{php, Error, OptionData};

/// IPv6 extension headers, which `/etc/protocols` lists but a rule can't match.
const IPV6_EXTENSIONS: [&str; 5] = [
    "IPV6-ROUTE",
    "IPV6-FRAG",
    "IPV6-OPTS",
    "IPV6-NONXT",
    "MOBILITY-HEADER",
];
/// Shown first, in this order.
const PRIORITY: [&str; 10] = [
    "TCP", "UDP", "TCP/UDP", "ICMP", "ESP", "AH", "GRE", "IGMP", "PIM", "OSPF",
];

#[derive(Debug, Clone, Default)]
pub(super) struct ProtocolField {
    list: BaseList,
    additional: Vec<(String, String)>,
}

impl ProtocolField {
    /// `actionPostLoadingEvent()`.
    fn options(&self, state: &FieldState, ctx: &Context) -> Vec<(String, Choice)> {
        let mut options: Vec<(String, String)> = Vec::new();
        let set = |options: &mut Vec<(String, String)>, key: String, value: String| match options
            .iter_mut()
            .find(|(existing, _)| *existing == key)
        {
            Some(entry) => entry.1 = value,
            None => options.push((key, value)),
        };
        for line in ctx
            .system
            .protocols()
            .split('\n')
            .filter(|line| !line.starts_with('#'))
        {
            let parts = php::split_whitespace_runs(line);
            if parts.len() >= 4 && php::greater_than_zero(parts[1]) {
                let protocol = state.apply_change_case(parts[0]);
                if !IPV6_EXTENSIONS.contains(&protocol.to_ascii_uppercase().as_str()) {
                    let upper = protocol.to_ascii_uppercase();
                    set(&mut options, protocol, upper);
                }
            }
        }
        let mut any_label = ctx.catalog.gettext("any").to_string();
        for (key, value) in &self.additional {
            if key.eq_ignore_ascii_case("any") {
                any_label = value.clone();
            } else {
                set(&mut options, state.apply_change_case(key), value.clone());
            }
        }
        // arsort(SORT_NATURAL | SORT_FLAG_CASE), stable as PHP 8's sorts are.
        options.sort_by(|(_, a), (_, b)| php::strnatcasecmp(b, a));
        for priority in PRIORITY.iter().rev() {
            let priority = state.apply_change_case(priority);
            if let Some(at) = options.iter().position(|(key, _)| *key == priority) {
                let entry = options.remove(at);
                options.push(entry);
            }
        }
        if state.required {
            set(&mut options, "any".into(), any_label);
        }
        options.reverse();
        options
            .into_iter()
            .map(|(key, label)| (key, Choice::Label(label)))
            .collect()
    }
}

impl FieldType for ProtocolField {
    fn class(&self) -> &'static str {
        r"OPNsense\Base\FieldTypes\ProtocolField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn initial_change_case(&self) -> Option<Case> {
        Some(Case::Upper)
    }

    fn configure(&mut self, setter: &str, data: &OptionData) -> Result<bool, Error> {
        if setter != "addoptions" {
            return Ok(self.list.configure(setter, data));
        }
        if let OptionData::Map(entries) = data {
            self.additional = entries
                .iter()
                .map(|(key, value)| (key.clone(), super::setter_text(value).to_string()))
                .collect();
        }
        Ok(true)
    }

    /// `any` stays lower case; anything else changes case. The override reads
    /// `$this->internalFieldLoaded`, which is private to `BaseField` and so `null` here: the
    /// initial value is never recorded, and the field always counts as changed.
    fn set_value(&self, state: &mut FieldState, value: &str) {
        state.value = if value.eq_ignore_ascii_case("any") {
            value.to_ascii_lowercase()
        } else {
            state.apply_change_case(value)
        };
    }

    fn node_data(&self, state: &FieldState, ctx: &Context) -> Value {
        self.list
            .node_options(state, &self.options(state, ctx), ctx.catalog)
    }

    fn description(&self, state: &FieldState, ctx: &Context) -> String {
        BaseList::description(state, &self.options(state, ctx))
    }

    fn default_message(&self) -> &'static str {
        NOT_IN_LIST
    }

    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        let options = self.options(state, ctx);
        self.list
            .validators(state, ctx.catalog.gettext(self.default_message()), |item| {
                options.iter().any(|(key, _)| key == item)
            })
    }
}
