//! The WireGuard models over the WireGuard lab, against what OPNsense's own models did over
//! the same config (`tools/goldens/wireguard_rules.php`): Client's, Server's and General's
//! nodes and content, with each peer's `servers` as ClientField fills it and each
//! instance's virtuals as ServerField sets them.

mod common;
mod difference;
mod wireguard_lab;

use common::{golden, testdata};
use difference::first_difference;
use ferrowall_model::fields::SystemFiles;
use ferrowall_model::gettext::Catalog;
use ferrowall_model::wireguard::{CLIENT, GENERAL, SERVER};
use ferrowall_model::{Context, InstalledModels, Model, ModelDefinition};
use wireguard_lab::wireguard_lab;

#[test]
fn wireguard_loads_the_lab_as_php_does() {
    let recorded = golden("wireguard_rules.json");
    let lab = wireguard_lab();
    let system = SystemFiles::at(&testdata("system"));
    let models = InstalledModels::new(testdata("models"));
    let ctx = Context {
        document: &lab,
        system: &system,
        backend: &common::RecordedConfigd,
        models: &models,
        catalog: Catalog::english(),
    };
    for (name, class) in [("client", CLIENT), ("server", SERVER), ("general", GENERAL)] {
        let definition = ModelDefinition::load(&testdata("models"), class).unwrap();
        let model = Model::load(&definition, &ctx).unwrap();
        for (part, actual) in [
            ("nodes", model.get_nodes(&ctx)),
            ("content", model.get_node_content(&ctx)),
        ] {
            let difference = first_difference(&actual, &recorded[name][part], "");
            assert!(
                difference.is_none(),
                "{name} {part}{}",
                difference.unwrap_or_default()
            );
        }
    }
}
