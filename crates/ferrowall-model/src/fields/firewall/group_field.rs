//! `Firewall/FieldTypes/GroupField.php`: the interface groups, with the three groups the
//! system makes itself listed as static items.

use super::super::FieldType;

#[derive(Debug, Clone, Copy)]
pub(super) struct GroupField;

impl FieldType for GroupField {
    fn class(&self) -> &'static str {
        r"OPNsense\Firewall\FieldTypes\GroupField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(*self)
    }

    fn is_container(&self) -> bool {
        true
    }

    fn is_array(&self) -> bool {
        true
    }

    fn static_children(&self) -> Vec<(String, Vec<(&'static str, String)>)> {
        [
            ("openvpn", "OpenVPN (Group)"),
            ("enc0", "IPsec encapsulation"),
            ("wireguard", "WireGuard (Group)"),
        ]
        .into_iter()
        .map(|(name, descr)| {
            (
                name.to_string(),
                vec![
                    ("sequence", "10".to_string()),
                    ("ifname", name.to_string()),
                    ("descr", descr.to_string()),
                ],
            )
        })
        .collect()
    }
}
