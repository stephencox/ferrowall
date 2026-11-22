//! `OpenVPN/FieldTypes/OpenVPNServerField.php`: the servers an override may name. The
//! legacy `openvpn-server` sections by vpnid, then the model's own server instances by uuid,
//! in natural order of their labels. PHP builds the list once (a static) when the model
//! first loads, so a server added later in the same request isn't in it.

use serde_json::Value;

use super::super::base_list_field::{as_choices, labels, natcasesort, Listed, NOT_IN_LIST};
use super::super::{Context, FieldState, FieldType, Scope};
use crate::validation::Validator;
use crate::{Element, Error, OptionData};

#[derive(Debug, Clone, Default)]
pub(super) struct OpenVPNServerField {
    listed: Listed,
    /// The legacy servers, from `post_load()`, before the instances join them.
    legacy: Vec<(String, String)>,
    related: bool,
}

fn text(element: &Element, tag: &str) -> String {
    element.child(tag).map(Element::text).unwrap_or_default()
}

impl FieldType for OpenVPNServerField {
    fn class(&self) -> &'static str {
        r"OPNsense\OpenVPN\FieldTypes\OpenVPNServerField"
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
        self.legacy = ctx
            .document
            .root
            .child("openvpn")
            .into_iter()
            .flat_map(|openvpn| openvpn.children_named("openvpn-server"))
            .map(|server| {
                let label = format!(
                    "{} ({} / {})",
                    text(server, "description"),
                    text(server, "local_port"),
                    text(server, "protocol")
                );
                (text(server, "vpnid"), label)
            })
            .collect();
        self.listed.options = as_choices(labels(self.legacy.clone()));
        Ok(())
    }

    /// The server instances, as the model loaded them.
    fn relate_to_own_model(&mut self, content: &Value) -> bool {
        if self.related {
            return false;
        }
        self.related = true;
        let mut pairs = self.legacy.clone();
        if let Some(Value::Object(instances)) = content.pointer("/Instances/Instance") {
            for (uuid, node) in instances {
                let field = |name: &str| node[name].as_str().unwrap_or_default().to_string();
                if field("role") != "server" {
                    continue;
                }
                let port = match field("port") {
                    port if crate::php::empty(&port) => "1194".to_string(),
                    port => port,
                };
                let label = format!(
                    "{} ({port} / {})",
                    field("description"),
                    field("proto").to_uppercase()
                );
                pairs.push((uuid.clone(), label));
            }
        }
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
