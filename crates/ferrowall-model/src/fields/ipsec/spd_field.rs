//! `IPsec/FieldTypes/SPDField.php`: the manual SPD entries, with the legacy phase 2 entries'
//! `spd` networks as static items (`spd_<ikeid>_<phase 2 position>_<network position>`) for
//! each phase 2 whose phase 1 exists. Every item's `origin` is `legacy` for those, `spd` for
//! the stored ones, set after loading.

use super::super::{Context, Field, FieldType};
use crate::{php, Element, Error};

#[derive(Debug, Clone, Default)]
pub(super) struct SPDField {
    statics: Vec<(String, Vec<(&'static str, String)>)>,
}

fn text(element: &Element, tag: &str) -> String {
    element.child(tag).map(Element::text).unwrap_or_default()
}

/// `getStaticChildren()` over the config's `<ipsec>`.
fn legacy_spds(ctx: &Context) -> Vec<(String, Vec<(&'static str, String)>)> {
    let mut result = Vec::new();
    let Some(ipsec) = ctx.document.root.child("ipsec") else {
        return result;
    };
    let phase1s: Vec<String> = ipsec
        .children_named("phase1")
        .map(|phase1| text(phase1, "ikeid"))
        .filter(|ikeid| !php::empty(ikeid))
        .collect();
    for (position, phase2) in ipsec.children_named("phase2").enumerate() {
        let (ikeid, spd) = (text(phase2, "ikeid"), text(phase2, "spd"));
        if php::empty(&spd) || !phase1s.contains(&ikeid) {
            continue;
        }
        let reqid = match text(phase2, "reqid") {
            reqid if php::empty(&reqid) => "0".to_string(),
            reqid => reqid,
        };
        for (index, network) in spd.split(',').enumerate() {
            result.push((
                format!("spd_{ikeid}_{}_{index}", position + 1),
                vec![
                    ("enabled", "1".to_string()),
                    ("reqid", reqid.clone()),
                    ("source", network.to_string()),
                    ("description", text(phase2, "descr")),
                ],
            ));
        }
    }
    result
}

impl FieldType for SPDField {
    fn class(&self) -> &'static str {
        r"OPNsense\IPsec\FieldTypes\SPDField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn is_container(&self) -> bool {
        true
    }

    fn is_array(&self) -> bool {
        true
    }

    fn post_load_items(
        &mut self,
        _items: &mut Vec<(String, Field)>,
        ctx: &Context,
    ) -> Result<(), Error> {
        self.statics = legacy_spds(ctx);
        Ok(())
    }

    fn static_children(&self) -> Vec<(String, Vec<(&'static str, String)>)> {
        self.statics.clone()
    }

    fn after_static_children(&self, items: &mut [(String, Field)]) {
        super::set_origins(items, "spd", "legacy", "spd");
    }
}
