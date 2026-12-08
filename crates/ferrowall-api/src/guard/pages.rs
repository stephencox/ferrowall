//! What a request stands on: the OPNsense files whose change makes its page read-only.
//! - An API controller (`/api/<module>/<controller>/…`) stands on its own file, the
//!   controllers it extends (followed through `extends`, as far as they go), and the models
//!   any of them names (each `OPNsense\<X>\<Y>` with a model file), with their module's field
//!   types and migrations (`models/OPNsense/<X>/FieldTypes/`, `Migrations/`).
//! - A UI page (`/ui/<module>[/<controller>]`) stands on its controller, the forms it loads
//!   (`getForm()`), the views it picks (`pick()`), and the API controllers those views call.
//! - A legacy page stands on its script, `www/<name>.php`.
//! - Every API and UI page also stands on the models' framework, `models/OPNsense/Base/`.
//!
//! An entry ending in `/` stands for everything under it, there or not.
//!
//! Module directories are found in any case, as the router finds them (`/api/ids` in
//! `OPNsense/IDS`). A file that isn't there is still named, so a page whose file a release
//! removed is changed against a manifest that lists it.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::OnceLock;

use regex::Regex;

use crate::mvc::router::camel;

const APP: &str = "opnsense/mvc/app";

/// A request's page.
#[derive(Debug, Clone, Copy)]
pub enum Target<'a> {
    /// The router's namespace and controller (`Cron`, `SettingsController`).
    Api {
        namespace: &'a str,
        controller: &'a str,
    },
    /// A `/ui/…` path; a query or fragment is ignored.
    Ui(&'a str),
    /// A legacy page's name, without `.php`.
    Legacy(&'a str),
}

impl Target<'_> {
    /// The target as a cache key.
    pub fn key(&self) -> String {
        match self {
            Target::Api {
                namespace,
                controller,
            } => format!("api:{}/{controller}", namespace.to_ascii_lowercase()),
            Target::Ui(path) => format!("ui:{}", page_path(path).to_ascii_lowercase()),
            Target::Legacy(name) => format!("legacy:{name}"),
        }
    }
}

fn page_path(path: &str) -> &str {
    path.split(['?', '#']).next().unwrap_or("")
}

/// `name` under `parent` as the disk spells it, matched in any case; as given when absent.
fn spelled(parent: &Path, name: &str) -> String {
    if parent.join(name).exists() {
        return name.to_string();
    }
    std::fs::read_dir(parent)
        .ok()
        .and_then(|entries| {
            entries.flatten().find_map(|entry| {
                let found = entry.file_name().to_string_lossy().into_owned();
                found.eq_ignore_ascii_case(name).then_some(found)
            })
        })
        .unwrap_or_else(|| name.to_string())
}

fn regex(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).unwrap_or_else(|_| unreachable!()))
}

/// The models' framework, which every MVC page stands on.
fn base(found: &mut BTreeSet<String>) {
    found.insert(format!("{APP}/models/OPNsense/Base/"));
}

/// The model files the text names: both of `models/OPNsense/<X>/<Y>.{php,xml}` that exist,
/// for each `OPNsense\<X>\<Y>` in it, and the module's field types and migrations.
fn models(root: &Path, text: &str, found: &mut BTreeSet<String>) {
    static NAMED: OnceLock<Regex> = OnceLock::new();
    let models = root.join(APP).join("models/OPNsense");
    for named in regex(&NAMED, r"OPNsense\\{1,2}(\w+)\\{1,2}(\w+)").captures_iter(text) {
        let module = spelled(&models, &named[1]);
        let mut any = false;
        for extension in ["php", "xml"] {
            let path = format!("models/OPNsense/{module}/{}.{extension}", &named[2]);
            if root.join(APP).join(&path).is_file() {
                found.insert(format!("{APP}/{path}"));
                any = true;
            }
        }
        if any {
            for part in ["FieldTypes", "Migrations"] {
                found.insert(format!("{APP}/models/OPNsense/{module}/{part}/"));
            }
        }
    }
}

/// The controller file at `path` (under the root) and what it stands on: the models it
/// names, and the controller it extends, followed up the chain.
fn controller(root: &Path, path: &str, found: &mut BTreeSet<String>, depth: usize) {
    static EXTENDS: OnceLock<Regex> = OnceLock::new();
    found.insert(path.to_string());
    let Ok(text) = std::fs::read_to_string(root.join(path)) else {
        return;
    };
    models(root, &text, found);
    if depth == 0 {
        return;
    }
    let Some(parent) = regex(&EXTENDS, r"class\s+\w+\s+extends\s+\\?([\w\\]+)")
        .captures(&text)
        .map(|found| found[1].to_string())
    else {
        return;
    };
    let Some(file) = parent_file(root, path, &text, &parent) else {
        return;
    };
    if !found.contains(&file) {
        controller(root, &file, found, depth - 1);
    }
}

/// Where the class a controller extends lives: by its namespace when it names one (or its
/// `use` does), else beside the controller. Only a file that is there.
fn parent_file(root: &Path, path: &str, text: &str, parent: &str) -> Option<String> {
    let qualified = if parent.contains('\\') {
        Some(parent.to_string())
    } else {
        text.lines().find_map(|line| {
            let used = line
                .trim()
                .strip_prefix("use ")?
                .trim_end_matches(';')
                .trim();
            let used = used.trim_start_matches('\\');
            (used.rsplit('\\').next() == Some(parent)).then(|| used.to_string())
        })
    };
    let file = match qualified {
        Some(name) => {
            let mut parts = name.split('\\');
            if parts.next() != Some("OPNsense") {
                return None;
            }
            let module = parts.next()?;
            let module = spelled(&root.join(APP).join("controllers/OPNsense"), module);
            let rest: Vec<&str> = parts.collect();
            format!("{APP}/controllers/OPNsense/{module}/{}.php", rest.join("/"))
        }
        None => {
            let dir = path.rsplit_once('/').map_or("", |(dir, _)| dir);
            format!("{dir}/{parent}.php")
        }
    };
    root.join(&file).is_file().then_some(file)
}

/// How deep `extends` is followed.
const CHAIN: usize = 6;

fn api(root: &Path, namespace: &str, controller_name: &str, found: &mut BTreeSet<String>) {
    let module = spelled(&root.join(APP).join("controllers/OPNsense"), namespace);
    let path = format!("{APP}/controllers/OPNsense/{module}/Api/{controller_name}.php");
    controller(root, &path, found, CHAIN);
}

fn ui(root: &Path, path: &str, found: &mut BTreeSet<String>) {
    let mut segments = page_path(path)
        .trim_start_matches("/ui/")
        .split('/')
        .filter(|segment| !segment.is_empty());
    let Some(module) = segments.next() else {
        return;
    };
    let controllers = root.join(APP).join("controllers/OPNsense");
    let module = spelled(&controllers, &camel(module));
    let name = format!("{}Controller", camel(segments.next().unwrap_or("index")));
    ui_controller(root, &module, &name, found);
}

/// A UI controller's files (`controllers/OPNsense/<module>/<name>.php`): its own and what it
/// extends, the forms it loads, the views it picks, and the API controllers those views
/// call with theirs. Answers those API controllers' keys.
fn ui_controller(
    root: &Path,
    module: &str,
    name: &str,
    found: &mut BTreeSet<String>,
) -> Vec<String> {
    static FORM: OnceLock<Regex> = OnceLock::new();
    static PICK: OnceLock<Regex> = OnceLock::new();
    static CALL: OnceLock<Regex> = OnceLock::new();
    let own = format!("{APP}/controllers/OPNsense/{module}/{name}.php");
    let text = std::fs::read_to_string(root.join(&own)).unwrap_or_default();
    controller(root, &own, found, CHAIN);
    base(found);
    let mut called = Vec::new();
    for form in regex(&FORM, r#"getForm\(\s*["'](\w+)["']"#).captures_iter(&text) {
        found.insert(format!(
            "{APP}/controllers/OPNsense/{module}/forms/{}.xml",
            &form[1]
        ));
    }
    let views = root.join(APP).join("views");
    for pick in regex(&PICK, r#"pick\(\s*["']([^"']+)["']"#).captures_iter(&text) {
        let mut parts = pick[1].split('/');
        let (Some(top), Some(dir), Some(name)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        let dir = spelled(&views.join(top), dir);
        let view = format!("{APP}/views/{top}/{dir}/{name}.volt");
        if let Ok(volt) = std::fs::read_to_string(root.join(&view)) {
            for call in regex(&CALL, r"/api/([A-Za-z0-9_]+)/([A-Za-z0-9_]+)").captures_iter(&volt) {
                let namespace = camel(&call[1]);
                let controller_name = format!("{}Controller", camel(&call[2]));
                api(root, &namespace, &controller_name, found);
                called.push(
                    Target::Api {
                        namespace: &namespace,
                        controller: &controller_name,
                    }
                    .key(),
                );
            }
        }
        found.insert(view);
    }
    called
}

/// For each API controller the installed UI pages call, the files of those pages: a write
/// through it is refused when a page that drives it changed (its form, its view).
pub fn api_callers(root: &Path) -> std::collections::HashMap<String, BTreeSet<String>> {
    let mut callers: std::collections::HashMap<String, BTreeSet<String>> = Default::default();
    let controllers = root.join(APP).join("controllers/OPNsense");
    let Ok(modules) = std::fs::read_dir(&controllers) else {
        return callers;
    };
    for module in modules.flatten() {
        let module_name = module.file_name().to_string_lossy().into_owned();
        let Ok(entries) = std::fs::read_dir(module.path()) else {
            continue;
        };
        for entry in entries.flatten() {
            let file = entry.file_name().to_string_lossy().into_owned();
            let Some(name) = file.strip_suffix(".php") else {
                continue;
            };
            if !name.ends_with("Controller") {
                continue;
            }
            let mut found = BTreeSet::new();
            for key in ui_controller(root, &module_name, name, &mut found) {
                callers
                    .entry(key)
                    .or_default()
                    .extend(found.iter().cloned());
            }
        }
    }
    callers
}

/// The files `target` stands on, by their paths under the root (`/usr/local`).
pub fn files(root: &Path, target: Target) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    match target {
        Target::Api {
            namespace,
            controller,
        } => {
            api(root, namespace, controller, &mut found);
            base(&mut found);
        }
        Target::Ui(path) => ui(root, path, &mut found),
        Target::Legacy(name) => {
            found.insert(format!("www/{name}.php"));
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn tree() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/guard/root")
    }

    const APP: &str = "opnsense/mvc/app";

    fn listed(found: &std::collections::BTreeSet<String>) -> Vec<String> {
        found.iter().cloned().collect()
    }

    #[test]
    fn an_api_controller_stands_on_itself_and_the_models_it_names() {
        let found = files(
            &tree(),
            Target::Api {
                namespace: "Cron",
                controller: "SettingsController",
            },
        );
        assert_eq!(
            listed(&found),
            vec![
                format!("{APP}/controllers/OPNsense/Base/ApiMutableModelControllerBase.php"),
                format!("{APP}/controllers/OPNsense/Cron/Api/SettingsController.php"),
                format!("{APP}/models/OPNsense/Base/"),
                format!("{APP}/models/OPNsense/Cron/Cron.php"),
                format!("{APP}/models/OPNsense/Cron/Cron.xml"),
                format!("{APP}/models/OPNsense/Cron/FieldTypes/"),
                format!("{APP}/models/OPNsense/Cron/Migrations/"),
            ]
        );
    }

    #[test]
    fn a_controller_stands_on_what_it_extends() {
        let found = files(
            &tree(),
            Target::Api {
                namespace: "Cron",
                controller: "JobsController",
            },
        );
        for path in [
            format!("{APP}/controllers/OPNsense/Cron/Api/JobsController.php"),
            format!("{APP}/controllers/OPNsense/Cron/Api/BaseJobController.php"),
            format!("{APP}/controllers/OPNsense/Base/ApiMutableModelControllerBase.php"),
            format!("{APP}/models/OPNsense/Cron/Cron.php"),
            format!("{APP}/models/OPNsense/Cron/Cron.xml"),
        ] {
            assert!(found.contains(&path), "{path} in {found:?}");
        }
    }

    #[test]
    fn a_model_stands_on_its_field_types_and_migrations_and_every_page_on_base_models() {
        let api = files(
            &tree(),
            Target::Api {
                namespace: "Cron",
                controller: "SettingsController",
            },
        );
        for prefix in [
            format!("{APP}/models/OPNsense/Cron/FieldTypes/"),
            format!("{APP}/models/OPNsense/Cron/Migrations/"),
            format!("{APP}/models/OPNsense/Base/"),
        ] {
            assert!(api.contains(&prefix), "{prefix} in {api:?}");
        }
        assert!(
            files(&tree(), Target::Ui("/ui/ids")).contains(&format!("{APP}/models/OPNsense/Base/"))
        );
    }

    #[test]
    fn a_ui_page_stands_on_its_controller_forms_views_and_their_api() {
        let found = files(&tree(), Target::Ui("/ui/cron"));
        for path in [
            format!("{APP}/controllers/OPNsense/Cron/Api/ServiceController.php"),
            format!("{APP}/controllers/OPNsense/Cron/Api/SettingsController.php"),
            format!("{APP}/controllers/OPNsense/Cron/IndexController.php"),
            format!("{APP}/controllers/OPNsense/Cron/forms/dialogEdit.xml"),
            format!("{APP}/models/OPNsense/Cron/Cron.php"),
            format!("{APP}/models/OPNsense/Cron/Cron.xml"),
            format!("{APP}/views/OPNsense/Cron/index.volt"),
        ] {
            assert!(found.contains(&path), "{path} in {found:?}");
        }
        // The query and fragment are no part of the page.
        assert_eq!(files(&tree(), Target::Ui("/ui/cron/index#jobs?x=1")), found);
    }

    #[test]
    fn module_directories_are_matched_in_any_case() {
        let api = files(
            &tree(),
            Target::Api {
                namespace: "Ids",
                controller: "SettingsController",
            },
        );
        for path in [
            format!("{APP}/controllers/OPNsense/IDS/Api/SettingsController.php"),
            format!("{APP}/models/OPNsense/IDS/IDS.php"),
            format!("{APP}/models/OPNsense/IDS/IDS.xml"),
        ] {
            assert!(api.contains(&path), "{path} in {api:?}");
        }
        let page = files(&tree(), Target::Ui("/ui/ids"));
        assert!(page.contains(&format!(
            "{APP}/controllers/OPNsense/IDS/IndexController.php"
        )));
        assert!(page.contains(&format!("{APP}/views/OPNsense/IDS/index.volt")));
        assert!(page.is_superset(&api));
    }

    #[test]
    fn a_legacy_page_stands_on_its_script() {
        assert_eq!(
            listed(&files(&tree(), Target::Legacy("system_general"))),
            vec!["www/system_general.php".to_string()]
        );
    }

    #[test]
    fn a_page_whose_files_are_gone_still_names_them() {
        // A controller removed in a new release: its path is kept, so a manifest that
        // lists it marks the page changed.
        assert_eq!(
            listed(&files(
                &tree(),
                Target::Api {
                    namespace: "Cron",
                    controller: "GoneController",
                },
            )),
            vec![
                format!("{APP}/controllers/OPNsense/Cron/Api/GoneController.php"),
                format!("{APP}/models/OPNsense/Base/"),
            ]
        );
    }
}
