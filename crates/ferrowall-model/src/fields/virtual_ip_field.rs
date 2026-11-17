//! `FieldTypes/VirtualIPField.php`: a virtual IP, by address or (with `Key` `mvc`) by
//! uuid, optionally only of the modes in `Type`.

use serde_json::Value;

use super::base_list_field::{as_choices, labels, natcasesort, Listed, NOT_IN_LIST};
use super::{setter_text, Context, FieldState, FieldType, Scope};
use crate::validation::Validator;
use crate::{Element, Error, OptionData};

#[derive(Debug, Clone)]
pub(super) struct VirtualIPField {
    listed: Listed,
    vip_type: String,
    legacy_key: bool,
}

impl Default for VirtualIPField {
    fn default() -> VirtualIPField {
        VirtualIPField {
            listed: Listed::default(),
            vip_type: "*".into(),
            legacy_key: true,
        }
    }
}

impl FieldType for VirtualIPField {
    fn class(&self) -> &'static str {
        r"OPNsense\Base\FieldTypes\VirtualIPField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn configure(&mut self, setter: &str, data: &OptionData) -> Result<bool, Error> {
        match setter {
            "type" => self.vip_type = setter_text(data).to_string(),
            "key" => {
                if setter_text(data).eq_ignore_ascii_case("mvc") {
                    self.legacy_key = false;
                }
            }
            _ => return Ok(self.listed.list.configure(setter, data)),
        }
        Ok(true)
    }

    fn post_load(
        &mut self,
        _state: &mut FieldState,
        ctx: &Context,
        _scope: Scope,
    ) -> Result<(), Error> {
        let root = &ctx.document.root;
        let text = |element: &Element, name: &str| {
            element.child(name).map(Element::text).unwrap_or_default()
        };
        let types: Vec<&str> = self.vip_type.split(',').collect();
        let vips = root
            .child("virtualip")
            .into_iter()
            .flat_map(|section| section.children_named("vip"));
        let mut options = labels(
            vips.filter(|vip| self.vip_type == "*" || types.contains(&text(vip, "mode").as_str()))
                .map(|vip| {
                    let interface = text(vip, "interface");
                    // PHP looks for the description under a root element named after the
                    // interface, which config.xml doesn't have, so this is the interface name.
                    let interface_name = root
                        .child(&interface)
                        .and_then(|element| element.child("descr"))
                        .map_or(interface.clone(), Element::text);
                    let (subnet, descr) = (text(vip, "subnet"), text(vip, "descr"));
                    let caption = if crate::php::empty_child(vip, "vhid") {
                        crate::php::sprintf(
                            ctx.catalog.gettext("[%s] %s on %s"),
                            &[&subnet, &descr, &interface_name],
                        )
                    } else {
                        crate::php::sprintf(
                            ctx.catalog.gettext("[%s] %s on %s (vhid %s)"),
                            &[&subnet, &descr, &interface_name, &text(vip, "vhid")],
                        )
                    };
                    let key = if self.legacy_key {
                        text(vip, "subnet")
                    } else {
                        vip.attr("uuid").unwrap_or_default().to_string()
                    };
                    (key, caption)
                }),
        );
        natcasesort(&mut options);
        self.listed.options = as_choices(options);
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
