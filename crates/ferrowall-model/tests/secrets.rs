//! The test data is recorded from a lab whose config holds real private keys; none may reach
//! the repository.

use std::fs;
use std::path::{Path, PathBuf};

/// A PEM private key, as text or base64 as `config.xml` stores it (`<prv>`).
const MARKERS: &[&str] = &[
    "PRIVATE KEY",
    "LS0tLS1CRUdJTiBQUklWQVRFIEtFWS",
    "LS0tLS1CRUdJTiBSU0EgUFJJVkFURSBLRVk",
    "LS0tLS1CRUdJTiBFQyBQUklWQVRFIEtFWS",
    "LS0tLS1CRUdJTiBPUEVOU1NIIFBSSVZBVEUgS0VZ",
    "LS0tLS1CRUdJTiBFTkNSWVBURUQgUFJJVkFURSBLRVk",
];

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files(&path, out);
        } else {
            out.push(path);
        }
    }
}

#[test]
fn testdata_holds_no_private_keys() {
    let mut paths = Vec::new();
    files(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata"),
        &mut paths,
    );
    let leaks: Vec<String> = paths
        .iter()
        .filter(|path| {
            let text = String::from_utf8_lossy(&fs::read(path).unwrap()).into_owned();
            MARKERS.iter().any(|marker| text.contains(marker))
        })
        .map(|path| path.display().to_string())
        .collect();
    assert!(leaks.is_empty(), "private keys in {leaks:?}");
}
