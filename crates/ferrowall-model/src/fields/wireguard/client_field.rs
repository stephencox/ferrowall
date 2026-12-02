//! `Wireguard/FieldTypes/ClientField.php`: the peers, each with `servers` (volatile) back-
//! filled from the instances whose `peers` list it, in the instances' order.

use super::super::{Context, Field, FieldType};
use crate::wireguard::SERVER;
use crate::Error;

#[derive(Debug, Clone, Default)]
pub(super) struct ClientField;

impl FieldType for ClientField {
    fn class(&self) -> &'static str {
        r"OPNsense\Wireguard\FieldTypes\ClientField"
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

    /// `(new Server())->servers->server->iterateItems()`: each peer's instances, from the
    /// instances' stored `peers` (split on `,` as PHP's `explode()` splits it).
    fn post_load_items(
        &mut self,
        items: &mut Vec<(String, Field)>,
        ctx: &Context,
    ) -> Result<(), Error> {
        let Some(content) = ctx.models.node_content(SERVER, ctx)? else {
            return Ok(());
        };
        let mut peers: Vec<(String, Vec<String>)> = Vec::new();
        if let Some(servers) = content["servers"]["server"].as_object() {
            for (uuid, server) in servers {
                let listed = server["peers"].as_str().unwrap_or_default();
                if listed.is_empty() {
                    continue;
                }
                for peer in listed.split(',') {
                    match peers.iter_mut().find(|(key, _)| key == peer) {
                        Some((_, found)) => found.push(uuid.clone()),
                        None => peers.push((peer.to_string(), vec![uuid.clone()])),
                    }
                }
            }
        }
        for (key, item) in items.iter_mut() {
            if let Some((_, servers)) = peers.iter().find(|(peer, _)| peer == key) {
                if let Some(field) = item.child_mut("servers") {
                    field.set_value(&servers.join(","));
                }
            }
        }
        Ok(())
    }
}
