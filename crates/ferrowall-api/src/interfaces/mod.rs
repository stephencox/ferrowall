//! `controllers/OPNsense/Interfaces/Api`: the devices (VLAN, LAGG, bridge, GIF, GRE,
//! loopback, TAP, VXLAN, wireless), assignments, the overview, settings, neighbors and virtual IPs.

mod assignment;
mod bridge_settings;
mod gif_settings;
mod gre_settings;
mod lagg_settings;
mod loopback_settings;
mod neighbor_settings;
mod overview;
mod settings;
mod tap_settings;
mod vip_settings;
mod vlan_settings;
mod vxlan_settings;
mod wireless_settings;

use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use ferrowall_model::Document;

use crate::base::api_mutable_model_controller_base::{Edit, Failure};
use crate::mvc::router::{Call, Endpoints};

pub fn routes(api: &mut Endpoints) {
    assignment::routes(api);
    vlan_settings::routes(api);
    lagg_settings::routes(api);
    bridge_settings::routes(api);
    gif_settings::routes(api);
    gre_settings::routes(api);
    loopback_settings::routes(api);
    tap_settings::routes(api);
    vxlan_settings::routes(api);
    wireless_settings::routes(api);
    overview::routes(api);
    settings::routes(api);
    neighbor_settings::routes(api);
    vip_settings::routes(api);
}

fn param(call: &Call, at: usize) -> Option<String> {
    call.route.params.get(at).cloned()
}

/// Each configured interface's device with its description, or its key in capitals, as the
/// controllers build `$ifnames` (a later interface on the same device wins).
pub(crate) fn device_names(document: &Document) -> Vec<(String, String)> {
    let mut names: Vec<(String, String)> = Vec::new();
    let interfaces = document.root.child("interfaces");
    for node in interfaces
        .iter()
        .flat_map(|interfaces| interfaces.elements())
    {
        let text = |name: &str| node.child(name).map(|e| e.text()).unwrap_or_default();
        let descr = text("descr");
        let name = if crate::php::empty_text(&descr) {
            node.name.to_ascii_uppercase()
        } else {
            descr
        };
        let device = text("if");
        match names.iter_mut().find(|(found, _)| *found == device) {
            Some(entry) => entry.1 = name,
            None => names.push((device, name)),
        }
    }
    names
}

/// Whether an interface is assigned to `device`.
fn assigned(document: &Document, device: &str) -> bool {
    assigned_as(document, device).is_some()
}

/// The first interface assigned to `device`: its key, and its name in the "in use"
/// messages.
fn assigned_as(document: &Document, device: &str) -> Option<(String, String)> {
    let interfaces = document.root.child("interfaces");
    interfaces
        .iter()
        .flat_map(|interfaces| interfaces.elements())
        .find(|node| node.child("if").map(|e| e.text()).unwrap_or_default() == device)
        .map(|node| {
            // 26.7.10: the interface's description, else its key.
            let descr = node.child("descr").map(|e| e.text()).unwrap_or_default();
            let label = if crate::php::empty_text(&descr) {
                node.name.clone()
            } else {
                descr
            };
            (node.name.clone(), label)
        })
}

/// `file_put_contents($path, "{$line}\n", FILE_APPEND | LOCK_EX)`.
fn append_line(path: &Path, line: &str) -> std::io::Result<()> {
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    file.lock()?;
    file.write_all(format!("{line}\n").as_bytes())
}

/// A stored item's field (`getNodeByReference("<path>.<uuid>.<field>")`), `None` for no
/// such item.
fn stored(edit: &Edit, reference: &str) -> Option<String> {
    edit.model
        .get_node_by_reference(reference)
        .map(|field| field.value().to_string())
}

/// The first `<prefix><N>` from 0 that no item of `path` has as its `field`, as the device
/// controllers' `addItemAction()` loops.
fn first_free(edit: &Edit, path: &str, field: &str, prefix: &str) -> String {
    let taken: Vec<String> = edit
        .model
        .get_node_by_reference(path)
        .into_iter()
        .flat_map(|array| array.items())
        .map(|(_, item)| {
            item.child(field)
                .map(|f| f.value().to_string())
                .unwrap_or_default()
        })
        .collect();
    (0..)
        .map(|at| format!("{prefix}{at}"))
        .find(|name| !taken.contains(name))
        .unwrap_or_default()
}

/// `stashUpdate($device)`: the device appended to `/tmp/<file>`, mode 0750, for the
/// device's configure action.
fn stash(edit: &mut Edit, file: &str, device: &str) -> Result<(), Failure> {
    let (_, _, state, _, _) = edit.parts();
    let path = state.system.tmp_dir().join(file);
    append_line(&path, device)
        .and_then(|()| std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o750)))
        .map_err(|err| Failure::Other(ferrowall_model::Error::Model(err.to_string())))
}
