//! What a request stands on: the OPNsense files whose change makes its page read-only.
//! - An API controller (`/api/<module>/<controller>/…`) stands on its own file and on the
//!   models it names (each `OPNsense\<X>\<Y>` with a model file).
//! - A UI page (`/ui/<module>[/<controller>]`) stands on its controller, the forms it loads
//!   (`getForm()`), the views it picks (`pick()`), and the API controllers those views call.
//! - A legacy page stands on its script, `www/<name>.php`.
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

/// The model files the text names: both of `models/OPNsense/<X>/<Y>.{php,xml}` that exist,
/// for each `OPNsense\<X>\<Y>` in it.
fn models(root: &Path, text: &str, found: &mut BTreeSet<String>) {
    static NAMED: OnceLock<Regex> = OnceLock::new();
    let models = root.join(APP).join("models/OPNsense");
    for named in regex(&NAMED, r"OPNsense\\{1,2}(\w+)\\{1,2}(\w+)").captures_iter(text) {
        let module = spelled(&models, &named[1]);
        for extension in ["php", "xml"] {
            let path = format!("models/OPNsense/{module}/{}.{extension}", &named[2]);
            if root.join(APP).join(&path).is_file() {
                found.insert(format!("{APP}/{path}"));
            }
        }
    }
}

fn api(root: &Path, namespace: &str, controller: &str, found: &mut BTreeSet<String>) {
    let module = spelled(&root.join(APP).join("controllers/OPNsense"), namespace);
    let path = format!("{APP}/controllers/OPNsense/{module}/Api/{controller}.php");
    if let Ok(text) = std::fs::read_to_string(root.join(&path)) {
        models(root, &text, found);
    }
    found.insert(path);
}

fn ui(root: &Path, path: &str, found: &mut BTreeSet<String>) {
    static FORM: OnceLock<Regex> = OnceLock::new();
    static PICK: OnceLock<Regex> = OnceLock::new();
    static CALL: OnceLock<Regex> = OnceLock::new();
    let mut segments = page_path(path)
        .trim_start_matches("/ui/")
        .split('/')
        .filter(|segment| !segment.is_empty());
    let Some(module) = segments.next() else {
        return;
    };
    let controllers = root.join(APP).join("controllers/OPNsense");
    let module = spelled(&controllers, &camel(module));
    let controller = format!("{}Controller", camel(segments.next().unwrap_or("index")));
    let own = format!("{APP}/controllers/OPNsense/{module}/{controller}.php");
    let text = std::fs::read_to_string(root.join(&own)).unwrap_or_default();
    found.insert(own);
    models(root, &text, found);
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
                let controller = format!("{}Controller", camel(&call[2]));
                api(root, &camel(&call[1]), &controller, found);
            }
        }
        found.insert(view);
    }
}

/// The files `target` stands on, by their paths under the root (`/usr/local`).
pub fn files(root: &Path, target: Target) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    match target {
        Target::Api {
            namespace,
            controller,
        } => api(root, namespace, controller, &mut found),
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
                format!("{APP}/controllers/OPNsense/Cron/Api/SettingsController.php"),
                format!("{APP}/models/OPNsense/Cron/Cron.php"),
                format!("{APP}/models/OPNsense/Cron/Cron.xml"),
            ]
        );
    }

    #[test]
    fn a_ui_page_stands_on_its_controller_forms_views_and_their_api() {
        let found = files(&tree(), Target::Ui("/ui/cron"));
        assert_eq!(
            listed(&found),
            vec![
                format!("{APP}/controllers/OPNsense/Cron/Api/ServiceController.php"),
                format!("{APP}/controllers/OPNsense/Cron/Api/SettingsController.php"),
                format!("{APP}/controllers/OPNsense/Cron/IndexController.php"),
                format!("{APP}/controllers/OPNsense/Cron/forms/dialogEdit.xml"),
                format!("{APP}/models/OPNsense/Cron/Cron.php"),
                format!("{APP}/models/OPNsense/Cron/Cron.xml"),
                format!("{APP}/views/OPNsense/Cron/index.volt"),
            ]
        );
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
        assert_eq!(
            listed(&api),
            vec![
                format!("{APP}/controllers/OPNsense/IDS/Api/SettingsController.php"),
                format!("{APP}/models/OPNsense/IDS/IDS.php"),
                format!("{APP}/models/OPNsense/IDS/IDS.xml"),
            ]
        );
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
            vec![format!(
                "{APP}/controllers/OPNsense/Cron/Api/GoneController.php"
            )]
        );
    }
}
