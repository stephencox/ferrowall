//! `library/OPNsense/Base/UIModelGrid.php`: an array's items as grid rows, sorted, searched
//! and paged as the stock grids ask for them.

use ferrowall_model::{Context, Field};
use serde_json::{json, Map, Value};

/// What a grid request asks for (`fetchBindRequest()`).
pub(crate) struct Query<'a> {
    pub fields: Vec<String>,
    pub items_per_page: i64,
    pub current: i64,
    pub sort_by: Vec<String>,
    pub descending: bool,
    pub tokens: Vec<String>,
    /// The controller's `$filter_funct`: a record it rejects is no row.
    pub filter: Option<&'a (dyn Fn(&Field) -> bool + Send + Sync)>,
}

/// PHP's `!=` between a value and its description: numerically when both are numbers.
fn differs(a: &str, b: &str) -> bool {
    match (a.trim().parse::<f64>(), b.trim().parse::<f64>()) {
        (Ok(a), Ok(b)) if !a.is_nan() && !b.is_nan() => a != b,
        _ => a != b,
    }
}

/// `fetch()`: each item with a uuid as a row of its values (and `%field` descriptions where
/// they differ), kept when every search token is in one of `fields` (description first),
/// then paged: `rowCount` -1 is every row.
pub(crate) fn fetch(array: &Field, ctx: &Context, query: &Query<'_>) -> Value {
    let sort_by: Vec<&str> = query.sort_by.iter().map(String::as_str).collect();
    let mut rows = Vec::new();
    let mut index: i64 = 0;
    for record in array.sorted_by(&sort_by, query.descending, ctx) {
        let Some(uuid) = record.attribute("uuid") else {
            continue;
        };
        if query.filter.is_some_and(|filter| !filter(record)) {
            continue;
        }
        let mut row = Map::new();
        row.insert("uuid".into(), json!(uuid));
        let prefix = record.state.reference.len() + 1;
        for node in record.flat_nodes() {
            let name = node.state.reference.get(prefix..).unwrap_or("").to_string();
            let description = node.description(ctx);
            row.insert(name.clone(), json!(node.value()));
            if differs(node.value(), &description) {
                row.insert(format!("%{name}"), json!(description));
            }
        }
        let found = query.tokens.iter().all(|token| {
            query.fields.iter().any(|field| {
                let item = row
                    .get(&format!("%{field}"))
                    .or_else(|| row.get(field))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                !(item.is_empty() || item == "0")
                    && item.to_lowercase().contains(&token.to_lowercase())
            })
        });
        if !found {
            continue;
        }
        let on_page = (i64::try_from(rows.len()).unwrap_or(i64::MAX) < query.items_per_page
            && index >= query.items_per_page * (query.current - 1))
            || query.items_per_page == -1;
        if on_page {
            rows.push(Value::Object(row));
        }
        index += 1;
    }
    json!({ "rows": rows.clone(), "rowCount": rows.len(), "total": index, "current": query.current })
}
