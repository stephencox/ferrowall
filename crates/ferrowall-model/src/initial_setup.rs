//! `models/OPNsense/Core/InitialSetup.php`'s own logic: `init()` fills the wizard from the
//! config as it is, and `performValidation()` adds the wizard's checks across its steps.

use crate::fields::Context;
use crate::validation::Message;
use crate::{Element, Error, Field};

/// `getConfigItem($path, $isBoolean)`: the element's text, several of them joined with `,`,
/// `''` (`'0'` for a boolean) when missing or empty.
pub(crate) fn config_item(doc: &crate::Document, path: &str, boolean: bool) -> String {
    let parts: Vec<&str> = path.split('.').collect();
    let (last, parents) = parts.split_last().unwrap_or((&"", &[]));
    let Some(parent) = parents
        .iter()
        .try_fold(&doc.root, |element, name| element.child(name))
    else {
        return if boolean { "0".into() } else { String::new() };
    };
    let found: Vec<&Element> = parent.children_named(last).collect();
    if found.is_empty() {
        return if boolean { "0".into() } else { String::new() };
    }
    if found.len() > 1 {
        return found
            .iter()
            .map(|element| element.text())
            .collect::<Vec<_>>()
            .join(",");
    }
    let text = found[0].text();
    if boolean && text.is_empty() {
        "0".into()
    } else {
        text
    }
}

fn set(root: &mut Field, path: &str, value: &str) {
    if let Some(field) = root.find_mut(path) {
        field.set_value(value);
    }
}

fn value(root: &Field, path: &str) -> String {
    root.find(path)
        .map(|field| field.value().to_string())
        .unwrap_or_default()
}

/// `init()`.
pub(crate) fn init(root: &mut Field, ctx: &Context) -> Result<(), Error> {
    let doc = ctx.document;
    let item = |path: &str| config_item(doc, path, false);
    let flag = |path: &str| config_item(doc, path, true);
    set(root, "hostname", &item("system.hostname"));
    set(root, "domain", &item("system.domain"));
    set(root, "language", &item("system.language"));
    if value(root, "language").is_empty() {
        set(root, "language", "en_US");
    }
    set(root, "dns_servers", &item("system.dnsserver"));
    set(root, "timezone", &item("system.timezone"));
    if value(root, "timezone").is_empty() {
        set(root, "timezone", "Etc/UTC");
    }
    set(
        root,
        "unbound.enabled",
        &flag("OPNsense.unboundplus.general.enabled"),
    );
    set(
        root,
        "unbound.dnssec",
        &flag("OPNsense.unboundplus.general.dnssec"),
    );
    set(
        root,
        "unbound.dnssecstripped",
        &item("OPNsense.unboundplus.advanced.dnssecstripped"),
    );
    init_wan(root, doc);
    let lan = item("interfaces.lan.ipaddr");
    if !crate::php::empty(&lan) {
        set(
            root,
            "interfaces.lan.ipaddr",
            &format!("{lan}/{}", item("interfaces.lan.subnet")),
        );
    }
    if crate::php::empty(&lan) || crate::php::empty(&item("interfaces.lan.if")) {
        set(root, "interfaces.lan.configure_dhcp", "0");
        set(root, "interfaces.lan.disable", "1");
    }
    init_deployment(root, ctx)
}

/// `init()`'s WAN: its type from the device and address, its settings, and a PPPoE link's
/// credentials.
fn init_wan(root: &mut Field, doc: &crate::Document) {
    let item = |path: &str| config_item(doc, path, false);
    let flag = |path: &str| config_item(doc, path, true);
    let wan_if = item("interfaces.wan.if");
    let ipv4_type = if wan_if.starts_with("pppoe") {
        "pppoe"
    } else if item("interfaces.wan.ipaddr") == "dhcp" {
        "dhcp"
    } else {
        "static"
    };
    set(root, "interfaces.wan.ipv4_type", ipv4_type);
    for name in ["spoofmac", "mtu", "mss", "dhcphostname"] {
        set(
            root,
            &format!("interfaces.wan.{name}"),
            &item(&format!("interfaces.wan.{name}")),
        );
    }
    for name in ["blockpriv", "blockbogons"] {
        set(
            root,
            &format!("interfaces.wan.{name}"),
            &flag(&format!("interfaces.wan.{name}")),
        );
    }
    if ipv4_type == "static" {
        let address = format!(
            "{}/{}",
            item("interfaces.wan.ipaddr"),
            item("interfaces.wan.subnet")
        );
        set(root, "interfaces.wan.ipaddr", &address);
    } else if ipv4_type == "pppoe" {
        let ppps = doc.root.child("ppps");
        for ppp in ppps.into_iter().flat_map(Element::elements) {
            if ppp.child("if").map(Element::text).unwrap_or_default() != wan_if {
                continue;
            }
            let text = |name: &str| ppp.child(name).map(Element::text).unwrap_or_default();
            set(root, "interfaces.wan.pppoe_username", &text("username"));
            let password = text("password");
            if !crate::php::empty(&password) {
                let decoded = crate::php::base64_decode(&password);
                set(
                    root,
                    "interfaces.wan.pppoe_password",
                    &String::from_utf8_lossy(&decoded),
                );
            }
            set(root, "interfaces.wan.pppoe_provider", &text("provider"));
        }
    }
}

/// `init()`'s deployment type: one WAN or several, IPsec's thread setting, and whether
/// Dnsmasq registers DHCP names (its port 53053).
fn init_deployment(root: &mut Field, ctx: &Context) -> Result<(), Error> {
    let doc = ctx.document;
    let item = |path: &str| config_item(doc, path, false);
    let flag = |path: &str| config_item(doc, path, true);
    let single_wan =
        flag("system.pf_disable_force_gw") != "0" || flag("system.disablereplyto") != "0";
    set(
        root,
        "deployment_type.multiwan",
        if single_wan { "0" } else { "1" },
    );
    let tunables = ctx
        .models
        .node_content(r"OPNsense\Core\Tunables", ctx)?
        .unwrap_or_default();
    for (_, tunable) in tunables["item"].as_object().into_iter().flatten() {
        if tunable["tunable"] == "net.isr.maxthreads" && tunable["value"] == "-1" {
            set(root, "deployment_type.maxthreads", "1");
        }
    }
    let registration = if item("dnsmasq.port") == "53053" {
        "1"
    } else {
        "0"
    };
    set(root, "deployment_type.dhcp_dns_registration", registration);
    Ok(())
}

/// `Util::isIPInCIDR($address, $cidr)` for IPv4 and IPv6.
fn in_cidr(address: &str, cidr: &str) -> bool {
    let Some((network, bits)) = cidr.split_once('/') else {
        return false;
    };
    let (Ok(address), Ok(network), Ok(bits)) = (
        address.parse::<std::net::IpAddr>(),
        network.parse::<std::net::IpAddr>(),
        bits.parse::<u32>(),
    ) else {
        return false;
    };
    match (address, network) {
        (std::net::IpAddr::V4(a), std::net::IpAddr::V4(n)) if bits <= 32 => {
            let mask = if bits == 0 {
                0
            } else {
                u32::MAX << (32 - bits)
            };
            (u32::from(a) & mask) == (u32::from(n) & mask)
        }
        (std::net::IpAddr::V6(a), std::net::IpAddr::V6(n)) if bits <= 128 => {
            let mask = if bits == 0 {
                0
            } else {
                u128::MAX << (128 - bits)
            };
            (u128::from(a) & mask) == (u128::from(n) & mask)
        }
        _ => false,
    }
}

/// `count(iterator_to_array(Util::cidrRangeIterator($cidr)))`: the addresses the network
/// spans (none for one that doesn't parse), capped where only the comparison with 50 counts.
pub(crate) fn cidr_size(cidr: &str) -> u128 {
    let Some((network, bits)) = cidr.split_once('/') else {
        return 0;
    };
    let (Ok(network), Ok(bits)) = (network.parse::<std::net::IpAddr>(), bits.parse::<u32>()) else {
        return 0;
    };
    let width = if network.is_ipv4() { 32 } else { 128 };
    if bits > width {
        return 0;
    }
    1u128.checked_shl(width - bits).unwrap_or(u128::MAX)
}

fn message(field: &str, text: &str, ctx: &Context) -> Message {
    Message {
        field: field.into(),
        message: ctx.catalog.gettext(text).into(),
    }
}

/// `performValidation()`'s own checks, after the fields'.
pub(crate) fn validation(root: &Field, ctx: &Context) -> Vec<Message> {
    let mut messages = Vec::new();
    let v = |path: &str| value(root, path);
    let empty = |path: &str| crate::php::empty(&value(root, path));
    if v("password") != v("password_confirm") {
        messages.push(message("password", "The passwords do not match.", ctx));
    }
    match v("interfaces.wan.ipv4_type").as_str() {
        "pppoe" => {
            if empty("interfaces.wan.pppoe_username") {
                messages.push(message(
                    "interfaces.wan.pppoe_username",
                    "A username is required.",
                    ctx,
                ));
            }
            if empty("interfaces.wan.pppoe_password") {
                messages.push(message(
                    "interfaces.wan.pppoe_password",
                    "A password is required.",
                    ctx,
                ));
            }
        }
        // `!empty($this->interfaces->wan->gateway)` asks of the field object, never empty.
        "static" if !in_cidr(&v("interfaces.wan.gateway"), &v("interfaces.wan.ipaddr")) => {
            messages.push(message(
                "interfaces.wan.gateway",
                "Please make sure the gateway address is reachable from the choosen subnet.",
                ctx,
            ));
        }
        _ => {}
    }
    if empty("interfaces.lan.disable") {
        if !empty("interfaces.lan.configure_dhcp") && cidr_size(&v("interfaces.lan.ipaddr")) < 50 {
            messages.push(message(
                "interfaces.lan.configure_dhcp",
                "Automatic DHCP server configuration is only supported for networks larger than /27.",
                ctx,
            ));
        }
        if empty("interfaces.lan.ipaddr") {
            messages.push(message(
                "interfaces.lan.ipaddr",
                "When LAN is enabled, an address needs to be provided.",
                ctx,
            ));
        }
    }
    if !empty("interfaces.lan.disable") && !empty("interfaces.lan.configure_dhcp") {
        messages.push(message(
            "interfaces.lan.configure_dhcp",
            "To configure a DHCP server, the network interface needs to be configured.",
            ctx,
        ));
    }
    if !empty("deployment_type.dhcp_dns_registration")
        && (empty("interfaces.lan.configure_dhcp") || empty("unbound.enabled"))
    {
        messages.push(message(
            "deployment_type.dhcp_dns_registration",
            "This feature requires a configured dhcp server and dns resolver configured.",
            ctx,
        ));
    }
    for interface in ["wan", "lan"] {
        let device = config_item(ctx.document, &format!("interfaces.{interface}.if"), false);
        if crate::php::empty(&device) && empty(&format!("interfaces.{interface}.disable")) {
            messages.push(message(
                &format!("interfaces.{interface}.disable"),
                "Unable to enable this interface as it is not attached to a device, please assign first and run the wizard again.",
                ctx,
            ));
        }
    }
    messages
}

/// SimpleXML's `$parent->$name = $value`: the one such child takes the value, a missing one
/// is added at the end; with several, nothing changes (PHP refuses the assignment).
fn sx_set(parent: &mut Element, name: &str, value: &str) {
    match parent.children_named(name).count() {
        0 => parent.append_element(name).set_text(value),
        1 => {
            if let Some(child) = parent.child_mut(name) {
                child.children.clear();
                child.set_text(value);
            }
        }
        _ => {}
    }
}

/// `unset($parent->$name)`: every such child.
fn sx_unset(parent: &mut Element, name: &str) {
    parent
        .children
        .retain(|node| !matches!(node, crate::Node::Element(child) if child.name == name));
}

/// `$target->a->b`, made where missing, as SimpleXML's assignment makes it.
fn sx_path<'a>(doc: &'a mut crate::Document, path: &str) -> &'a mut Element {
    doc.find_or_create(&path.replace('.', "/"))
}

/// `Util::cidrRangeIterator($cidr)`: the IPv4 network's hosts, without the network and
/// broadcast addresses.
fn hosts(cidr: &str) -> Vec<std::net::Ipv4Addr> {
    let Some((address, bits)) = cidr.split_once('/') else {
        return Vec::new();
    };
    let (Ok(address), Ok(bits)) = (address.parse::<std::net::Ipv4Addr>(), bits.parse::<u32>())
    else {
        return Vec::new();
    };
    if bits > 30 {
        return Vec::new();
    }
    let mask = u32::MAX << (32 - bits);
    let network = u32::from(address) & mask;
    let broadcast = network | !mask;
    (network + 1..broadcast)
        .map(std::net::Ipv4Addr::from)
        .collect()
}

/// A model loaded from the config as it now is, with stand-ins for field types not ported
/// (Dnsmasq and Unbound have some): the wizard only sets fields it knows.
fn model(
    class: &str,
    doc: &crate::Document,
    ctx: &Context,
    models_dir: &std::path::Path,
) -> Result<crate::Model, Error> {
    let models = crate::InstalledModels::with_stand_ins(models_dir);
    let definition = models.definition(class)?;
    let ctx = Context {
        document: doc,
        models: &models,
        ..*ctx
    };
    crate::Model::load(&definition, &ctx)
}

fn serialize(model: &crate::Model, doc: &mut crate::Document, ctx: &Context) -> Result<(), Error> {
    let snapshot = doc.clone();
    let ctx = Context {
        document: &snapshot,
        ..*ctx
    };
    model.serialize_to_config(doc, &ctx, false, true)?;
    Ok(())
}

fn field_value(item: &Field, name: &str) -> String {
    item.child(name)
        .map(|field| field.value().to_string())
        .unwrap_or_default()
}

fn set_child(item: &mut Field, name: &str, value: &str) {
    if let Some(field) = item.child_mut(name) {
        field.set_value(value);
    }
}

/// `updateConfig()`: the wizard's answers written into `doc` (`root_hash`: root's new
/// password hash, made by the caller when the wizard set a password).
pub fn update_config(
    wizard: &Field,
    doc: &mut crate::Document,
    ctx: &Context,
    models_dir: &std::path::Path,
    root_hash: Option<&str>,
) -> Result<(), Error> {
    let v = |path: &str| value(wizard, path);
    let empty = |path: &str| crate::php::empty(&value(wizard, path));
    // flush_general()
    {
        let system = sx_path(doc, "system");
        sx_set(system, "timezone", &v("timezone"));
        sx_unset(system, "dnsserver");
        for server in v("dns_servers").split(',') {
            system.append_element("dnsserver").set_text(server);
        }
        sx_set(system, "dnsallowoverride", &v("dnsallowoverride"));
        sx_set(system, "language", &v("language"));
        sx_set(system, "hostname", &v("hostname"));
        sx_set(system, "domain", &v("domain"));
        sx_set(
            sx_path(doc, "OPNsense.unboundplus.general"),
            "enabled",
            &v("unbound.enabled"),
        );
        sx_set(
            sx_path(doc, "OPNsense.unboundplus.general"),
            "dnssec",
            &v("unbound.dnssec"),
        );
        sx_set(
            sx_path(doc, "OPNsense.unboundplus.advanced"),
            "dnssecstripped",
            &v("unbound.dnssecstripped"),
        );
    }
    flush_wan(wizard, doc, ctx, models_dir)?;
    flush_lan(wizard, doc, ctx, models_dir)?;
    // flush_initial_pass()
    if let Some(hash) = root_hash.filter(|hash| hash.starts_with('$')) {
        let mut users = model(r"OPNsense\Auth\User", &doc.clone(), ctx, models_dir)?;
        if let Some(array) = users.get_node_by_reference_mut("user") {
            let root = array
                .items()
                .find(|(_, user)| field_value(user, "name") == "root")
                .map(|(uuid, _)| uuid.to_string());
            if let Some(uuid) = root {
                if let Some(user) = array.find_mut(&uuid) {
                    set_child(user, "password", hash);
                    serialize(&users, doc, ctx)?;
                }
            }
        }
    }
    // flush_deployment_type()
    let system = sx_path(doc, "system");
    if empty("deployment_type.multiwan") {
        sx_set(system, "pf_disable_force_gw", "1");
        sx_set(system, "disablereplyto", "1");
    } else {
        sx_unset(system, "pf_disable_force_gw");
        sx_unset(system, "disablereplyto");
    }
    if !empty("deployment_type.dhcp_dns_registration") {
        sx_set(sx_path(doc, "dnsmasq"), "port", "53053");
        let mut unbound = model(r"OPNsense\Unbound\Unbound", &doc.clone(), ctx, models_dir)?;
        if let Some(dots) = unbound.get_node_by_reference_mut("dots.dot") {
            let local: Vec<String> = dots
                .items()
                .filter(|(_, dot)| field_value(dot, "server") == "127.0.0.1")
                .map(|(uuid, _)| uuid.to_string())
                .collect();
            for uuid in local {
                dots.del(&uuid);
            }
            let dot = dots.add(None)?;
            for (name, text) in [
                ("enabled", "1"),
                ("type", "forward"),
                ("domain", v("domain").as_str()),
                ("server", "127.0.0.1"),
                ("port", "53053"),
                ("description", "Forward default domain to Dnsmasq DHCP"),
            ] {
                set_child(dot, name, text);
            }
        }
        serialize(&unbound, doc, ctx)?;
    }
    flush_maxthreads(wizard, doc, ctx, models_dir)?;
    // unset_initial_wizard()
    sx_unset(&mut doc.root, "trigger_initial_wizard");
    Ok(())
}

/// `flush_network_wan()`.
fn flush_wan(
    wizard: &Field,
    doc: &mut crate::Document,
    ctx: &Context,
    models_dir: &std::path::Path,
) -> Result<(), Error> {
    let v = |path: &str| value(wizard, path);
    let mut gateways = model(r"OPNsense\Routing\Gateways", &doc.clone(), ctx, models_dir)?;
    let wan_if = config_item(doc, "interfaces.wan.if", false);
    let interfaces = sx_path(doc, "interfaces");
    if interfaces.child("wan").is_none() {
        interfaces.append_element("wan");
    }
    let enabled = crate::php::empty(&v("interfaces.wan.disable"));
    {
        let wan = sx_path(doc, "interfaces.wan");
        sx_set(wan, "enable", if enabled { "1" } else { "0" });
        if !enabled {
            sx_unset(wan, "enable");
            return Ok(());
        }
    }
    if let Some(items) = gateways.get_node_by_reference_mut("gateway_item") {
        let attached: Vec<String> = items
            .items()
            .filter(|(_, gateway)| {
                field_value(gateway, "interface") == "wan"
                    && field_value(gateway, "ipprotocol") == "inet"
            })
            .map(|(uuid, _)| uuid.to_string())
            .collect();
        for uuid in attached {
            items.del(&uuid);
        }
    }
    let ipv4_type = v("interfaces.wan.ipv4_type");
    if ipv4_type == "pppoe" {
        pppoe(wizard, doc, &wan_if);
    }
    let wan = sx_path(doc, "interfaces.wan");
    sx_unset(wan, "dhcphostname");
    if ipv4_type == "pppoe" || ipv4_type == "dhcp" {
        sx_set(wan, "ipaddr", &ipv4_type);
        sx_set(wan, "subnet", "");
        if ipv4_type == "dhcp" {
            sx_set(wan, "dhcphostname", &v("interfaces.wan.dhcphostname"));
        }
    } else {
        let address = v("interfaces.wan.ipaddr");
        let (ip, bits) = address.split_once('/').unwrap_or((&address, ""));
        sx_set(wan, "ipaddr", ip);
        sx_set(wan, "subnet", bits);
        if !crate::php::empty(&v("interfaces.wan.gateway")) {
            // createOrUpdateGateway() for a new gateway.
            if let Some(items) = gateways.get_node_by_reference_mut("gateway_item") {
                let item = items.add(None)?;
                item.set_nodes(&serde_json::json!({
                    "interface": "wan",
                    "gateway": v("interfaces.wan.gateway"),
                    "name": "WAN_GW",
                    "weight": "1",
                    "monitor_disable": "1",
                    "descr": "WAN Gateway",
                    "defaultgw": "1",
                }))?;
            }
        }
    }
    let wan = sx_path(doc, "interfaces.wan");
    for name in ["spoofmac", "mtu", "mss", "blockpriv", "blockbogons"] {
        sx_set(wan, name, &v(&format!("interfaces.wan.{name}")));
    }
    serialize(&gateways, doc, ctx)
}

/// The PPPoE device over the WAN's own (added when the WAN has none yet).
fn pppoe(wizard: &Field, doc: &mut crate::Document, wan_if: &str) {
    if doc.root.child("ppps").is_none() {
        doc.root.append_element("ppps");
    }
    let ppps = doc.root.child_mut("ppps").expect("ppps was just made");
    // "automatically remove any empty <ppp/> tags"
    ppps.children
        .retain(|node| !matches!(node, crate::Node::Element(ppp) if ppp.name == "ppp" && ppp.elements().next().is_none() && ppp.text().is_empty()));
    let mut max_ptpid = 0i64;
    let mut found = None;
    for (at, ppp) in ppps.children_named("ppp").enumerate() {
        let text = |name: &str| ppp.child(name).map(Element::text).unwrap_or_default();
        if text("if") == wan_if {
            found = Some(at);
        }
        max_ptpid = max_ptpid.max(text("ptpid").trim().parse().unwrap_or(0));
    }
    let at = match found {
        Some(at) => at,
        None => {
            let ppp = ppps.append_element("ppp");
            ppp.append_element("ports").set_text(wan_if);
            let ptpid = (max_ptpid + 1).to_string();
            ppp.append_element("ptpid").set_text(&ptpid);
            ppp.append_element("if").set_text(&format!("pppoe{ptpid}"));
            ppps.children_named("ppp").count() - 1
        }
    };
    let device = {
        let ppp = ppps
            .elements_mut()
            .filter(|element| element.name == "ppp")
            .nth(at)
            .expect("the ppp found");
        sx_set(ppp, "type", "pppoe");
        sx_set(
            ppp,
            "username",
            &value(wizard, "interfaces.wan.pppoe_username"),
        );
        let password = base64::Engine::encode(
            &base64::engine::general_purpose::STANDARD,
            value(wizard, "interfaces.wan.pppoe_password"),
        );
        sx_set(ppp, "password", &password);
        ppp.child("if").map(Element::text).unwrap_or_default()
    };
    if found.is_none() {
        sx_set(sx_path(doc, "interfaces.wan"), "if", &device);
    }
}

/// `flush_network_lan()`.
fn flush_lan(
    wizard: &Field,
    doc: &mut crate::Document,
    ctx: &Context,
    models_dir: &std::path::Path,
) -> Result<(), Error> {
    let v = |path: &str| value(wizard, path);
    let interfaces = sx_path(doc, "interfaces");
    if interfaces.child("lan").is_none() {
        interfaces.append_element("lan");
    }
    let enabled = crate::php::empty(&v("interfaces.lan.disable"));
    {
        let lan = sx_path(doc, "interfaces.lan");
        sx_set(lan, "enable", if enabled { "1" } else { "0" });
        sx_set(lan, "blockpriv", "0");
        sx_set(lan, "blockbogons", "0");
    }
    let mut dnsmasq = model(r"OPNsense\Dnsmasq\Dnsmasq", &doc.clone(), ctx, models_dir)?;
    if let Some(ranges) = dnsmasq.get_node_by_reference_mut("dhcp_ranges") {
        let lan_v4: Vec<String> = ranges
            .items()
            .filter(|(_, range)| {
                field_value(range, "interface") == "lan"
                    && field_value(range, "start_addr")
                        .parse::<std::net::Ipv4Addr>()
                        .is_ok()
            })
            .map(|(uuid, _)| uuid.to_string())
            .collect();
        for uuid in lan_v4 {
            ranges.del(&uuid);
        }
    }
    if enabled {
        let address = v("interfaces.lan.ipaddr");
        let (ip, bits) = address.split_once('/').unwrap_or((&address, ""));
        let lan = sx_path(doc, "interfaces.lan");
        sx_set(lan, "ipaddr", ip);
        sx_set(lan, "subnet", bits);
        if !crate::php::empty(&v("interfaces.lan.configure_dhcp")) {
            let available = hosts(&address);
            let listening = dnsmasq
                .get_node_by_reference("interface")
                .map(|field| field.value().to_string())
                .unwrap_or_default();
            if !crate::php::empty(&listening) && !listening.split(',').any(|name| name == "lan") {
                if let Some(field) = dnsmasq.get_node_by_reference_mut("interface") {
                    field.set_value(&format!("{listening},lan"));
                }
            }
            for (name, text) in [("port", "0"), ("enable", "1")] {
                if let Some(field) = dnsmasq.get_node_by_reference_mut(name) {
                    field.set_value(text);
                }
            }
            if let (Some(start), Some(end), Some(ranges)) = (
                available.get(40),
                available
                    .len()
                    .checked_sub(10)
                    .and_then(|at| available.get(at)),
                dnsmasq.get_node_by_reference_mut("dhcp_ranges"),
            ) {
                let range = ranges.add(None)?;
                set_child(range, "interface", "lan");
                set_child(range, "start_addr", &start.to_string());
                set_child(range, "end_addr", &end.to_string());
            }
        }
    } else {
        sx_unset(sx_path(doc, "interfaces.lan"), "enable");
    }
    serialize(&dnsmasq, doc, ctx)?;
    // "forcefully disable isc dhcpd when enabled"
    if let Some(dhcpd) = doc.root.child_mut("dhcpd") {
        for interface in dhcpd.elements_mut() {
            sx_unset(interface, "enable");
        }
    }
    Ok(())
}

/// `net.isr.maxthreads` (the IPsec optimisation) set to -1, or the wizard's -1 removed.
fn flush_maxthreads(
    wizard: &Field,
    doc: &mut crate::Document,
    ctx: &Context,
    models_dir: &std::path::Path,
) -> Result<(), Error> {
    let mut tunables = model(r"OPNsense\Core\Tunables", &doc.clone(), ctx, models_dir)?;
    let Some(items) = tunables.get_node_by_reference_mut("item") else {
        return Ok(());
    };
    let isr = |item: &Field| field_value(item, "tunable") == "net.isr.maxthreads";
    if crate::php::empty(&value(wizard, "deployment_type.maxthreads")) {
        let found = items
            .items()
            .find(|(_, item)| isr(item) && field_value(item, "value") == "-1")
            .map(|(uuid, _)| uuid.to_string());
        if let Some(uuid) = found {
            items.del(&uuid);
            serialize(&tunables, doc, ctx)?;
        }
        return Ok(());
    }
    let found = items
        .items()
        .find(|(_, item)| isr(item))
        .map(|(uuid, _)| uuid.to_string());
    let uuid = match found {
        Some(uuid) => uuid,
        None => {
            let item = items.add(None)?;
            set_child(item, "tunable", "net.isr.maxthreads");
            item.state
                .reference
                .rsplit('.')
                .next()
                .unwrap_or_default()
                .to_string()
        }
    };
    if let Some(item) = items.find_mut(&uuid) {
        set_child(item, "value", "-1");
    }
    serialize(&tunables, doc, ctx)
}
