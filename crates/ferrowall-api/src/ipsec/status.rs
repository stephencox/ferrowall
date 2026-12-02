//! What the IPsec status controllers share: configd's JSON answers, and the descriptions
//! of the legacy phase 1 and 2 entries and of Swanctl's connections and children that they
//! put beside what the kernel and charon report.

use ferrowall_model::{Backend, Config, Document, Element};
use serde_json::{json, Map, Value};

use super::connections::SWANCTL;
use crate::base::api_mutable_model_controller_base::{with_context, Outcome};
use crate::mvc::router::Call;
use crate::AppState;

/// `json_decode(configdRun($action), true)`: null when configd answers nothing or no JSON.
pub(super) fn configd_json(state: &AppState, action: &str) -> Value {
    state
        .configd
        .configd_run(action)
        .ok()
        .and_then(|answer| serde_json::from_str(&answer).ok())
        .unwrap_or(Value::Null)
}

/// PHP's `empty()` of a decoded value.
pub(super) fn empty(value: &Value) -> bool {
    crate::php::empty(Some(value))
}

pub(super) fn text(element: &Element, tag: &str) -> String {
    element.child(tag).map(Element::text).unwrap_or_default()
}

/// The legacy `<ipsec>` entries named `tag`.
pub(super) fn legacy<'a>(doc: &'a Document, tag: &'a str) -> Vec<&'a Element> {
    doc.root
        .child("ipsec")
        .map(|ipsec| ipsec.children_named(tag).collect())
        .unwrap_or_default()
}

/// Items as `(uuid, their fields)`.
pub(super) type Items = Vec<(String, Map<String, Value>)>;

/// Swanctl's items at `path` as `(uuid, their fields)`, from the stored model.
pub(super) fn swanctl_items(
    state: &AppState,
    call: &Call,
    doc: &Document,
    path: &str,
) -> Result<Items, crate::base::api_mutable_model_controller_base::Failure> {
    with_context(state, doc, &call.catalog, |ctx| {
        let model = SWANCTL.load(state, ctx)?;
        Ok(model
            .get_node_by_reference(path)
            .map(|array| {
                array
                    .items()
                    .map(|(uuid, item)| {
                        let fields = item
                            .items()
                            .map(|(name, field)| (name.to_string(), json!(field.display())))
                            .collect();
                        (uuid.to_string(), fields)
                    })
                    .collect()
            })
            .unwrap_or_default())
    })
}

/// `SadController`'s and `SpdController`'s reqid links: each legacy phase 2 with a reqid
/// and a phase 1 to its ikeid and both descriptions; then each Swanctl child with a reqid
/// not already linked to its connection and both descriptions.
pub(super) fn reqid_links(
    state: &AppState,
    call: &Call,
    doc: &Document,
) -> Result<Map<String, Value>, crate::base::api_mutable_model_controller_base::Failure> {
    let mut links = Map::new();
    let phase1s = legacy(doc, "phase1");
    for phase2 in legacy(doc, "phase2") {
        let reqid = text(phase2, "reqid");
        let ikeid = text(phase2, "ikeid");
        if crate::php::empty_text(&reqid) {
            continue;
        }
        // $phase1s[ikeid]: the last phase 1 with that (non-empty) ikeid.
        let Some(phase1) = phase1s
            .iter()
            .rev()
            .find(|p1| !crate::php::empty_text(&text(p1, "ikeid")) && text(p1, "ikeid") == ikeid)
        else {
            continue;
        };
        links.insert(
            reqid,
            json!({
                "ikeid": ikeid,
                "phase1desc": text(phase1, "descr"),
                "phase2desc": text(phase2, "descr"),
            }),
        );
    }
    let connections = swanctl_items(state, call, doc, "Connections.Connection")?;
    for (_, child) in swanctl_items(state, call, doc, "children.child")? {
        let field = |name: &str| child.get(name).map(crate::php::string).unwrap_or_default();
        let reqid = field("reqid");
        let linked = links.get(&reqid).is_some_and(|link| !empty(link));
        if crate::php::empty_text(&reqid) || linked {
            continue;
        }
        let connection = field("connection");
        let description = connections
            .iter()
            .find(|(uuid, _)| *uuid == connection)
            .map(|(_, fields)| {
                fields
                    .get("description")
                    .map(crate::php::string)
                    .unwrap_or_default()
            })
            .unwrap_or_default();
        links.insert(
            reqid,
            json!({
                "ikeid": connection,
                "phase1desc": description,
                "phase2desc": field("description"),
            }),
        );
    }
    Ok(links)
}

/// `$record['reqid']` as an array key: an integer or numeric string by its digits.
pub(super) fn key_of(value: &Value) -> String {
    crate::php::string(value)
}

/// The SAD's or SPD's records (`ipsec list sad|spd`), each with its reqid's ikeid and
/// descriptions, or nulls for an unknown one, as a recordset search.
pub(super) fn linked_records(state: &AppState, call: &Call, action: &str) -> Outcome {
    let data = configd_json(state, action);
    let mut records: Vec<Value> = if !empty(&data) && !empty(&data["records"]) {
        data["records"].as_array().cloned().unwrap_or_default()
    } else {
        Vec::new()
    };
    let doc = Config::open(&state.config_path)?.document;
    let links = reqid_links(state, call, &doc)?;
    for record in &mut records {
        let Value::Object(fields) = record else {
            continue;
        };
        let link = fields
            .get("reqid")
            .filter(|reqid| !empty(reqid))
            .and_then(|reqid| links.get(&key_of(reqid)))
            .filter(|link| !empty(link));
        match link {
            Some(Value::Object(link)) => {
                for (key, value) in link {
                    fields.insert(key.clone(), value.clone());
                }
            }
            _ => {
                for key in ["ikeid", "phase1desc", "phase2desc"] {
                    fields.insert(key.into(), Value::Null);
                }
            }
        }
    }
    Ok(crate::base::search_recordset_base::search_recordset_base(
        &call.post,
        &Value::Array(records),
        None,
        None,
        None,
    ))
}
