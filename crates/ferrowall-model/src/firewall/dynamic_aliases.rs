//! `models/OPNsense/Firewall/DynamicAliases`: the aliases no one stores, which AliasField
//! lists as static items. PHP collects them in its glob's order (CaptivePortalAliases,
//! InterfaceNetworkAliases, StaticAliases), a later one replacing an earlier one of the same
//! name in its place.

use serde_json::{Map, Value};

use crate::fields::Context;

/// Each dynamic alias by name, its fields as the collectors give them.
pub fn collect(ctx: &Context) -> Vec<(String, Map<String, Value>)> {
    let mut result: Vec<(String, Map<String, Value>)> = Vec::new();
    let mut put = |name: String, content: Map<String, Value>| match result
        .iter_mut()
        .find(|(found, _)| *found == name)
    {
        Some((_, old)) => *old = content,
        None => result.push((name, content)),
    };
    for (name, content) in captive_portal(ctx)
        .into_iter()
        .chain(interface_networks(ctx))
        .chain(statics(ctx))
    {
        put(name, content);
    }
    result
}

fn alias(name: &str, kind: &str, description: String) -> (String, Map<String, Value>) {
    let mut content = Map::new();
    content.insert("enabled".into(), "1".into());
    content.insert("name".into(), name.into());
    content.insert("type".into(), kind.into());
    content.insert("description".into(), description.into());
    content.insert("content".into(), "".into());
    (name.to_string(), content)
}

fn text(value: &Value, name: &str) -> String {
    match value.get(name) {
        Some(Value::String(text)) => text.clone(),
        _ => String::new(),
    }
}

/// `CaptivePortalAliases`: each enabled zone, when the portal is (`isEnabled()`: any zone
/// enabled).
fn captive_portal(ctx: &Context) -> Vec<(String, Map<String, Value>)> {
    let Ok(Some(portal)) = ctx
        .models
        .node_content(r"OPNsense\CaptivePortal\CaptivePortal", ctx)
    else {
        return Vec::new();
    };
    let zones: Vec<&Value> = portal
        .pointer("/zones/zone")
        .and_then(Value::as_object)
        .map(|zones| zones.values().collect())
        .unwrap_or_default();
    if !zones.iter().any(|zone| text(zone, "enabled") == "1") {
        return Vec::new();
    }
    let label = ctx.catalog.gettext("captiveportal");
    zones
        .into_iter()
        .filter(|zone| !crate::php::empty(&text(zone, "enabled")))
        .map(|zone| {
            let name = format!("__captiveportal_zone_{}", text(zone, "zoneid"));
            alias(
                &name,
                "external",
                format!("{} {label}", text(zone, "descr")),
            )
        })
        .collect()
}

/// `InterfaceNetworkAliases`: `__<if>_network` for every interface in the config.
fn interface_networks(ctx: &Context) -> Vec<(String, Map<String, Value>)> {
    let label = ctx.catalog.gettext("net");
    crate::fields::interfaces::config_interfaces(ctx.document)
        .into_iter()
        .map(|(key, interface)| {
            let descr = crate::fields::interfaces::text(interface, "descr");
            let shown = if descr.is_empty() { key } else { &descr };
            alias(
                &format!("__{key}_network"),
                "internal",
                format!("{shown} {label}"),
            )
        })
        .collect()
}

/// `StaticAliases`: the `static_aliases/*.json` files, merged.
fn statics(ctx: &Context) -> Vec<(String, Map<String, Value>)> {
    ctx.models
        .static_aliases()
        .into_iter()
        .filter_map(|(name, content)| match content {
            Value::Object(content) => Some((name, content)),
            _ => None,
        })
        .collect()
}
