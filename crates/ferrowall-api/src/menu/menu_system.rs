//! `Base/Menu/MenuSystem.php`: the installed modules' `Menu.xml` merged into one tree, then
//! the `Menu.php` collectors run over the config.

use std::path::{Path, PathBuf};

use ferrowall_model::gettext::Catalog;
use ferrowall_model::syslog::{self, Facility, Severity};
use ferrowall_model::Document;

use super::menu_item::{Entry, MenuItem};
use super::{core, firewall, interfaces};

#[derive(Debug, Clone)]
pub struct MenuSystem {
    root: MenuItem,
    /// The `Menu.php` collectors found but not ported, as `<Vendor>\<Module>\Menu\Menu`.
    pub skipped: Vec<String>,
}

impl MenuSystem {
    /// The menu of the MVC tree at `app_dir`, for the config `doc`. `www_dir` is the legacy
    /// pages' directory (`/usr/local/www`), which the Firewall collector looks in; `user` the
    /// session's user (`$_SESSION['Username']`, none for an API key), whose favourites the
    /// Core collector adds.
    pub fn load(app_dir: &Path, www_dir: &Path, doc: &Document, user: &str) -> MenuSystem {
        let mut root = MenuItem::new("root", 0);
        let modules = menu_modules(&app_dir.join("models"));
        for (_, _, dir) in &modules {
            let Ok(text) = std::fs::read_to_string(dir.join("Menu.xml")) else {
                continue;
            };
            match Document::parse_keeping_blanks(&text) {
                Ok(menu) if menu.root.name == "menu" => {
                    for node in menu.root.elements() {
                        root.add_xml_node(node);
                    }
                }
                // MenuSystem::persist() logs a broken file and goes on without it.
                _ => syslog::log(
                    Facility::Local4,
                    Severity::Error,
                    "ferrowall",
                    &format!("Menu xml {} not valid", dir.join("Menu.xml").display()),
                ),
            }
        }
        let mut skipped = Vec::new();
        for (vendor, module, dir) in &modules {
            if !dir.join("Menu.php").is_file() {
                continue;
            }
            match (vendor.as_str(), module.as_str()) {
                ("OPNsense", "Core") => core::collect(&mut root, doc, user),
                ("OPNsense", "Interfaces") => interfaces::collect(&mut root, doc),
                ("OPNsense", "Firewall") => firewall::collect(&mut root, doc, www_dir),
                _ => {
                    let class = format!("{vendor}\\{module}\\Menu\\Menu");
                    syslog::log(
                        Facility::Local4,
                        Severity::Warning,
                        "ferrowall",
                        &format!("menu collector {class} is not ported, its items are left out"),
                    );
                    skipped.push(class);
                }
            }
        }
        MenuSystem { root, skipped }
    }

    /// `getItems($url)`: the top-level entries, with the items matching `url` selected.
    pub fn items(&self, url: &str, catalog: &Catalog) -> Vec<Entry> {
        let mut root = self.root.clone();
        root.toggle_selected(url);
        root.entries(catalog)
    }
}

/// `iterateMenuPaths()`: each `<vendor>/<module>/Menu` directory, in glob order.
fn menu_modules(models: &Path) -> Vec<(String, String, PathBuf)> {
    let mut found = Vec::new();
    for vendor in sorted_dirs(models) {
        for module in sorted_dirs(&vendor) {
            let dir = module.join("Menu");
            if dir.is_dir() {
                let name = |path: &Path| {
                    path.file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_default()
                };
                found.push((name(&vendor), name(&module), dir));
            }
        }
    }
    found
}

fn sorted_dirs(dir: &Path) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    dirs.sort();
    dirs
}
