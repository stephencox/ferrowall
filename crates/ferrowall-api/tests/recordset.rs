//! `ApiControllerBase::searchRecordsetBase()`, against its own PHP body run on 26.7 over the
//! same inputs (testdata/ha/recordset-golden.json): the peer's service list as
//! HasyncStatusController searches it, named and listed records, sorts that renumber integer
//! keys, phrases, fields and paging.

use ferrowall_api::base::search_recordset_base::search_recordset_base;
use serde_json::{Map, Value};

fn golden() -> Vec<Value> {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("testdata/ha/recordset-golden.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn services() -> Value {
    let path =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/ha/peer-services.json");
    let peer: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    peer["response"].clone()
}

/// HasyncStatusController's filter: `uid` is the name, and `_<id>` when there is one.
fn uid(record: &mut Map<String, Value>) -> bool {
    let mut uid = record
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let id = record.get("id").and_then(Value::as_str).unwrap_or("");
    if !id.is_empty() && id != "0" {
        uid.push('_');
        uid.push_str(id);
    }
    record.insert("uid".into(), Value::String(uid));
    true
}

#[test]
fn search_recordset_base_matches_php() {
    for (at, entry) in golden().iter().enumerate() {
        let case = &entry["case"];
        let records = case.get("records").cloned().unwrap_or_else(services);
        let fields: Option<Vec<&str>> = case
            .get("fields")
            .and_then(Value::as_array)
            .map(|list| list.iter().filter_map(Value::as_str).collect());
        let default_sort = case.get("default_sort").and_then(Value::as_str);
        let answer = if case.get("uid") == Some(&Value::Bool(true)) {
            search_recordset_base(
                &case["post"],
                &records,
                fields.as_deref(),
                default_sort,
                Some(&mut uid),
            )
        } else {
            search_recordset_base(
                &case["post"],
                &records,
                fields.as_deref(),
                default_sort,
                None,
            )
        };
        assert_eq!(answer, entry["answer"], "case {at}: {}", case["post"]);
    }
}
