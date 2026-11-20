//! What the Interfaces tests share: the guest steps of their recordings, done to the lab.

use crate::lab::Lab;

/// An interface `key` assigned to `device`, described `descr`, as the recordings' guest steps
/// add one on the VM (`$config->interfaces->addChild()`, then `save()`).
pub fn assign(lab: &Lab, key: &str, device: &str, descr: &str) {
    let path = lab.dir.path().join("config.xml");
    let mut config = ferrowall_model::Config::open(&path).unwrap();
    config.lock().unwrap();
    let interfaces = config.document.root.child_mut("interfaces").unwrap();
    let node = interfaces.append_element(key);
    node.append_element("if").set_text(device);
    node.append_element("descr").set_text(descr);
    config.save(&ferrowall_model::Revision::default()).unwrap();
}

/// The items `tag` of the section at `path` (`bridges`, `OPNsense/Interfaces/neighbors`) as
/// stored, each its uuid and its `field`.
pub fn stored(lab: &Lab, path: &str, tag: &str, field: &str) -> Vec<(String, String)> {
    let doc = ferrowall_model::Config::open(&lab.dir.path().join("config.xml"))
        .unwrap()
        .document;
    let section = path
        .split('/')
        .try_fold(&doc.root, |element, name| element.child(name));
    section
        .into_iter()
        .flat_map(|found| found.children_named(tag))
        .map(|item| {
            let value = item.child(field).map(|e| e.text()).unwrap_or_default();
            (item.attr("uuid").unwrap_or_default().to_string(), value)
        })
        .collect()
}
