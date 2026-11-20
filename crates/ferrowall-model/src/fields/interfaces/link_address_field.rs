//! `Interfaces/FieldTypes/LinkAddressField.php`: where a GIF or GRE tunnel starts, an
//! interface, a CARP VIP (`<interface>_vip<vhid>`), an IP alias or a plain address.
//!
//! The field is volatile: its value is the item's `ipaddr` when set, else its `if`, and
//! setting it sets one of those and clears the other. A new item reads as empty, because
//! PHP's `ArrayField::add()` applies the default (`wan`) before the field has its parent.

use serde_json::{json, Map, Value};

use super::super::{Context, FieldState, FieldType, Scope};
use super::{config_interfaces, described, text};
use crate::gettext::Catalog;
use crate::validation::Validator;
use crate::{php, Document, Error, OptionData};

#[derive(Debug, Clone, Default)]
pub(super) struct LinkAddressField {
    /// Every address the field knows, with its label.
    known: Vec<(String, String)>,
}

/// The interfaces, CARP VIPs and IP aliases a tunnel may start from, each group's items by
/// label (`natcasesort()`).
struct Groups {
    interfaces: Vec<(String, String)>,
    carp: Vec<(String, String)>,
    ipalias: Vec<(String, String)>,
}

fn groups(document: &Document) -> Groups {
    let mut found = Groups {
        interfaces: Vec::new(),
        carp: Vec::new(),
        ipalias: Vec::new(),
    };
    for (key, node) in config_interfaces(document) {
        if php::empty(&text(node, "virtual")) {
            found
                .interfaces
                .push((key.to_string(), described(key, node)));
        }
    }
    let vips = document.root.child("virtualip");
    for node in vips.iter().flat_map(|vips| vips.elements()) {
        let label = format!("{} ({})", text(node, "subnet"), text(node, "descr"));
        match text(node, "mode").as_str() {
            "carp" => {
                let key = format!("{}_vip{}", text(node, "interface"), text(node, "vhid"));
                put(&mut found.carp, key, label);
            }
            "ipalias" => put(&mut found.ipalias, text(node, "subnet"), label),
            _ => {}
        }
    }
    for items in [&mut found.interfaces, &mut found.carp, &mut found.ipalias] {
        items.sort_by(|(_, a), (_, b)| php::strnatcasecmp(a, b));
    }
    found
}

/// `$items[$key] = $label`: a repeated key keeps its place with the later label.
fn put(items: &mut Vec<(String, String)>, key: String, label: String) {
    match items.iter_mut().find(|(existing, _)| *existing == key) {
        Some(entry) => entry.1 = label,
        None => items.push((key, label)),
    }
}

/// `getPredefinedOptions()`: the option groups by kind, each with its title and, when it
/// has any, its items, for the tunnels' `getIfOptions`.
pub fn link_address_options(document: &Document, catalog: &Catalog) -> Value {
    let found = groups(document);
    let group = |items: Vec<(String, String)>, title: &str| {
        let mut entry = Map::new();
        if !items.is_empty() {
            let items: Map<String, Value> = items
                .into_iter()
                .map(|(key, label)| (key, Value::String(label)))
                .collect();
            entry.insert("items".into(), Value::Object(items));
        }
        entry.insert("title".into(), json!(catalog.gettext(title)));
        Value::Object(entry)
    };
    json!({
        "interfaces": group(found.interfaces, "Interfaces"),
        "carp": group(found.carp, "CARP"),
        "ipalias": group(found.ipalias, "IP Alias"),
    })
}

impl FieldType for LinkAddressField {
    fn class(&self) -> &'static str {
        r"OPNsense\Interfaces\FieldTypes\LinkAddressField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    /// `$internalIsContainer = false`.
    fn is_container(&self) -> bool {
        false
    }

    fn configure(&mut self, _setter: &str, _data: &OptionData) -> Result<bool, Error> {
        Ok(false)
    }

    /// `setValue()`: an address goes to `ipaddr`, anything else to `if`.
    fn set_value(&self, state: &mut FieldState, value: &str) {
        state.store(value);
        let (set, clear) = if php::is_ip_address(value) {
            ("ipaddr", "if")
        } else {
            ("if", "ipaddr")
        };
        state.assigns.push((set.into(), value.to_string()));
        state.assigns.push((clear.into(), String::new()));
    }

    fn apply_default(&self, state: &mut FieldState, _siblings: &[String]) {
        state.store("");
    }

    /// The known addresses, and `getValue()` from the item's `ipaddr` or `if`.
    fn post_load(
        &mut self,
        state: &mut FieldState,
        ctx: &Context,
        scope: Scope,
    ) -> Result<(), Error> {
        let found = groups(ctx.document);
        self.known = Vec::new();
        for (key, label) in found
            .interfaces
            .into_iter()
            .chain(found.carp)
            .chain(found.ipalias)
        {
            put(&mut self.known, key, label);
        }
        let sibling = |tag: &str| {
            scope
                .siblings
                .iter()
                .find(|(name, _)| name == tag)
                .map(|(_, value)| value.clone())
                .unwrap_or_default()
        };
        let ipaddr = sibling("ipaddr");
        let value = if !php::empty(&ipaddr) {
            ipaddr
        } else {
            sibling("if")
        };
        let value = if !php::empty(&value) {
            value
        } else {
            String::new()
        };
        state.store(&value);
        Ok(())
    }

    fn description(&self, state: &FieldState, _ctx: &Context) -> String {
        self.known
            .iter()
            .find(|(key, _)| *key == state.value)
            .map_or_else(|| state.value.clone(), |(_, label)| label.clone())
    }

    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        let known = self.known.iter().any(|(key, _)| *key == state.value);
        let valid = known || php::is_ip_address(&state.value);
        vec![Validator::Callback {
            messages: if valid {
                Vec::new()
            } else {
                vec![ctx
                    .catalog
                    .gettext("A valid network address is required.")
                    .to_string()]
            },
        }]
    }
}
