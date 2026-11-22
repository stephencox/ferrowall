//! `www/firewall_nat_out_edit.php`: an outbound NAT rule. The GET is the rule (`?id=`), a copy
//! placed after it (`?dup=`) or a new one, as the page fills its form (the source split into
//! address and bits, the destination as `address_to_pconfig()` reads it, the family guessed
//! from the addresses), with the page's choices and the rule's stamps. The POST is the page's
//! checks in its order, then the rule built as the page builds it, `Category::sync()` (each
//! category a legacy rule names made, each automatic one none names dropped), and the NAT
//! marked dirty.

use ferrowall_model::filter_inc::{
    is_alias, is_ipaddroralias, is_port, is_portoralias, is_portrange, is_specialnet, list_aliases,
    protocols, specialnets, wkports,
};
use ferrowall_model::interfaces_inc::{config_section, legacy_config_get_enabled_interfaces};
use ferrowall_model::{sprintf, Document, Error, Model};
use serde_json::{json, Map, Value};

use super::firewall_nat_out::{outbound_rules, put_outbound_rules};
use super::firewall_schedule::list_of;
use super::firewall_scrub::{field, list_key, saved_dirty};
use super::legacy::{Page, Saved, Visit};
use super::legacy_util::{
    do_input_validation, empty, gen_subnet, is_ipaddr, is_ipaddrv4, is_ipaddrv6,
    make_config_revision_entry, subnet_family, text,
};

pub const PAGE: Page = Page {
    name: "firewall_nat_out_edit.php",
    get,
    post,
    prefetch: &[],
    reads: false,
};

/// `is_numericint()` of a posted text: digits only, at least one.
fn is_numericint(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

/// The fields the GET copies from the rule, in the page's order.
const COPIED: [&str; 20] = [
    "protocol",
    "sourceport",
    "dstport",
    "natport",
    "target",
    "targetip",
    "targetip_subnet",
    "poolopts",
    "poolopts_sourcehashkey",
    "interface",
    "descr",
    "nonat",
    "log",
    "disabled",
    "staticnatport",
    "nosync",
    "ipprotocol",
    "tag",
    "tagged",
    "category",
];

/// The fields the GET sets to null when the rule has none.
const INITIALISED: [&str; 20] = [
    "protocol",
    "sourceport",
    "dstport",
    "natport",
    "target",
    "targetip",
    "targetip_subnet",
    "poolopts",
    "poolopts_sourcehashkey",
    "interface",
    "descr",
    "nonat",
    "tag",
    "tagged",
    "disabled",
    "staticnatport",
    "nosync",
    "source",
    "source_subnet",
    "ipprotocol",
];

/// `long2ip(ip2long())` arithmetic for the proxy ARP ranges.
fn v4(address: &str) -> Option<u32> {
    address.parse::<std::net::Ipv4Addr>().ok().map(u32::from)
}

/// `formTranslateAddresses()`: each enabled interface's address, each virtual IP (a proxy
/// ARP range as its subnet and every address in it), and the host aliases.
fn translate_addresses(
    ctx: &ferrowall_model::Context,
    doc: &Document,
    catalog: &ferrowall_model::gettext::Catalog,
) -> Vec<(String, String)> {
    // `$retval[$key] = $label`: an insertion-ordered map, a key set again keeping its place.
    let mut addresses: Map<String, Value> = Map::new();
    let mut put = |key: String, label: String| {
        addresses.insert(key, Value::String(label));
    };
    for (name, iface) in legacy_config_get_enabled_interfaces(doc) {
        if iface
            .get("virtual")
            .is_some_and(|value| !empty(Some(value)))
        {
            continue;
        }
        let descr = if empty(iface.get("descr")) {
            name.clone()
        } else {
            field(&iface, "descr")
        };
        put(
            format!("{name}ip"),
            format!("{descr} {}", catalog.gettext("address")),
        );
    }
    for vip in list_of(config_section(doc, "virtualip").get("vip")) {
        if !empty(vip.get("noexpand")) {
            continue;
        }
        let (subnet, bits, descr) = (
            field(&vip, "subnet"),
            field(&vip, "subnet_bits"),
            field(&vip, "descr"),
        );
        if field(&vip, "mode") == "proxyarp" {
            let prefix: u32 = bits.parse().unwrap_or(32).min(32);
            let mask = u32::MAX.checked_shl(32 - prefix).unwrap_or(0);
            let start = v4(&subnet).map_or(0, |address| address & mask);
            let end = start | !mask;
            put(
                format!("{subnet}/{bits}"),
                crate::php::htmlspecialchars(&format!("Subnet: {subnet}/{bits} ({descr})")),
            );
            for address in start..=end {
                let shown = std::net::Ipv4Addr::from(address).to_string();
                put(
                    shown.clone(),
                    crate::php::htmlspecialchars(&format!("{shown} ({descr})")),
                );
            }
        } else {
            put(
                subnet.clone(),
                crate::php::htmlspecialchars(&format!("{subnet} ({descr})")),
            );
        }
    }
    for (name, kind) in list_aliases(ctx, "network") {
        if kind == "host" {
            put(name.clone(), name);
        }
    }
    addresses
        .into_iter()
        .map(|(key, label)| (key, crate::php::string(&label)))
        .collect()
}

/// The Category model's names, in its order (`iterateCategories()`).
fn category_names(ctx: &ferrowall_model::Context) -> Vec<String> {
    let content = ctx
        .models
        .node_content(r"OPNsense\Firewall\Category", ctx)
        .ok()
        .flatten()
        .unwrap_or_default();
    content
        .pointer("/categories/category")
        .and_then(Value::as_object)
        .into_iter()
        .flat_map(|items| items.values())
        .map(|item| field(item, "name"))
        .collect()
}

fn pairs(list: Vec<(String, String)>) -> Vec<Value> {
    list.into_iter()
        .map(|(key, label)| json!([key, label]))
        .collect()
}

/// `address_to_pconfig()` for the destination: its address and bits (a host's bits from
/// its family), and whether it is inverted; the bits stay as they were for any or a network.
fn destination(side: &Value, pconfig: &mut Map<String, Value>) {
    if side.get("any").is_some() {
        pconfig.insert("destination".into(), json!("any"));
    } else if side.get("network").is_some() {
        pconfig.insert("destination".into(), side["network"].clone());
    } else if side.get("address").is_some() {
        let address = field(side, "address");
        match address.split_once('/') {
            Some((address, bits)) => {
                pconfig.insert("destination".into(), json!(address));
                pconfig.insert("destination_subnet".into(), json!(bits));
            }
            None => {
                let bits = if is_ipaddrv6(&address) { 128 } else { 32 };
                pconfig.insert("destination".into(), json!(address));
                pconfig.insert("destination_subnet".into(), json!(bits));
            }
        }
    }
    pconfig.insert(
        "destination_not".into(),
        json!(i32::from(side.get("not").is_some())),
    );
}

fn stamp(visit: &Visit, rule: Option<&Value>, key: &str) -> Value {
    let zone = crate::php::config_timezone(visit.doc);
    match rule
        .and_then(|rule| rule.get(key))
        .filter(|stamp| stamp.is_object())
    {
        Some(found) => json!({
            "time": crate::php::date_format(
                visit.catalog.gettext("n/j/y H:i:s"),
                crate::php::number(found.get("time")) as i64,
                &zone,
            ),
            "username": field(found, "username"),
        }),
        None => Value::Null,
    }
}

/// The page's `$pconfig` for a rule (or a new one): its defaults, the copied fields, the
/// source split and the destination read, the family guessed, the categories as a list.
fn pconfig_of(rule: Option<&Value>) -> Map<String, Value> {
    let mut pconfig = Map::new();
    pconfig.insert("source".into(), json!("any"));
    pconfig.insert("source_subnet".into(), json!(24));
    pconfig.insert("destination".into(), json!("any"));
    pconfig.insert("destination_subnet".into(), json!(24));
    pconfig.insert("interface".into(), json!("wan"));
    if let Some(rule) = rule {
        for name in COPIED {
            if let Some(value) = rule.get(name).filter(|value| !value.is_null()) {
                pconfig.insert(name.into(), value.clone());
            }
        }
        let source = rule.get("source").cloned().unwrap_or(Value::Null);
        let network = field(&source, "network");
        match network.split_once('/') {
            Some((address, bits)) => {
                pconfig.insert("source".into(), json!(address));
                pconfig.insert("source_subnet".into(), json!(bits));
            }
            None => {
                pconfig.insert(
                    "source".into(),
                    source.get("network").cloned().unwrap_or(Value::Null),
                );
            }
        }
        pconfig.insert("source_not".into(), json!(!empty(source.get("not"))));
        if !ferrowall_model::is_numeric(&crate::php::string(&pconfig["source_subnet"])) {
            pconfig.insert("source_subnet".into(), json!(32));
        }
        destination(
            rule.get("destination").unwrap_or(&Value::Null),
            &mut pconfig,
        );
    }
    for name in INITIALISED {
        pconfig.entry(name).or_insert(Value::Null);
    }
    let shown = |pconfig: &Map<String, Value>, key: &str| {
        pconfig.get(key).map(crate::php::string).unwrap_or_default()
    };
    if empty(pconfig.get("ipprotocol")) {
        let family = if format!(
            "{}{}{}",
            shown(&pconfig, "source"),
            shown(&pconfig, "destination"),
            shown(&pconfig, "targetip")
        )
        .contains(':')
        {
            "inet6"
        } else {
            "inet"
        };
        pconfig.insert("ipprotocol".into(), json!(family));
    }
    if empty(pconfig.get("targetip")) {
        let target = pconfig.get("target").cloned().unwrap_or(Value::Null);
        pconfig.insert("targetip".into(), target);
    }
    let category = if empty(pconfig.get("category")) {
        Vec::new()
    } else {
        shown(&pconfig, "category")
            .split(',')
            .map(String::from)
            .collect()
    };
    pconfig.insert("category".into(), json!(category));
    pconfig
}

/// The page's choices, as its selects and its token field list them.
fn choices(visit: &Visit) -> Value {
    let doc = &*visit.doc;
    let catalog = visit.catalog;
    crate::base::api_mutable_model_controller_base::with_context(visit.state, doc, catalog, |ctx| {
        let names = |kind: &str| -> Vec<String> {
            list_aliases(ctx, kind)
                .into_iter()
                .map(|(name, _)| name)
                .collect()
        };
        let interfaces: Vec<Value> = legacy_config_get_enabled_interfaces(doc)
            .iter()
            .filter(|(name, _)| name.as_str() != "lo0")
            .map(|(name, iface)| json!([name, field(iface, "descr")]))
            .collect();
        json!({
            "interfaces": interfaces,
            "protocols": protocols(ctx.system),
            "network_aliases": names("network"),
            "networks": pairs(specialnets(doc, catalog, true)),
            "port_aliases": names("port"),
            "wkports": pairs(wkports()),
            "targets": pairs(translate_addresses(ctx, doc, catalog)),
            "categories": category_names(ctx),
        })
    })
}

fn get(visit: &Visit) -> Result<Value, Error> {
    let rules = outbound_rules(visit.doc);
    let query = |key: &str| list_key(&text(&visit.query, key), rules.len());
    let (id, after, from) = match (query("dup"), query("id")) {
        (Some(dup), _) => (None, Some(dup), Some(dup)),
        (None, Some(id)) => (Some(id), None, Some(id)),
        (None, None) => (None, None, None),
    };
    let pconfig = pconfig_of(from.map(|at| &rules[at]));
    let rule = id.map(|at| &rules[at]);
    Ok(json!({
        "id": id,
        "after": after,
        "pconfig": pconfig,
        "created": stamp(visit, rule, "created"),
        "updated": stamp(visit, rule, "updated"),
        "choices": choices(visit),
    }))
}

/// The page's checks, in its order.
fn validate(visit: &Visit, post: &Value) -> Vec<String> {
    let catalog = visit.catalog;
    let gettext = |msgid| catalog.gettext(msgid).to_string();
    let mut errors = Vec::new();
    do_input_validation(
        post,
        &[
            ("interface", "Interface"),
            ("protocol", "Protocol"),
            ("source", "Source"),
            ("destination", "Destination"),
        ],
        catalog,
        &mut errors,
    );
    let value = |key: &str| text(post, key);
    let protocol = value("protocol");
    crate::base::api_mutable_model_controller_base::with_context(
        visit.state,
        visit.doc,
        catalog,
        |ctx| {
            let doc = ctx.document;
            if ["any", "tcp", "udp", "tcp/udp"].contains(&protocol.as_str()) {
                for (key, message) in [
                ("sourceport", "You must supply either a valid port or port alias for the source port entry."),
                ("dstport", "You must supply either a valid port or port alias for the destination port entry."),
            ] {
                if !empty(post.get(key)) && !is_portrange(ctx.system, &value(key)) && !is_portoralias(ctx, &value(key)) {
                    errors.push(gettext(message));
                }
            }
                let natport = value("natport");
                if !empty(post.get("natport"))
                    && !(is_port(ctx.system, &natport) || is_portrange(ctx.system, &natport))
                    && empty(post.get("nonat"))
                {
                    errors.push(gettext(
                        "You must supply a valid port for the NAT port entry.",
                    ));
                }
            }
            let (source, target) = (value("source"), value("targetip"));
            if !is_specialnet(doc, &source) && !is_ipaddroralias(ctx, &source) {
                errors.push(sprintf(
                    &gettext("%s is not a valid source IP address or alias."),
                    &[&source],
                ));
            }
            if !empty(post.get("source_subnet")) && !is_numericint(&value("source_subnet")) {
                errors.push(gettext("A valid source bit count must be specified."));
            }
            if source == "any" && !empty(post.get("source_not")) {
                errors.push(gettext("Negating source address of \"any\" is invalid."));
            }
            let destination = value("destination");
            if !is_specialnet(doc, &destination) && !is_ipaddroralias(ctx, &destination) {
                errors.push(gettext("A valid destination must be specified."));
            }
            if !empty(post.get("destination_subnet"))
                && !is_numericint(&value("destination_subnet"))
            {
                errors.push(gettext("A valid destination bit count must be specified."));
            }
            if destination == "any" && !empty(post.get("destination_not")) {
                errors.push(gettext(
                    "Negating destination address of \"any\" is invalid.",
                ));
            }
            if !empty(post.get("targetip"))
                && !is_ipaddr(&target)
                && subnet_family(&target).is_none()
                && !is_specialnet(doc, &target)
                && !is_alias(ctx, &target)
                && empty(post.get("nonat"))
            {
                errors.push(gettext("A valid target IP address must be specified."));
            }
            let poolopts = value("poolopts");
            if !empty(post.get("targetip"))
                && is_alias(ctx, &target)
                && !empty(post.get("poolopts"))
                && !poolopts.starts_with("round-robin")
            {
                errors.push(gettext(
                    "Only Round Robin pool options may be chosen when selecting an alias.",
                ));
            }
        },
    );
    errors.extend(pool_and_family_errors(visit, post));
    errors
}

/// The page's pool key and address family checks, after the address ones.
fn pool_and_family_errors(visit: &Visit, post: &Value) -> Vec<String> {
    let gettext = |msgid| visit.catalog.gettext(msgid).to_string();
    let value = |key: &str| text(post, key);
    let mut errors = Vec::new();
    let key = value("poolopts_sourcehashkey");
    if !empty(post.get("poolopts_sourcehashkey")) {
        if empty(post.get("poolopts")) || value("poolopts") != "source-hash" {
            errors.push(gettext(
                "Source Hash Key is only valid for Source Hash type",
            ));
        }
        // `ctype_xdigit(substr($key, 2, 32))`: false for an empty text.
        let digits: String = key.chars().skip(2).take(32).collect();
        if !key.starts_with("0x")
            || digits.is_empty()
            || !digits.bytes().all(|byte| byte.is_ascii_hexdigit())
        {
            errors.push(gettext(
                "Source Hash Key must be 0x followed by 32 hexadecimal digits",
            ));
        }
    }
    let family = value("ipprotocol");
    for key in ["source", "destination", "targetip"] {
        let address = value(key);
        if is_ipaddrv6(&address) && family != "inet6" {
            errors.push(sprintf(
                &gettext("%s is not a valid IPv4 address."),
                &[&address],
            ));
        }
        if is_ipaddrv4(&address) && family != "inet" {
            errors.push(sprintf(
                &gettext("%s is not a valid IPv6 address."),
                &[&address],
            ));
        }
    }
    errors
}

/// `gen_subnet()`/`gen_subnetv6()` as the save calls them: nothing for bits that aren't a
/// number.
fn network_of(address: &str, bits: &str) -> String {
    if !ferrowall_model::is_numeric(bits) {
        return String::new();
    }
    let bits = bits
        .trim()
        .parse::<f64>()
        .map_or(0, |bits| bits.max(0.0) as u32);
    gen_subnet(address, bits)
}

/// The rule as the page builds `$natent`, in its order.
/// The translation target (none, an other subnet, or a known address) and, for the
/// protocols with ports, the ports and static port, then the protocol, as the page sets them.
fn target_and_ports(visit: &Visit, post: &Value, rule: &mut Map<String, Value>) {
    let value = |key: &str| text(post, key);
    let posted = |key: &str| post.get(key).cloned().unwrap_or(Value::Null);
    let target = value("targetip");
    let known = crate::base::api_mutable_model_controller_base::with_context(
        visit.state,
        visit.doc,
        visit.catalog,
        |ctx| {
            translate_addresses(ctx, visit.doc, visit.catalog)
                .iter()
                .any(|(key, _)| *key == target)
        },
    );
    if empty(post.get("targetip")) {
        rule.insert("target".into(), posted("targetip"));
        rule.insert("targetip_subnet".into(), json!(0));
    } else if !known {
        rule.insert("target".into(), json!("other-subnet"));
        rule.insert("targetip".into(), json!(crate::php::trim(&target)));
        rule.insert("targetip_subnet".into(), posted("targetip_subnet"));
    } else {
        rule.insert("target".into(), json!(target));
    }
    let protocol = value("protocol");
    if ["any", "tcp", "udp", "tcp/udp"].contains(&protocol.as_str()) {
        if post
            .get("staticnatport")
            .is_some_and(|value| !value.is_null())
            && empty(post.get("nonat"))
        {
            rule.insert("staticnatport".into(), json!(true));
        }
        rule.insert(
            "sourceport".into(),
            json!(crate::php::trim(&value("sourceport"))),
        );
        if !empty(post.get("natport")) && empty(post.get("nonat")) {
            rule.insert("natport".into(), json!(crate::php::trim(&value("natport"))));
        }
        if !empty(post.get("dstport")) {
            rule.insert("dstport".into(), json!(crate::php::trim(&value("dstport"))));
        }
    } else {
        rule.insert("sourceport".into(), json!(""));
    }
    if !empty(post.get("protocol")) && protocol != "any" {
        rule.insert("protocol".into(), json!(protocol));
    }
}

fn build(visit: &Visit, post: &Value, rules: &[Value], id: Option<usize>) -> Map<String, Value> {
    let value = |key: &str| text(post, key);
    let posted = |key: &str| post.get(key).cloned().unwrap_or(Value::Null);
    let mut rule = Map::new();
    rule.insert("source".into(), json!({}));
    rule.insert("destination".into(), json!({}));
    rule.insert("descr".into(), posted("descr"));
    let categories: Vec<String> = match post.get("category") {
        Some(Value::Array(items)) => items.iter().map(crate::php::string).collect(),
        _ => Vec::new(),
    };
    rule.insert(
        "category".into(),
        if empty(post.get("category")) {
            Value::Null
        } else {
            json!(categories.join(","))
        },
    );
    for key in [
        "interface",
        "tag",
        "tagged",
        "poolopts",
        "poolopts_sourcehashkey",
        "ipprotocol",
    ] {
        rule.insert(key.into(), posted(key));
    }
    if let Some(created) = id
        .and_then(|id| rules[id].get("created"))
        .filter(|created| created.is_object())
    {
        rule.insert("created".into(), created.clone());
    }
    target_and_ports(visit, post, &mut rule);
    let (source, destination) = (value("source"), value("destination"));
    let (aliased_source, aliased_destination) =
        crate::base::api_mutable_model_controller_base::with_context(
            visit.state,
            visit.doc,
            visit.catalog,
            |ctx| {
                (
                    is_alias(ctx, &source) || is_specialnet(ctx.document, &source),
                    is_alias(ctx, &destination) || is_specialnet(ctx.document, &destination),
                )
            },
        );
    let source_network = if source == "any" || source == "(self)" {
        source.clone()
    } else if aliased_source {
        crate::php::trim(&source).to_string()
    } else {
        format!(
            "{}/{}",
            network_of(crate::php::trim(&source), &value("source_subnet")),
            value("source_subnet")
        )
    };
    let mut source_side = Map::new();
    source_side.insert("network".into(), json!(source_network));
    let mut destination_side = Map::new();
    if destination == "any" {
        destination_side.insert("any".into(), json!(true));
    } else if aliased_destination {
        destination_side.insert("network".into(), json!(crate::php::trim(&destination)));
    } else {
        let bits = value("destination_subnet");
        destination_side.insert(
            "address".into(),
            json!(format!(
                "{}/{bits}",
                network_of(crate::php::trim(&destination), &bits)
            )),
        );
    }
    for (key, flag) in [("disabled", "disabled"), ("nonat", "nonat"), ("log", "log")] {
        if !empty(post.get(key)) {
            rule.insert(flag.into(), json!(true));
        }
    }
    if value("nosync") == "yes" {
        rule.insert("nosync".into(), json!(true));
    }
    if post
        .get("destination_not")
        .is_some_and(|value| !value.is_null())
        && destination != "any"
    {
        destination_side.insert("not".into(), json!(true));
    }
    if post.get("source_not").is_some_and(|value| !value.is_null()) && source != "any" {
        source_side.insert("not".into(), json!(true));
    }
    rule.insert("source".into(), Value::Object(source_side));
    rule.insert("destination".into(), Value::Object(destination_side));
    rule.insert("updated".into(), make_config_revision_entry(visit));
    rule
}

/// `Category::sync()`: each category a legacy rule names (filter, port forward and outbound
/// rules) added as automatic when the model lacks it, each automatic one no rule names
/// dropped; the model written when it changed.
pub(super) fn category_sync(visit: &mut Visit) -> Result<(), Error> {
    let view = visit.doc.clone();
    let mut used: Vec<String> = Vec::new();
    for path in [
        &["filter", "rule"][..],
        &["nat", "rule"],
        &["nat", "outbound", "rule"],
    ] {
        let mut section = config_section(&view, path[0]);
        for key in &path[1..path.len() - 1] {
            section = section.get(*key).cloned().unwrap_or(Value::Null);
        }
        for rule in list_of(section.get(path[path.len() - 1])) {
            if empty(rule.get("category")) {
                continue;
            }
            for name in field(&rule, "category").split(',') {
                if !used.iter().any(|known| known == name) {
                    used.push(name.to_string());
                }
            }
        }
    }
    let (state, catalog) = (visit.state, visit.catalog);
    let doc = &mut *visit.doc;
    crate::base::api_mutable_model_controller_base::with_context(state, &view, catalog, |ctx| {
        let definition = ferrowall_model::ModelDefinition::load(
            &state.app_dir.join("models"),
            r"OPNsense\Firewall\Category",
        )?;
        let mut model = Model::load(&definition, ctx)?;
        let items = model
            .get_node_by_reference_mut("categories.category")
            .ok_or_else(|| Error::Model("no categories.category".into()))?;
        let mut changed = false;
        let found: Vec<(String, String, bool)> = items
            .items()
            .map(|(key, item)| {
                let value = |name: &str| {
                    item.child(name)
                        .map(|child| child.value().to_string())
                        .unwrap_or_default()
                };
                (
                    key.to_string(),
                    value("name"),
                    !crate::php::empty_text(&value("auto")),
                )
            })
            .collect();
        for (key, name, auto) in found {
            let at = used.iter().position(|known| *known == name);
            if auto && at.is_none() {
                items.del(&key);
                changed = true;
            } else if let Some(at) = at {
                used.remove(at);
            }
        }
        for name in &used {
            let added = items.add(None)?;
            for (child, value) in [("name", name.as_str()), ("auto", "1")] {
                if let Some(field) = added.child_mut(child) {
                    field.set_value(value);
                }
            }
            changed = true;
        }
        if changed {
            model.serialize_to_config(doc, ctx, false, false)?;
        }
        Ok(())
    })
}

fn post(visit: &mut Visit, post: &Value) -> Saved {
    let errors = validate(visit, post);
    if !errors.is_empty() {
        return Saved::Invalid(errors);
    }
    let mut rules = outbound_rules(visit.doc);
    let id = list_key(&text(post, "id"), rules.len());
    let after = list_key(&text(post, "after"), rules.len());
    let mut rule = build(visit, post, &rules, id);
    match id {
        Some(id) => rules[id] = Value::Object(rule),
        None => {
            rule.insert("created".into(), make_config_revision_entry(visit));
            let at = after.map_or(rules.len(), |after| after + 1);
            rules.insert(at, Value::Object(rule));
        }
    }
    put_outbound_rules(visit.doc, rules);
    if let Err(err) = category_sync(visit) {
        return Saved::Invalid(vec![err.to_string()]);
    }
    saved_dirty(visit, "/firewall_nat_out.php", "natconf")
}
