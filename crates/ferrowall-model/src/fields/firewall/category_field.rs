//! `Firewall/FieldTypes/CategoryField.php` and `CategoryMapField.php`: a port forward keeps
//! its categories by name, as the legacy page did (CategoryField), and lists them by uuid
//! in a volatile sibling (CategoryMapField) as the other rules hold them.

use serde_json::Value;

use super::super::base_list_field::{as_choices, labels, Listed, NOT_IN_LIST};
use super::super::{Context, FieldState, FieldType, Scope};
use crate::validation::Validator;
use crate::{Element, Error, OptionData};

/// The categories as `(new Category())->categories->category` iterates them: each uuid and
/// name.
fn categories(ctx: &Context) -> Vec<(String, String)> {
    ctx.document
        .find("//OPNsense/Firewall/Category/categories/category")
        .into_iter()
        .filter(|category| category.elements().next().is_some())
        .map(|category| {
            (
                category.attr("uuid").unwrap_or_default().to_string(),
                category
                    .child("name")
                    .map(Element::text)
                    .unwrap_or_default(),
            )
        })
        .collect()
}

#[derive(Debug, Clone, Default)]
pub(super) struct CategoryField {
    listed: Listed,
}

impl FieldType for CategoryField {
    fn class(&self) -> &'static str {
        r"OPNsense\Firewall\FieldTypes\CategoryField"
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
        let names = categories(ctx)
            .into_iter()
            .map(|(_, name)| (name.clone(), name));
        self.listed.options = as_choices(labels(names));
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

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct CategoryMapField;

impl FieldType for CategoryMapField {
    fn class(&self) -> &'static str {
        r"OPNsense\Firewall\FieldTypes\CategoryMapField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(*self)
    }

    /// The uuids of the categories the sibling `category` names, in the categories' order
    /// (`array_intersect_key()` keeps the first array's).
    fn post_load(
        &mut self,
        state: &mut FieldState,
        ctx: &Context,
        scope: Scope,
    ) -> Result<(), Error> {
        let named = scope
            .siblings
            .iter()
            .find(|(tag, _)| tag == "category")
            .map(|(_, value)| value.as_str())
            .unwrap_or_default();
        let names: Vec<&str> = named.split(',').filter(|name| !name.is_empty()).collect();
        // {name: uuid}, the last uuid winning for a repeated name.
        let map = labels(categories(ctx).into_iter().map(|(uuid, name)| (name, uuid)));
        let ids: Vec<String> = map
            .into_iter()
            .filter(|(name, _)| names.contains(&name.as_str()))
            .map(|(_, uuid)| uuid)
            .collect();
        state.value = ids.join(",");
        Ok(())
    }
}
