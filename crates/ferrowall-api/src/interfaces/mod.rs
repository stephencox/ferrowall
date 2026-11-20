//! `controllers/OPNsense/Interfaces/Api`: the devices (VLAN, LAGG, bridge, GIF, GRE,
//! loopback, VXLAN), assignments, the overview, settings, neighbors and virtual IPs.

mod lagg_settings;
mod vlan_settings;

use std::io::Write;
use std::path::Path;

use ferrowall_model::Document;

use crate::mvc::router::{Call, Endpoints};

pub fn routes(api: &mut Endpoints) {
    vlan_settings::routes(api);
    lagg_settings::routes(api);
}

fn param(call: &Call, at: usize) -> Option<String> {
    call.route.params.get(at).cloned()
}

/// Each configured interface's device with its description, or its key in capitals, as the
/// controllers build `$ifnames` (a later interface on the same device wins).
fn device_names(document: &Document) -> Vec<(String, String)> {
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
    let interfaces = document.root.child("interfaces");
    interfaces
        .iter()
        .flat_map(|interfaces| interfaces.elements())
        .any(|node| node.child("if").map(|e| e.text()).unwrap_or_default() == device)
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
