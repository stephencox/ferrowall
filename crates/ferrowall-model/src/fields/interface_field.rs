//! `FieldTypes/InterfaceField.php`: a configured interface (`lan`, `wan`, `optX`). With
//! `AllowDynamic` also dynamic ones (OpenVPN, WireGuard), with `AddParentDevices` the
//! physical devices under laggs and vlans, and `filters` on the interface's settings.

use serde_json::Value;

use super::base_list_field::{as_choices, labels, natcasesort, Filters, Listed, NOT_IN_LIST};
use super::{setter_text, Context, FieldState, FieldType, Scope};
use crate::validation::Validator;
use crate::{php, Element, Error, OptionData};

#[derive(Debug, Clone, Default)]
pub(super) struct InterfaceField {
    listed: Listed,
    filters: Filters,
    add_parent_devices: bool,
    /// 0 leaves dynamic interfaces out, 1 keeps them, 2 keeps those with an address.
    allow_dynamic: u8,
}

/// An interface as `actionPostLoadingEvent()` holds it: a configured one, or a parent device
/// made up for `AddParentDevices` (`enable`, `descr` and `if` only).
enum Interface<'a> {
    Configured(&'a Element),
    Parent { device: String, enable: String },
}

impl Interface<'_> {
    fn property(&self, name: &str) -> Option<String> {
        match self {
            Interface::Configured(element) => element.child(name).map(Element::text),
            Interface::Parent { device, enable } => match name {
                "enable" => Some(enable.clone()),
                "descr" => Some(format!("[{device}]")),
                "if" => Some(device.clone()),
                _ => None,
            },
        }
    }
}

impl InterfaceField {
    /// `getConfigLaggInterfaces()` merged with `getConfigVLANInterfaces()`: each physical
    /// device and the lagg or vlan devices on it. `array_merge()` lets a vlan entry replace
    /// a lagg entry for the same device, in place.
    fn parent_devices(root: &Element) -> Vec<(String, Vec<String>)> {
        let mut merged: Vec<(String, Vec<String>)> = Vec::new();
        let mut laggs: Vec<(String, Vec<String>)> = Vec::new();
        for lagg in root.child("laggs").into_iter().flat_map(Element::elements) {
            if php::empty_child(lagg, "members") {
                continue;
            }
            let laggif = lagg.child("laggif").map(Element::text).unwrap_or_default();
            for device in lagg
                .child("members")
                .map(Element::text)
                .unwrap_or_default()
                .split(',')
            {
                push_device(&mut laggs, device, &laggif);
            }
        }
        let mut vlans: Vec<(String, Vec<String>)> = Vec::new();
        for vlan in root.child("vlans").into_iter().flat_map(Element::elements) {
            let device = vlan.child("if").map(Element::text).unwrap_or_default();
            let vlanif = vlan.child("vlanif").map(Element::text).unwrap_or_default();
            push_device(&mut vlans, &device, &vlanif);
        }
        for (device, children) in laggs.into_iter().chain(vlans) {
            match merged.iter_mut().find(|(existing, _)| *existing == device) {
                Some(entry) => entry.1 = children,
                None => merged.push((device, children)),
            }
        }
        merged
    }

    fn compute(&self, ctx: &Context) -> Vec<(String, String)> {
        let root = &ctx.document.root;
        let mut interfaces: Vec<(String, Interface)> = Vec::new();
        let mut devices: Vec<(String, String)> = Vec::new();
        for interface in root
            .child("interfaces")
            .into_iter()
            .flat_map(Element::elements)
        {
            let dynamic = !php::empty_child(interface, "internal_dynamic");
            let no_address =
                php::empty_child(interface, "ipaddr") && php::empty_child(interface, "ipaddrv6");
            if dynamic && (self.allow_dynamic == 0 || (self.allow_dynamic == 2 && no_address)) {
                continue;
            }
            interfaces.push((interface.name.clone(), Interface::Configured(interface)));
            if !php::empty_child(interface, "if") {
                devices.push((
                    interface.child("if").map(Element::text).unwrap_or_default(),
                    interface.name.clone(),
                ));
            }
        }
        if self.add_parent_devices {
            for (device, children) in InterfaceField::parent_devices(root) {
                let mut enable = "0".to_string();
                for child in &children {
                    let configured = devices
                        .iter()
                        .find(|(name, _)| name == child)
                        .and_then(|(_, key)| interfaces.iter().find(|(name, _)| name == key));
                    if let Some((_, Interface::Configured(element))) = configured {
                        if !php::empty_child(element, "enable") {
                            enable = element
                                .child("enable")
                                .map(Element::text)
                                .unwrap_or_default();
                        }
                    }
                }
                if !devices
                    .iter()
                    .any(|(name, key)| *name == device && !php::empty(key))
                {
                    let parent = Interface::Parent {
                        device: device.clone(),
                        enable,
                    };
                    match interfaces.iter_mut().find(|(name, _)| *name == device) {
                        Some(entry) => entry.1 = parent,
                        None => interfaces.push((device, parent)),
                    }
                }
            }
        }
        let mut options = labels(
            interfaces
                .iter()
                .filter(|(_, interface)| {
                    self.filters
                        .matches(|name| interface.property(name), Some("0"))
                })
                .map(|(key, interface)| {
                    let descr = interface.property("descr").unwrap_or_default();
                    let label = if php::empty(&descr) {
                        key.to_ascii_uppercase()
                    } else {
                        descr
                    };
                    (key.clone(), label)
                }),
        );
        natcasesort(&mut options);
        options
    }
}

fn push_device(devices: &mut Vec<(String, Vec<String>)>, device: &str, child: &str) {
    match devices.iter_mut().find(|(existing, _)| existing == device) {
        Some(entry) => entry.1.push(child.to_string()),
        None => devices.push((device.to_string(), vec![child.to_string()])),
    }
}

impl FieldType for InterfaceField {
    fn class(&self) -> &'static str {
        r"OPNsense\Base\FieldTypes\InterfaceField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn configure(&mut self, setter: &str, data: &OptionData) -> Result<bool, Error> {
        match setter {
            "filters" => self.filters = Filters::parse(data)?,
            "addparentdevices" => self.add_parent_devices = super::setter_flag(data),
            "allowdynamic" => {
                self.allow_dynamic = match setter_text(data).trim().to_ascii_uppercase().as_str() {
                    "Y" => 1,
                    "S" => 2,
                    _ => 0,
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
        self.listed.options = as_choices(self.compute(ctx));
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
