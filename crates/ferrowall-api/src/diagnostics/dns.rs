//! `controllers/OPNsense/Diagnostics/Api/DnsController.php`: `reverseLookupAction()`, each
//! address asked for by its name (`gethostbyaddr()`), what isn't an address as it is.

use std::process::Command;

use ferrowall_model::firewall::util::is_ip_address;
use hyper::Method;
use serde_json::{Map, Value};

use super::firewall::or_nothing;
use crate::base::api_mutable_model_controller_base::ModelController;
use crate::mvc::request::parse_str;
use crate::mvc::router::{Call, Endpoints};
use crate::php::assoc;

pub(super) fn routes(api: &mut Endpoints) {
    api.route("diagnostics", "dns", "reverse_lookup", |call| {
        Box::pin(async move { or_nothing(ModelController::run(call, reverse_lookup).await) })
    });
}

/// `gethostbyaddr($address)`: the name the system's resolver gives the address (getent's
/// first name for it), else the address itself.
fn host_by_address(getent: &std::path::Path, address: &str) -> String {
    Command::new(getent)
        .args(["hosts", address])
        .output()
        .ok()
        .filter(|ran| ran.status.success())
        .and_then(|ran| {
            String::from_utf8_lossy(&ran.stdout)
                .lines()
                .next()
                .and_then(|line| line.split_whitespace().nth(1).map(String::from))
        })
        .unwrap_or_else(|| address.to_string())
}

fn reverse_lookup(
    state: &crate::AppState,
    call: &Call,
) -> crate::base::api_mutable_model_controller_base::Outcome {
    let asked = parse_str(&call.query).get("address").cloned();
    let (true, Some(asked)) = (call.method == Method::GET, asked) else {
        return Ok(Value::Null);
    };
    let addresses = match asked {
        Value::Array(list) => list,
        Value::Object(map) => map.into_iter().map(|(_, value)| value).collect(),
        single => vec![single],
    };
    let mut found = Map::new();
    for address in addresses {
        let address = crate::php::string(&address);
        let name = if is_ip_address(&address) {
            host_by_address(&state.getent, &address)
        } else {
            address.clone()
        };
        found.insert(address, Value::String(name));
    }
    Ok(assoc(Value::Object(found)))
}
