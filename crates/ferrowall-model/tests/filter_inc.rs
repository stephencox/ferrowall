//! The legacy firewall pages' helpers (legacy_bindings.inc, util.inc, filter.inc and
//! guiconfig.inc), against tools/goldens/filter_inc.php's recording over the rules lab
//! (lab.in.xml with rules_lab.xml's sections in place).

mod common;

mod rules_lab;

use common::{golden, testdata, RecordedConfigd};
use ferrowall_model::fields::SystemFiles;
use ferrowall_model::filter_inc::{
    alias_description, is_alias, is_ipaddroralias, is_port, is_portoralias, is_portrange,
    is_specialnet, list_aliases, move_config_list_items, protocols, specialnets, tos_values,
};
use ferrowall_model::gettext::Catalog;
use ferrowall_model::{Context, InstalledModels};
use rules_lab::rules_lab;
use serde_json::{json, Value};

fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        _ => String::new(),
    }
}

/// A list of pairs as PHP's ordered array, keys to values.
fn pairs(list: Vec<(String, String)>) -> Value {
    Value::Object(list.into_iter().map(|(k, v)| (k, json!(v))).collect())
}

#[test]
fn filter_inc_matches_php() {
    let document = rules_lab();
    let system = SystemFiles::at(&testdata("system"));
    let models = InstalledModels::new(testdata("models"));
    let ctx = Context {
        document: &document,
        system: &system,
        backend: &RecordedConfigd,
        models: &models,
        catalog: Catalog::english(),
    };
    let mut checked = 0;
    for call in golden("filter_inc.json")["calls"].as_array().unwrap() {
        let args = call["args"].as_array().unwrap();
        let arg = |n: usize| text(&args[n]);
        let got = match call["fn"].as_str().unwrap() {
            "legacy_move_config_list_items" => {
                let source: Option<Vec<Value>> = args[0].as_array().cloned();
                let items: Option<Vec<String>> = args[2]
                    .as_array()
                    .map(|items| items.iter().map(text).collect());
                match source {
                    None => json!([]),
                    Some(source) => {
                        json!(move_config_list_items(&source, &arg(1), items.as_deref()))
                    }
                }
            }
            "legacy_list_aliases" => json!(list_aliases(&ctx, &arg(0))
                .into_iter()
                .map(|(name, kind)| json!({"name": name, "type": kind}))
                .collect::<Vec<_>>()),
            "is_specialnet" => json!(is_specialnet(&document, &arg(0))),
            "is_alias" => json!(is_alias(&ctx, &arg(0))),
            "get_alias_description" => json!(alias_description(&ctx, &arg(0))),
            "is_ipaddroralias" => json!(is_ipaddroralias(&ctx, &arg(0))),
            "is_portoralias" => json!(is_portoralias(&ctx, &arg(0))),
            "is_port" => json!(is_port(&system, &arg(0))),
            "is_portrange" => json!(is_portrange(&system, &arg(0))),
            "get_specialnets" => pairs(specialnets(
                &document,
                ctx.catalog,
                args.first().is_some_and(|only| only == &json!(true)),
            )),
            "get_tos_values" => pairs(tos_values(ctx.catalog, &arg(0))),
            "get_protocols" => json!(protocols(&system)),
            other => panic!("no port of {other}"),
        };
        assert_eq!(got, call["result"], "{}({})", call["fn"], call["args"]);
        checked += 1;
    }
    assert_eq!(checked, 284);
}
