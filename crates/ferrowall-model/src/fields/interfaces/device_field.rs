//! `Interfaces/FieldTypes/DeviceField.php`: the device an interface is assigned to, from
//! `interface list assign-opts` (each with its option group, translated, and its icon).
//! Setting it also sets the item's `icon` and `optgroup`, as the page draws them.

use serde_json::Value;

use super::super::base_list_field::{Choice, Listed, NOT_IN_LIST};
use super::super::{Context, FieldState, FieldType, Scope};
use crate::validation::Validator;
use crate::{Error, OptionData};

#[derive(Debug, Clone, Default)]
pub(super) struct DeviceField {
    listed: Listed,
}

impl FieldType for DeviceField {
    fn class(&self) -> &'static str {
        r"OPNsense\Interfaces\FieldTypes\DeviceField"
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
        let answer = ctx.backend.configd_run("interface list assign-opts")?;
        let Ok(Value::Object(devices)) = serde_json::from_str::<Value>(&answer) else {
            self.listed.options.clear();
            return Ok(());
        };
        self.listed.options = devices
            .into_iter()
            .map(|(device, mut option)| {
                if let Some(group) = option.get_mut("optgroup") {
                    if let Some(name) = group.as_str().filter(|name| !name.is_empty()) {
                        *group = Value::String(ctx.catalog.gettext(name).to_string());
                    }
                }
                let choice = match option {
                    Value::Object(entry) => Choice::Entry(entry),
                    other => Choice::Label(other.as_str().unwrap_or_default().to_string()),
                };
                (device, choice)
            })
            .collect();
        Ok(())
    }

    /// `setValue()`: the icon is muted unless the option names one, and the option group is
    /// the option's.
    fn set_value(&self, state: &mut FieldState, value: &str) {
        state.store(value);
        state
            .assigns
            .push(("icon".into(), "fa fa-plug text-muted".into()));
        let found = self.listed.options.iter().find(|(key, _)| key == value);
        if let Some((_, Choice::Entry(option))) = found {
            let group = option["optgroup"].as_str().unwrap_or_default();
            state.assigns.push(("optgroup".into(), group.to_string()));
            if let Some(icon) = option["data"]["icon"]
                .as_str()
                .filter(|icon| !icon.is_empty())
            {
                state.assigns.push(("icon".into(), icon.to_string()));
            }
        }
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
