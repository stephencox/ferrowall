//! The verified manifests: for each OPNsense version a release was verified against, the
//! SHA-256 of every tracked file, by its path under `/usr/local`. Recorded from a stock box
//! by `tools/guard/record.sh` and embedded in the build.

use std::collections::BTreeMap;
use std::sync::OnceLock;

/// The trees the guard tracks under `/usr/local`: each with its files' extensions, and
/// whether its subdirectories count (the legacy pages are `www/*.php` only).
pub const TRACKED: &[(&str, &[&str], bool)] = &[
    ("opnsense/mvc/app/controllers", &["php", "xml"], true),
    ("opnsense/mvc/app/models", &["php", "xml"], true),
    ("opnsense/mvc/app/views", &["volt"], true),
    ("www", &["php"], false),
];

/// One verified version's checksums: hex SHA-256 by path under `/usr/local`.
#[derive(Debug)]
pub struct Manifest {
    pub version: String,
    pub files: BTreeMap<String, String>,
}

/// The embedded manifests, one per verified version (`guard/<version>.json`).
const EMBEDDED: &[&str] = &[
    include_str!("../../guard/26.7.11.json"),
    include_str!("../../guard/26.7.11p1.json"),
];

/// `{"version": "<v>", "files": {"<path>": "<sha256>", …}}`.
fn parse(text: &str) -> Option<Manifest> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    let files = value
        .get("files")?
        .as_object()?
        .iter()
        .filter_map(|(path, sum)| Some((path.clone(), sum.as_str()?.to_string())))
        .collect();
    Some(Manifest {
        version: value.get("version")?.as_str()?.to_string(),
        files,
    })
}

/// Every verified version's manifest, parsed once.
pub fn verified() -> &'static [Manifest] {
    static PARSED: OnceLock<Vec<Manifest>> = OnceLock::new();
    PARSED.get_or_init(|| EMBEDDED.iter().filter_map(|text| parse(text)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_embedded_manifests_parse() {
        let manifests = verified();
        // 26.7.11 and its patch release 26.7.11p1: no earlier release's files are kept.
        let versions: Vec<&str> = manifests.iter().map(|m| m.version.as_str()).collect();
        assert_eq!(versions, ["26.7.11", "26.7.11p1"]);
        let stock = &manifests[0];
        for path in [
            "opnsense/mvc/app/controllers/OPNsense/Cron/Api/SettingsController.php",
            "opnsense/mvc/app/models/OPNsense/Cron/Cron.xml",
            "www/system_general.php",
        ] {
            assert!(stock.files.contains_key(path), "{path} is tracked");
        }
        for (path, sum) in &stock.files {
            assert_eq!(sum.len(), 64, "{path}");
            assert!(sum.chars().all(|c| c.is_ascii_hexdigit()), "{path}");
        }
    }

    #[test]
    fn the_patch_release_changes_the_password_page_and_the_source_nat_dialog_alone() {
        let manifests = verified();
        let (release, patch) = (&manifests[0], &manifests[1]);
        let paths: std::collections::BTreeSet<&String> =
            release.files.keys().chain(patch.files.keys()).collect();
        let changed: Vec<&str> = paths
            .into_iter()
            .filter(|path| release.files.get(*path) != patch.files.get(*path))
            .map(String::as_str)
            .collect();
        assert_eq!(
            changed,
            [
                "opnsense/mvc/app/controllers/OPNsense/Firewall/forms/dialogSNatRule.xml",
                "www/system_usermanager_passwordmg.php",
            ]
        );
    }

    /// Whether the guard tracks `path` (under `/usr/local`).
    fn tracked(path: &str) -> bool {
        TRACKED.iter().any(|(tree, extensions, recursive)| {
            let Some(rest) = path.strip_prefix(&format!("{tree}/")) else {
                return false;
            };
            (*recursive || !rest.contains('/'))
                && extensions
                    .iter()
                    .any(|extension| rest.ends_with(&format!(".{extension}")))
        })
    }

    #[test]
    fn the_manifest_holds_only_tracked_files() {
        for manifest in verified() {
            for path in manifest.files.keys() {
                assert!(tracked(path), "{path} isn't tracked");
            }
        }
    }

    /// The package's files (port/pkg-plist, under `/usr/local`) are none the guard tracks: its
    /// own files never read as an OPNsense file changed.
    #[test]
    fn the_package_installs_nothing_the_guard_tracks() {
        let plist = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../port/pkg-plist");
        let text = std::fs::read_to_string(&plist).expect("port/pkg-plist");
        let files: Vec<&str> = text
            .lines()
            .filter(|line| !line.is_empty() && !line.starts_with('@'))
            .collect();
        assert!(!files.is_empty());
        for path in files {
            assert!(!tracked(path), "{path} is tracked by the guard");
        }
    }
}
