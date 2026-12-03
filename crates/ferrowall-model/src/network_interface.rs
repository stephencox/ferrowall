//! `models/OPNsense/Interfaces/NetworkInterface.php`: the interface assignments, a model
//! over the legacy `<interfaces>` section.
//!
//! Its items are built from `<interfaces>` when it loads (the virtual ones left out), keyed
//! by the interface's own key. Saving writes descriptions and locks straight back, and adds
//! new items as the next free `optN`; a removed item or a changed device is only recorded in
//! `/tmp/.interfaces.todo`, for `interface apply` and the Assignments controller's
//! reconfigure to carry out.

use std::io::{Read, Seek, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

use crate::fields::interfaces::text;
use crate::fields::Context;
use crate::validation::Message;
use crate::{php, Document, Element, Error, Field};

pub const CLASS: &str = r"OPNsense\Interfaces\NetworkInterface";

/// `$todo_file`.
pub fn todo_file(tmp: &Path) -> PathBuf {
    tmp.join("interfaces.todo")
}

/// `get_if_todo()`: each interface's pending action, nothing when there is no file.
pub fn pending(tmp: &Path) -> Map<String, Value> {
    std::fs::read_to_string(todo_file(tmp))
        .ok()
        .and_then(|text| match serde_json::from_str(&text) {
            Ok(Value::Object(todos)) => Some(todos),
            _ => None,
        })
        .unwrap_or_default()
}

/// `flush_todo()`.
pub fn flush(tmp: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(todo_file(tmp)) {
        Err(err) if err.kind() != std::io::ErrorKind::NotFound => Err(err),
        _ => Ok(()),
    }
}

/// `store_if_todo($id, $payload)`: merged into the interface's entry, under an exclusive
/// lock, the file 0600.
fn store(tmp: &Path, id: &str, payload: &Value) -> Result<(), Error> {
    let path = todo_file(tmp);
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(&path)?;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
    file.lock()?;
    let mut text = String::new();
    file.read_to_string(&mut text)?;
    let mut todos = match serde_json::from_str(&text) {
        Ok(Value::Object(todos)) => todos,
        _ => Map::new(),
    };
    let entry = todos
        .entry(id.to_string())
        .or_insert_with(|| Value::Object(Map::new()));
    if !entry.is_object() {
        *entry = Value::Object(Map::new());
    }
    if let (Some(entry), Some(payload)) = (entry.as_object_mut(), payload.as_object()) {
        for (key, value) in payload {
            entry.insert(key.clone(), value.clone());
        }
    }
    file.set_len(0)?;
    file.rewind()?;
    let encoded = serde_json::to_string(&todos).map_err(|err| Error::Model(err.to_string()))?;
    file.write_all(encoded.as_bytes())?;
    Ok(())
}

/// `iterate_assignments()`: every interface that isn't virtual.
fn assignments(document: &Document) -> Vec<(String, &Element)> {
    document
        .root
        .child("interfaces")
        .into_iter()
        .flat_map(Element::elements)
        .filter(|node| php::empty(&text(node, "virtual")))
        .map(|node| (node.name.clone(), node))
        .collect()
}

/// `__construct()` (26.7.10): an item per assignment (none for one pending delete), its data
/// the todo's `pending` settings when it has them, else the legacy interface's own, mapped
/// in by `fromLegacy()`.
pub(crate) fn init(root: &mut Field, ctx: &Context) -> Result<(), Error> {
    let todos = pending(ctx.system.php_tmp_dir());
    let Some(array) = root.child_mut("interface") else {
        return Ok(());
    };
    for (key, node) in assignments(ctx.document) {
        let todo = todos.get(&key);
        let action = todo
            .and_then(|todo| todo.get("pending_action"))
            .map(php_string)
            .unwrap_or_default();
        if action == "delete" {
            continue;
        }
        let mut data: Map<String, Value> = match todo.and_then(|todo| todo.get("pending")) {
            Some(Value::Object(pending)) if !pending.is_empty() => pending.clone(),
            _ => Map::new(),
        };
        if data.is_empty() {
            // "just copy all legacy formatted data in, we're only mapping what we need"
            for child in node.elements() {
                data.insert(child.name.clone(), json!(child.text()));
            }
        }
        let item = array.add(Some(&key))?;
        item.set_nodes(&json!({ "identifier": key, "pending_action": action }))?;
        from_legacy(item, &mut data)?;
    }
    Ok(())
}

/// `Util::isIpv4Address()` / `isIpv6Address()`.
fn is_ipv4(text: &str) -> bool {
    text.parse::<std::net::Ipv4Addr>().is_ok()
}

fn is_ipv6(text: &str) -> bool {
    text.parse::<std::net::Ipv6Addr>().is_ok()
}

/// The prefix and interface ids, kept as numbers in the legacy section and as hex here.
const HEX_IDS: [&str; 4] = [
    "dhcp6-prefix-id",
    "dhcp6_ifid",
    "track6-prefix-id",
    "track6_ifid",
];

/// `NetworkInterfaceContainerField::fromLegacy($data)`: each field from the legacy key of its
/// name (a boolean as set or not), the address types and addresses from `ipaddr`/`subnet` and
/// `ipaddrv6`/`subnetv6`, the inverted DNS request flag, the ids in hex, and the media with
/// its option (only both together).
fn from_legacy(item: &mut Field, data: &mut Map<String, Value>) -> Result<(), Error> {
    let keys: Vec<String> = item.items().map(|(key, _)| key.to_string()).collect();
    for key in &keys {
        let boolean = item
            .child(key)
            .is_some_and(|child| child.class() == r"OPNsense\Base\FieldTypes\BooleanField");
        if boolean {
            let set = !php::empty(&data.get(key).map(php_string).unwrap_or_default());
            set_field(item, key, if set { "1" } else { "0" });
        } else if key == "ipaddr" || key == "ipaddrv6" {
            // only made to exist here, read below
            let present = data.get(key).map(php_string).unwrap_or_default();
            data.insert(
                key.clone(),
                json!(if php::empty(&present) {
                    String::new()
                } else {
                    present
                }),
            );
        } else if let Some(value) = data.get(key).filter(|value| !value.is_null()) {
            set_field(item, key, &php_string(value));
        }
    }
    let get = |name: &str| data.get(name).map(php_string).unwrap_or_default();
    let (ipaddr, ipaddrv6) = (get("ipaddr"), get("ipaddrv6"));
    set_field(
        item,
        "type4",
        if is_ipv4(&ipaddr) {
            "staticv4"
        } else {
            &ipaddr
        },
    );
    set_field(
        item,
        "type6",
        if is_ipv6(&ipaddrv6) {
            "staticv6"
        } else {
            &ipaddrv6
        },
    );
    if is_ipv4(&ipaddr) {
        set_field(item, "ipaddr", &format!("{ipaddr}/{}", get("subnet")));
    }
    if is_ipv6(&ipaddrv6) {
        set_field(item, "ipaddrv6", &format!("{ipaddrv6}/{}", get("subnetv6")));
    }
    let request_dns = if php::empty(&get("dhcp6_norequest_dns")) {
        "1"
    } else {
        "0"
    };
    set_field(item, "dhcp6_request_dns", request_dns);
    for id in HEX_IDS {
        if data
            .get(id)
            .is_some_and(|value| !value.is_null() && !php_string(value).is_empty())
        {
            set_field(item, id, &format!("0x{:x}", php::intval(&get(id))));
        }
    }
    if !php::empty(&get("media")) && !php::empty(&get("mediaopt")) {
        set_field(
            item,
            "media",
            &format!("{}\t{}", get("media"), get("mediaopt")),
        );
    }
    Ok(())
}

/// `$this->$key = $value`, with what the field's `setValue()` gives its siblings (the
/// device's icon and option group).
fn set_field(item: &mut Field, key: &str, value: &str) {
    if item.child(key).is_some() {
        let _ = item.set_nodes(&json!({ key: value }));
    }
}

fn php_string(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        Value::Bool(true) => "1".into(),
        Value::Bool(false) => String::new(),
        other => other.to_string(),
    }
}

/// The fields `toLegacy()` maps itself, left out of its plain copy.
const SKIPPED: [&str; 14] = [
    "type6",
    "type4",
    "ipaddr",
    "ipaddrv6",
    "identifier",
    "pending_action",
    "icon",
    "optgroup",
    "dhcp6_request_dns",
    "dhcp6-prefix-id",
    "dhcp6_ifid",
    "track6-prefix-id",
    "track6_ifid",
    "media",
];

/// The legacy keys left out when empty (a boolean unset, `disablevlanhwfilter` at `0`).
const LEGACY_BOOLS: [&str; 18] = [
    "blockbogons",
    "blockpriv",
    "dhcp6-ia-pd-send-hint",
    "dhcp6-information-only",
    "dhcp6_norequest_dns",
    "dhcp6_rapid_commit",
    "dhcp6prefixonly",
    "dhcpd6track6allowoverride",
    "dhcphonourmtu",
    "disablechecksumoffloading",
    "disablelargereceiveoffloading",
    "disablesegmentationoffloading",
    "disablevlanhwfilter",
    "enable",
    "gateway_interface",
    "hw_settings_overwrite",
    "lock",
    "promisc",
];

/// `NetworkInterfaceContainerField::toLegacy($sanitize)`: the item as legacy keys, in the
/// order PHP builds them. Sanitized, keys the address types don't use go, as do empty
/// values (but `descr` and `spoofmac`) and unset booleans.
pub fn to_legacy(item: &Field, sanitize: bool) -> Map<String, Value> {
    let value = |key: &str| {
        item.child(key)
            .map(|field| field.value().to_string())
            .unwrap_or_default()
    };
    let mut result = Map::new();
    let (type4, type6) = (value("type4"), value("type6"));
    let halves = |address: String| -> (String, String) {
        match address.split_once('/') {
            Some((host, bits)) => (host.to_string(), bits.to_string()),
            None => (address, String::new()),
        }
    };
    if type4 == "staticv4" {
        let (host, bits) = halves(value("ipaddr"));
        result.insert("ipaddr".into(), json!(host));
        result.insert("subnet".into(), json!(bits));
    } else {
        result.insert("ipaddr".into(), json!(type4));
    }
    if type6 == "staticv6" {
        let (host, bits) = halves(value("ipaddrv6"));
        result.insert("ipaddrv6".into(), json!(host));
        result.insert("subnetv6".into(), json!(bits));
    } else {
        result.insert("ipaddrv6".into(), json!(type6));
    }
    // "standard copy->paste"
    for (key, field) in item.items() {
        if !SKIPPED.contains(&key) {
            result.insert(key.to_string(), json!(field.value()));
        }
    }
    let request_dns = if php::empty(&value("dhcp6_request_dns")) {
        "1"
    } else {
        "0"
    };
    result.insert("dhcp6_norequest_dns".into(), json!(request_dns));
    for id in HEX_IDS {
        // `isSet()`: a stored value; `intval($value, 16)`.
        let hex = value(id);
        if !hex.is_empty() {
            let number = hex_id(&hex);
            result.insert(id.into(), json!(number));
        }
    }
    let media = value("media");
    if !php::empty(&media) {
        let (kind, option) = media.split_once('\t').unwrap_or((&media, ""));
        result.insert("media".into(), json!(kind));
        result.insert("mediaopt".into(), json!(option));
    }
    if sanitize {
        if type6 != "dhcp6" {
            result.shift_remove("dhcp6-ia-pd-len");
            result.shift_remove("dhcp6_norequest_dns");
        }
        if type6 != "idassoc6" && type6 != "track6" {
            result.shift_remove("track6-interface");
        }
        result.retain(|key, value| {
            !(value.as_str() == Some("") && key != "descr" && key != "spoofmac")
        });
        for key in LEGACY_BOOLS {
            if result
                .get(key)
                .is_some_and(|value| php::empty(&php_string(value)))
            {
                result.shift_remove(key);
            }
        }
    }
    result
}

/// PHP's `$a != $b` of a stored text and a mapped value: as numbers when both are numeric.
fn differs(stored: &str, value: &Value) -> bool {
    let value = php_string(value);
    match (stored.trim().parse::<f64>(), value.trim().parse::<f64>()) {
        (Ok(a), Ok(b)) if php::is_numeric(stored) && php::is_numeric(&value) => a != b,
        _ => stored != value,
    }
}

/// `serializeToConfig()` (26.7.10): each interface's description and lock written back; one
/// whose mapped settings differ from what is stored left in the todo with them (`pending`,
/// `relink` when its device changed, else `update`), one removed left to be deleted; a new
/// one added as the next free `optN` with its device and description only, the rest
/// pending, its key now that identifier.
pub(crate) fn serialize_to_config(
    root: &Field,
    document: &mut Document,
    ctx: &Context,
) -> Result<(), Error> {
    let items: Vec<(String, &Field)> = root
        .child("interface")
        .into_iter()
        .flat_map(Field::items)
        .map(|(key, item)| (key.to_string(), item))
        .collect();
    let tmp = ctx.system.php_tmp_dir();
    let value = |item: &Field, tag: &str| {
        item.child(tag)
            .map(|field| field.value().to_string())
            .unwrap_or_default()
    };
    let mut existing = Vec::new();
    let keys: Vec<String> = assignments(document)
        .into_iter()
        .map(|(key, _)| key)
        .collect();
    let interfaces = document.find_or_create("interfaces");
    for key in keys {
        let Some((_, item)) = items.iter().find(|(found, _)| *found == key) else {
            store(tmp, &key, &json!({ "pending_action": "delete" }))?;
            continue;
        };
        let node = interfaces
            .child_mut(&key)
            .expect("an assignment is an interface");
        // "proactively save the fields that have no direct influence on operation"
        set_child(node, "descr", &value(item, "descr"));
        set_child(node, "lock", &value(item, "lock"));
        // "compare config on an unsanitized copy to figure out actual changes"
        let changed = to_legacy(item, false).iter().any(|(prop, mapped)| {
            let stored = node.child(prop).map(Element::text);
            let current = match stored {
                Some(text) => text,
                None if [
                    "dhcp6-ia-pd-len",
                    "dhcp6_norequest_dns",
                    "disablevlanhwfilter",
                ]
                .contains(&prop.as_str()) =>
                {
                    "0".into()
                }
                None if item.child(prop).is_some_and(|field| {
                    field.class() == r"OPNsense\Base\FieldTypes\BooleanField"
                }) =>
                {
                    "0".into()
                }
                None => String::new(),
            };
            differs(&current, mapped)
        });
        if changed {
            let action = if text(node, "if") != value(item, "if") {
                "relink"
            } else {
                "update"
            };
            store(
                tmp,
                &key,
                &json!({ "pending_action": action, "pending": Value::Object(to_legacy(item, true)) }),
            )?;
        }
        existing.push(key);
    }
    let mut next = 1;
    while existing.contains(&format!("opt{next}")) {
        next += 1;
    }
    for (key, item) in &items {
        if interfaces.child(key).is_some() {
            continue;
        }
        let identifier = format!("opt{next}");
        // "register anchor with description, the rest of the data is stored in pending"
        let node = interfaces.append_element(&identifier);
        node.append_element("if").set_text(&value(item, "if"));
        node.append_element("descr").set_text(&value(item, "descr"));
        next += 1;
        store(
            tmp,
            &identifier,
            &json!({ "pending": Value::Object(to_legacy(item, true)), "pending_action": "update" }),
        )?;
    }
    Ok(())
}

/// `$node->$name = $value`: the first such child set, or one added.
fn set_child(node: &mut Element, name: &str, value: &str) {
    match node.child_mut(name) {
        Some(child) => child.set_text(value),
        None => node.append_element(name).set_text(value),
    }
}

/// `intval($hex, 16)`: the leading hex digits after an optional `0x`, 0 for none.
fn hex_id(hex: &str) -> i64 {
    let digits = hex
        .strip_prefix("0x")
        .or_else(|| hex.strip_prefix("0X"))
        .unwrap_or(hex);
    i64::from_str_radix(
        &digits
            .chars()
            .take_while(char::is_ascii_hexdigit)
            .collect::<String>(),
        16,
    )
    .unwrap_or(0)
}

/// The `<tag>` items of the config's `<name>` section.
fn section<'a>(document: &'a Document, name: &str, tag: &'a str) -> Vec<&'a Element> {
    document
        .root
        .child(name)
        .into_iter()
        .flat_map(|found| found.children_named(tag))
        .collect()
}

/// What the checks read from the box: the bridges' members, the gateways, the media types
/// each device offers, the assignable devices and the PPP devices' types.
struct Facts {
    bridges: Vec<Vec<String>>,
    gateways: Vec<crate::routing::Record>,
    media_opts: Map<String, Value>,
    devices: Map<String, Value>,
    ppp_types: Vec<(String, String)>,
}

impl Facts {
    fn read(ctx: &Context) -> Facts {
        let configd = |action: &str| -> Map<String, Value> {
            ctx.backend
                .configd_run(action)
                .ok()
                .and_then(|answer| serde_json::from_str(&answer).ok())
                .unwrap_or_default()
        };
        Facts {
            bridges: section(ctx.document, "bridges", "bridged")
                .into_iter()
                .map(|bridge| {
                    text(bridge, "members")
                        .split(',')
                        .map(str::to_string)
                        .collect()
                })
                .collect(),
            gateways: crate::routing::get_gateways(ctx),
            media_opts: configd("interface list media-opts"),
            devices: configd("interface list assign-opts"),
            ppp_types: section(ctx.document, "ppps", "ppp")
                .into_iter()
                .filter(|ppp| !text(ppp, "if").is_empty())
                .map(|ppp| (text(ppp, "if"), text(ppp, "type")))
                .collect(),
        }
    }

    /// `Gateways::getInterfaceName()`.
    fn gateway_interface(&self, name: &str) -> Option<String> {
        self.gateways
            .iter()
            .find(|gateway| {
                gateway.get("name").map(php_string).as_deref() == Some(name)
                    && !php::empty(&gateway.get("interface").map(php_string).unwrap_or_default())
            })
            .and_then(|gateway| gateway.get("interface").map(php_string))
    }

    /// DeviceField::isConfigurable() / canSpoofmac(): true unless the device says otherwise.
    fn allows(&self, device: &str, what: &str) -> bool {
        self.devices
            .get(device)
            .and_then(|entry| entry.get(what))
            .is_none_or(|allowed| !php::empty(&php_string(allowed)) && allowed != &json!(false))
    }

    fn ppp_type(&self, device: &str) -> String {
        self.ppp_types
            .iter()
            .find(|(found, _)| found == device)
            .map(|(_, kind)| kind.clone())
            .unwrap_or_default()
    }
}

/// `performValidation()` (26.7.10), for each changed interface (each one, validating fully):
/// a bridge can't be a member of itself; a static type needs its address, and its gateway
/// must be the interface's own; a point-to-point device takes only its own type (PPPoEv6 a
/// PPPoE one); a DHCPv6 prefix id within the delegated length; tracking needs its parent;
/// the media type one the device offers; a MAC address and an address type only where the
/// device allows them.
pub(crate) fn validation(root: &Field, ctx: &Context, full: bool) -> Vec<Message> {
    let facts = Facts::read(ctx);
    let mut messages = Vec::new();
    for (key, item) in root.child("interface").into_iter().flat_map(Field::items) {
        if full || item.is_changed() {
            for (field, message) in check(&facts, ctx, key, item) {
                messages.push(Message {
                    field: format!("{}.{field}", item.state.reference),
                    message,
                });
            }
        }
    }
    messages
}

/// An interface's address checks: the static addresses and gateways, the point-to-point
/// and DHCPv6 types, tracking's parent.
fn addresses(facts: &Facts, ctx: &Context, key: &str, item: &Field) -> Vec<(&'static str, String)> {
    let t = |message: &str| ctx.catalog.gettext(message).to_string();
    let value = |tag: &str| {
        item.child(tag)
            .map(|field| field.value().to_string())
            .unwrap_or_default()
    };
    let device = value("if");
    let mut found = Vec::new();
    let (type4, type6) = (value("type4"), value("type6"));
    let own_gateway = |field: &'static str, found: &mut Vec<(&'static str, String)>| {
        let gateway = value(field);
        if !php::empty(&gateway) && facts.gateway_interface(&gateway).as_deref() != Some(key) {
            found.push((field, t("This gateway belongs to a different interface.")));
        }
    };
    if type4 == "staticv4" {
        if php::empty(&value("ipaddr")) {
            found.push((
                "ipaddr",
                t("An address is required when configuring static mode"),
            ));
        }
        own_gateway("gateway", &mut found);
    }
    let ppp_type = facts.ppp_type(&device);
    if !php::empty(&ppp_type) && !(type4.is_empty() || type4 == ppp_type) {
        found.push((
            "type4",
            php::sprintf(
                &t("This device only supports \"%s\" as its type."),
                &[&ppp_type],
            ),
        ));
    } else if php::empty(&ppp_type) && ["ppp", "pppoe", "pptp", "l2tp"].contains(&type4.as_str()) {
        found.push((
            "type4",
            t("A point-to-point type only works with a matching device."),
        ));
    }
    if ppp_type != "pppoe" && type6 == "pppoev6" {
        found.push(("type6", t("PPPoEv6 only works with a PPPoE device.")));
    }
    let pd_length = value("dhcp6-ia-pd-len");
    if type6 == "dhcp6" && php::is_numeric(&pd_length) {
        let length = php::intval(&pd_length);
        let id = hex_id(&value("dhcp6-prefix-id"));
        let in_range = length >= 0 && (length >= 63 || id < (1_i64 << length));
        if id < 0 || !in_range {
            found.push((
                "dhcp6-prefix-id",
                t("You specified an IPv6 prefix ID that is out of range."),
            ));
        }
    } else if type6 == "idassoc6" || type6 == "track6" {
        if php::empty(&value("track6-interface")) {
            found.push((
                "track6-interface",
                t("A parent interface is required for this type."),
            ));
        }
    } else if type6 == "staticv6" {
        if php::empty(&value("ipaddrv6")) {
            found.push((
                "ipaddrv6",
                t("An address is required when configuring static mode"),
            ));
        }
        own_gateway("gatewayv6", &mut found);
    }
    found
}

/// One interface's messages, by field.
fn check(facts: &Facts, ctx: &Context, key: &str, item: &Field) -> Vec<(&'static str, String)> {
    let t = |message: &str| ctx.catalog.gettext(message).to_string();
    let value = |tag: &str| {
        item.child(tag)
            .map(|field| field.value().to_string())
            .unwrap_or_default()
    };
    let mut found = Vec::new();
    let device = value("if");
    if device.starts_with("bridge") && device.as_bytes().get(6).is_some_and(u8::is_ascii_digit) {
        for members in &facts.bridges {
            if members.iter().any(|member| member == key) {
                found.push((
                    "if",
                    php::sprintf(
                        &t("You cannot set device %s to interface %s because it cannot be a member of itself."),
                        &[&device, key],
                    ),
                ));
            }
        }
    }
    found.extend(addresses(facts, ctx, key, item));
    let (type4, type6) = (value("type4"), value("type6"));
    let media = value("media");
    let offered = |entry: &Value| {
        entry["ifs"].as_array().is_some_and(|ifs| {
            ifs.iter()
                .any(|found| found.as_str() == Some(device.as_str()))
        })
    };
    if !php::empty(&media) && !facts.media_opts.get(&media).is_some_and(offered) {
        let available: Vec<&str> = facts
            .media_opts
            .iter()
            .filter(|(_, entry)| offered(entry))
            .map(|(name, _)| name.as_str())
            .collect();
        found.push((
            "media",
            php::sprintf(
                &t("Selected media type not valid for this interface (available: %s)."),
                &[&available.join(",")],
            ),
        ));
    }
    if !php::empty(&value("spoofmac")) && !facts.allows(&device, "spoofmac") {
        found.push((
            "spoofmac",
            t("Cannot assign a MAC address to this type of interface."),
        ));
    }
    if !facts.allows(&device, "configurable") {
        for (field, set) in [("type4", &type4), ("type6", &type6)] {
            if !set.is_empty() {
                found.push((
                    field,
                    t("Cannot assign an IP configuration type to a tunnel interface."),
                ));
            }
        }
    }
    found
}
