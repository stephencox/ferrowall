//! `controllers/OPNsense/IPsec/Api/KeyPairsController.php`: the key pairs, as the base
//! controller keeps them, each save or delete marking IPsec dirty (`/var/lib/php/tmp/ipsec.dirty`), and
//! `genKeyPair`, a new RSA or EC pair made by the IPsec helper's `generate` (PHP's OpenSSL).

use serde_json::{json, Value};

use super::{param, IPSEC};
use crate::base::api_mutable_model_controller_base::ModelController;
use crate::mvc::router::{Endpoints, Reply};
use crate::www::legacy_util::mark_subsystem_dirty;

const PAIRS: &str = "keyPairs.keyPair";

/// `touch('/var/lib/php/tmp/ipsec.dirty')` when the reply's `result` is `outcome`.
fn mark_dirty_on(tmp: &std::path::Path, reply: Reply, outcome: &str) -> Reply {
    if let Reply::Json(_, value) = &reply {
        if value["result"] == json!(outcome) {
            // touch() fails quietly where PHP's would warn: the save stands either way.
            let _ = mark_subsystem_dirty(tmp, "ipsec");
        }
    }
    reply
}

pub(super) fn routes(api: &mut Endpoints) {
    // ApiMutableModelControllerBase's getAction() and setAction().
    api.route("ipsec", "key_pairs", "get", |call| {
        Box::pin(super::IPSEC.get(call))
    });
    api.route("ipsec", "key_pairs", "set", |call| {
        Box::pin(super::IPSEC.set(call))
    });
    api.route("ipsec", "key_pairs", "search_item", |call| {
        Box::pin(IPSEC.search_base(call, PAIRS, None, None))
    });
    api.route("ipsec", "key_pairs", "get_item", |call| {
        let uuid = param(&call, 0);
        Box::pin(IPSEC.get_base(call, "keyPair", PAIRS, uuid))
    });
    api.route("ipsec", "key_pairs", "add_item", |call| {
        Box::pin(async move {
            let tmp = call.state.system.php_tmp_dir().to_path_buf();
            mark_dirty_on(&tmp, IPSEC.add_base(call, "keyPair", PAIRS).await, "saved")
        })
    });
    api.route("ipsec", "key_pairs", "set_item", |call| {
        Box::pin(async move {
            let tmp = call.state.system.php_tmp_dir().to_path_buf();
            let uuid = param(&call, 0);
            mark_dirty_on(
                &tmp,
                IPSEC.set_base(call, "keyPair", PAIRS, uuid).await,
                "saved",
            )
        })
    });
    api.route("ipsec", "key_pairs", "del_item", |call| {
        Box::pin(async move {
            let tmp = call.state.system.php_tmp_dir().to_path_buf();
            let uuid = param(&call, 0).unwrap_or_default();
            mark_dirty_on(&tmp, IPSEC.del_base(call, PAIRS, uuid).await, "deleted")
        })
    });
    api.route("ipsec", "key_pairs", "gen_key_pair", |call| {
        Box::pin(ModelController::run(call, |state, call| {
            Ok(gen_key_pair(
                state,
                &param(call, 0).unwrap_or_default(),
                param(call, 1),
            ))
        }))
    });
}

fn failed(message: &str) -> Value {
    json!({"status": "failed", "message": message})
}

/// `genKeyPairAction($type, $size)`: the size checked against the type's (`in_array()`'s
/// loose comparison), then the pair from the helper.
fn gen_key_pair(state: &crate::AppState, kind: &str, size: Option<String>) -> Value {
    let sizes: &[&str] = match kind {
        "rsa" => &["1024", "2048", "3072", "4096", "8192"],
        "ecdsa" => &["256", "384", "521"],
        _ => return failed(&format!("invalid type {kind}")),
    };
    if let Some(size) = size.as_deref().filter(|size| !crate::php::empty_text(size)) {
        if !sizes.iter().any(|known| crate::php::loose_eq(known, size)) {
            return failed(&format!("invalid key size {size}"));
        }
    }
    match ferrowall_model::trust::helper(
        &state.configd,
        state.system.trust_dir(),
        "ipsec",
        "generate",
        &json!({"type": kind, "size": size}),
    ) {
        Ok(answer @ Value::Object(_)) => answer,
        _ => failed("unable to generate key"),
    }
}
