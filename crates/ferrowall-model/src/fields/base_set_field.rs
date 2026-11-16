//! `FieldTypes/BaseSetField.php`: a value that may be a list joined by `FieldSeparator`
//! (`,` by default) when `AsList` is set.

use serde_json::{json, Value};

use super::base_field::php_array;
use super::{setter_flag, setter_text, FieldState};
use crate::OptionData;

#[derive(Debug, Clone)]
pub(crate) struct BaseSet {
    pub(crate) separator: String,
    pub(crate) as_list: bool,
}

impl BaseSet {
    pub(crate) fn new(as_list: bool) -> BaseSet {
        BaseSet {
            separator: ",".into(),
            as_list,
        }
    }

    /// `setFieldSeparator()` and `setAsList()`.
    pub(crate) fn configure(&mut self, setter: &str, data: &OptionData) -> bool {
        match setter {
            "FieldSeparator" => self.separator = setter_text(data).to_string(),
            "AsList" => self.as_list = setter_flag(data),
            _ => return false,
        }
        true
    }

    /// `iterateInput()`: the items of a list, or the whole value.
    pub(crate) fn items<'a>(&self, value: &'a str) -> Vec<&'a str> {
        if self.as_list && !self.separator.is_empty() {
            value.split(self.separator.as_str()).collect()
        } else {
            vec![value]
        }
    }

    /// `getNodeData()`: a list shows each item as selected; otherwise the plain value.
    pub(crate) fn node_data(&self, state: &FieldState) -> Value {
        if !self.as_list {
            return Value::String(state.value.clone());
        }
        php_array(
            self.items(&state.value)
                .into_iter()
                .map(|item| (item.to_string(), json!({ "value": item, "selected": 1 })))
                .collect(),
        )
    }
}
