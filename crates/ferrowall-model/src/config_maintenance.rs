//! `library/OPNsense/Core/ConfigMaintenance.php`: the config's sections as System:
//! Configuration: Defaults lists them (each installed model at its mount, the legacy
//! sections, and any other container with a version), and a section reset: a model's
//! defaults written over it, or the section removed.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::fields::Context;
use crate::{Document, Element, Error, InstalledModels, Model};

/// The legacy sections (`$legacyPaths`), with their untranslated descriptions.
pub const LEGACY_PATHS: [(&str, &str); 5] = [
    ("dhcpd", "Services: ISC DHCPv4 [legacy]"),
    ("dhcpdv6", "Services: ISC DHCPv6 [legacy]"),
    ("filter.rule", "Firewall: Rules [legacy]"),
    ("nat.outbound.rule", "Firewall: NAT: Outbound [legacy]"),
    ("openvpn", "VPN: OpenVPN [legacy]"),
];

/// An installed model as `getMap()` lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mapped {
    pub description: String,
    pub class: String,
}

/// A section as `traverseConfig()` yields it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    /// The untranslated description.
    pub description: String,
    pub installed: bool,
    pub id: String,
}

pub struct ConfigMaintenance {
    models_dir: PathBuf,
    map: BTreeMap<String, Mapped>,
}

/// A PHP file's class and the class it extends, resolved against its namespace and `use`
/// lines.
fn parent_class(source: &str) -> Option<String> {
    let mut namespace = String::new();
    let mut uses: Vec<(String, String)> = Vec::new();
    for line in source.lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix("namespace ") {
            namespace = rest.trim_end_matches(';').trim().to_string();
        } else if let Some(rest) = line.strip_prefix("use ") {
            let rest = rest.trim_end_matches(';').trim();
            let (path, alias) = match rest.split_once(" as ") {
                Some((path, alias)) => (path.trim(), alias.trim().to_string()),
                None => (rest, rest.rsplit('\\').next().unwrap_or(rest).to_string()),
            };
            uses.push((alias, path.trim_start_matches('\\').to_string()));
        } else {
            let declaration = line
                .strip_prefix("abstract ")
                .or_else(|| line.strip_prefix("final "))
                .unwrap_or(line);
            let Some(rest) = declaration.strip_prefix("class ") else {
                continue;
            };
            let parent = rest.split_once(" extends ")?.1.split_whitespace().next()?;
            if let Some(full) = parent.strip_prefix('\\') {
                return Some(full.to_string());
            }
            let (first, tail) = parent
                .split_once('\\')
                .map_or((parent, ""), |(a, b)| (a, b));
            if let Some((_, path)) = uses.iter().find(|(alias, _)| alias == first) {
                return Some(if tail.is_empty() {
                    path.clone()
                } else {
                    format!("{path}\\{tail}")
                });
            }
            return Some(if namespace.is_empty() {
                parent.to_string()
            } else {
                format!("{namespace}\\{parent}")
            });
        }
    }
    None
}

fn files(dir: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            files(&path, found);
        } else {
            found.push(path);
        }
    }
}

impl ConfigMaintenance {
    /// `loadModels()`: each model whose class (`<path>.php` beside `<path>.xml`) extends
    /// BaseModel itself, by its mount (`/a/b+` as `a.b`); volatile models have none.
    pub fn load(models_dir: &Path) -> ConfigMaintenance {
        // Unsorted, as PHP's RecursiveDirectoryIterator reads it: where two models share a
        // mount, the last one in the directory's own order wins, as in PHP.
        let mut found = Vec::new();
        files(models_dir, &mut found);
        let mut map = BTreeMap::new();
        for php in found
            .iter()
            .filter(|path| path.extension().is_some_and(|ext| ext == "php"))
        {
            let xml = php.with_extension("xml");
            let (Ok(source), Ok(definition)) =
                (std::fs::read_to_string(php), std::fs::read_to_string(&xml))
            else {
                continue;
            };
            if parent_class(&source).as_deref() != Some(r"OPNsense\Base\BaseModel") {
                continue;
            }
            let Ok(model) = Document::parse(&definition) else {
                continue;
            };
            let text = |name: &str| {
                model
                    .root
                    .child(name)
                    .map(Element::text)
                    .unwrap_or_default()
            };
            let mount = text("mount");
            if !mount.starts_with('/') {
                continue;
            }
            let key = mount
                .trim_end_matches('+')
                .trim_start_matches('/')
                .replace('/', ".");
            let class = php
                .strip_prefix(models_dir)
                .unwrap_or(php)
                .with_extension("")
                .to_string_lossy()
                .replace('/', "\\");
            map.insert(
                key,
                Mapped {
                    description: text("description").trim().to_string(),
                    class,
                },
            );
        }
        ConfigMaintenance {
            models_dir: models_dir.to_path_buf(),
            map,
        }
    }

    /// `getMap()`.
    pub fn map(&self) -> &BTreeMap<String, Mapped> {
        &self.map
    }

    /// `traverseConfig()`: depth first, each element with children or a version; a model's
    /// mount, a legacy section or a versioned container is a section (once), any other is
    /// looked into.
    pub fn traverse(&self, doc: &Document) -> Vec<Section> {
        let mut found = Vec::new();
        let mut seen = Vec::new();
        self.traverse_under(&doc.root, "", &mut seen, &mut found);
        found
    }

    fn traverse_under(
        &self,
        node: &Element,
        path: &str,
        seen: &mut Vec<String>,
        found: &mut Vec<Section>,
    ) {
        for element in node.elements() {
            let version = element
                .attr("version")
                .filter(|version| !crate::php::empty(version));
            if element.elements().next().is_none() && version.is_none() {
                continue;
            }
            let this = if path.is_empty() {
                element.name.clone()
            } else {
                format!("{path}.{}", element.name)
            };
            if seen.contains(&this) {
                continue;
            }
            let legacy = LEGACY_PATHS.iter().find(|(id, _)| *id == this);
            if let Some(mapped) = self.map.get(&this) {
                seen.push(this.clone());
                found.push(Section {
                    description: mapped.description.clone(),
                    installed: true,
                    id: this,
                });
            } else if let Some((_, description)) = legacy {
                seen.push(this.clone());
                found.push(Section {
                    description: (*description).to_string(),
                    installed: true,
                    id: this,
                });
            } else if version.is_some() {
                seen.push(this.clone());
                let own = element.attr("description").unwrap_or_default();
                let description = if crate::php::empty(own) {
                    let last = this.rsplit('.').next().unwrap_or(&this);
                    let mut chars = last.chars();
                    chars
                        .next()
                        .map(|first| first.to_uppercase().chain(chars).collect())
                        .unwrap_or_default()
                } else {
                    own.to_string()
                };
                found.push(Section {
                    description,
                    installed: false,
                    id: this,
                });
            } else {
                self.traverse_under(element, &this, seen, found);
            }
        }
    }

    /// `delItem($item)`: every versioned or legacy element at the path removed.
    pub fn del_item(doc: &mut Document, item: &str) -> bool {
        del_under(&mut doc.root, "", item)
    }

    /// `resetAction()` for one section: an installed model's defaults serialized over its
    /// mount, else the section removed.
    pub fn reset(&self, doc: &mut Document, id: &str, ctx: &Context) -> Result<(), Error> {
        let Some(mapped) = self.map.get(id) else {
            Self::del_item(doc, id);
            return Ok(());
        };
        let models = InstalledModels::with_stand_ins(&self.models_dir);
        let definition = models.definition(&mapped.class)?;
        // `Default()` on the model as loaded: the fields at their defaults, the stored
        // version kept.
        let current = Context {
            models: &models,
            ..*ctx
        };
        let stored = Model::load(&definition, &current)?
            .stored_version()
            .map(str::to_string);
        let empty = Document::parse("<opnsense/>")?;
        let defaults = Context {
            document: &empty,
            models: &models,
            ..*ctx
        };
        let mut model = Model::load(&definition, &defaults)?;
        model.set_stored_version(stored);
        model.serialize_to_config(doc, &defaults, false, true)?;
        Ok(())
    }
}

fn del_under(node: &mut Element, path: &str, item: &str) -> bool {
    let mut deleted = false;
    let mut index = 0;
    while index < node.children.len() {
        let crate::Node::Element(element) = &mut node.children[index] else {
            index += 1;
            continue;
        };
        let version = element
            .attr("version")
            .is_some_and(|version| !crate::php::empty(version));
        if element.elements().next().is_none() && !version {
            index += 1;
            continue;
        }
        let this = if path.is_empty() {
            element.name.clone()
        } else {
            format!("{path}.{}", element.name)
        };
        let legacy = LEGACY_PATHS.iter().any(|(id, _)| *id == this);
        if version || legacy {
            if this == item {
                node.children.remove(index);
                deleted = true;
                continue;
            }
        } else {
            del_under(element, &this, item);
        }
        index += 1;
    }
    deleted
}

#[cfg(test)]
mod tests {
    use super::parent_class;

    #[test]
    fn a_class_parent_resolves_through_use_and_namespace() {
        let source = "namespace OPNsense\\Auth;\nuse OPNsense\\Base\\BaseModel;\nclass Group extends BaseModel";
        assert_eq!(
            parent_class(source).as_deref(),
            Some("OPNsense\\Base\\BaseModel")
        );
        assert_eq!(
            parent_class("namespace A\\B;\nclass C extends D").as_deref(),
            Some("A\\B\\D")
        );
        assert_eq!(
            parent_class("class C extends \\OPNsense\\Base\\BaseModel").as_deref(),
            Some("OPNsense\\Base\\BaseModel")
        );
    }
}
