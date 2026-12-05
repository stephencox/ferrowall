//! `Radvd/FieldTypes/VipLinkLocalField.php`: an entry's RA source address, which must be an
//! IPv6 link-local address (no zone index, no netmask) that a virtual IP on the entry's own
//! interface holds (`Vip::findSubnet($addr, $interface, '6')`).

use super::super::{Context, Field, FieldState, FieldType};
use crate::validation::Validator;
use crate::{php, Element, Error, OptionData};

#[derive(Debug, Clone, Default)]
pub(super) struct VipLinkLocalField;

fn text(element: &Element, tag: &str) -> String {
    element.child(tag).map(Element::text).unwrap_or_default()
}

/// `Vip::findSubnet($reference, $interface, '6') !== ''` over the stored virtual IPs: an
/// IPv6 VIP on `interface` whose subnet is exactly `address`, or a CARP VIP named
/// `<interface>_vip<vhid>`.
fn vip_on_interface(ctx: &Context, address: &str, interface: &str) -> bool {
    let vips = ctx.document.root.child("virtualip");
    vips.into_iter()
        .flat_map(|vips| vips.children_named("vip"))
        .any(|vip| {
            let vip_interface = text(vip, "interface");
            if vip_interface != interface {
                return false;
            }
            let subnet = text(vip, "subnet");
            if !subnet.contains(':') {
                return false;
            }
            if text(vip, "mode") == "carp"
                && address == format!("{vip_interface}_vip{}", text(vip, "vhid"))
            {
                return true;
            }
            address == subnet
        })
}

impl FieldType for VipLinkLocalField {
    fn class(&self) -> &'static str {
        r"OPNsense\Radvd\FieldTypes\VipLinkLocalField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn configure(&mut self, _setter: &str, _data: &OptionData) -> Result<bool, Error> {
        Ok(false)
    }

    fn default_message(&self) -> &'static str {
        "Invalid IPv6 link-local virtual IP."
    }

    fn parent_validators(
        &self,
        state: &FieldState,
        ctx: &Context,
        parent: &Field,
    ) -> Vec<Validator> {
        let address = state.value.as_str();
        if address.is_empty() {
            return vec![Validator::Callback {
                messages: Vec::new(),
            }];
        }
        let valid = !address.contains('%')
            && !address.contains('/')
            && php::filter_ip(address, false, true)
            && php::is_link_local(address);
        let interface = parent
            .child("interface")
            .map(|field| field.value().to_string())
            .unwrap_or_default();
        let message = if !valid {
            Some("Please specify an IPv6 link-local address without a zone index or netmask.")
        } else if !vip_on_interface(ctx, address, &interface) {
            Some("The specified address does not exist as a virtual IP on the selected interface.")
        } else {
            None
        };
        vec![Validator::Callback {
            messages: message
                .map(|message| ctx.catalog.gettext(message).to_string())
                .into_iter()
                .collect(),
        }]
    }
}
