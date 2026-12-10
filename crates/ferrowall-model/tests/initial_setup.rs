//! System: Configuration: Wizard's model (`Core/InitialSetup.php`): what `init()` reads from
//! the config.

mod common;

use common::{testdata, RecordedConfigd};
use ferrowall_model::fields::SystemFiles;
use ferrowall_model::gettext::Catalog;
use ferrowall_model::{Context, Document, InstalledModels, Model, ModelDefinition};

const INITIAL_SETUP: &str = r"OPNsense\Core\InitialSetup";

fn loaded(config: &str, path: &str) -> String {
    let doc = Document::parse(config).unwrap();
    let system = SystemFiles::at(&testdata("system"));
    let models = InstalledModels::new(testdata("models"));
    let ctx = Context {
        document: &doc,
        system: &system,
        backend: &RecordedConfigd,
        models: &models,
        catalog: Catalog::english(),
    };
    let definition = ModelDefinition::load(&testdata("models"), INITIAL_SETUP).unwrap();
    let model = Model::load(&definition, &ctx).unwrap();
    model
        .get_node_by_reference(path)
        .map(|field| field.value().to_string())
        .unwrap_or_default()
}

#[test]
fn the_dns_override_is_the_configs_as_a_flag() {
    // 26.7.11: init() reads system.dnsallowoverride (a missing one is '0'), where before the
    // field kept its default.
    let with = "<opnsense><system><hostname>h</hostname><dnsallowoverride>1</dnsallowoverride></system></opnsense>";
    let without = "<opnsense><system><hostname>h</hostname></system></opnsense>";
    assert_eq!(loaded(with, "dnsallowoverride"), "1");
    assert_eq!(loaded(without, "dnsallowoverride"), "0");
}
