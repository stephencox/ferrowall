//! `controllers/OPNsense/IPsec/Api/PreSharedKeysController.php`: the pre-shared keys, as the
//! base controller keeps them.

use super::{param, IPSEC};
use crate::mvc::router::Endpoints;

const KEYS: &str = "preSharedKeys.preSharedKey";

pub(super) fn routes(api: &mut Endpoints) {
    // ApiMutableModelControllerBase's getAction() and setAction().
    api.route("ipsec", "pre_shared_keys", "get", |call| {
        Box::pin(super::IPSEC.get(call))
    });
    api.route("ipsec", "pre_shared_keys", "set", |call| {
        Box::pin(super::IPSEC.set(call))
    });
    api.route("ipsec", "pre_shared_keys", "search_item", |call| {
        Box::pin(IPSEC.search_base(call, KEYS, None, None))
    });
    api.route("ipsec", "pre_shared_keys", "get_item", |call| {
        let uuid = param(&call, 0);
        Box::pin(IPSEC.get_base(call, "preSharedKey", KEYS, uuid))
    });
    api.route("ipsec", "pre_shared_keys", "add_item", |call| {
        Box::pin(IPSEC.add_base(call, "preSharedKey", KEYS))
    });
    api.route("ipsec", "pre_shared_keys", "set_item", |call| {
        let uuid = param(&call, 0);
        Box::pin(IPSEC.set_base(call, "preSharedKey", KEYS, uuid))
    });
    api.route("ipsec", "pre_shared_keys", "del_item", |call| {
        let uuid = param(&call, 0).unwrap_or_default();
        Box::pin(IPSEC.del_base(call, KEYS, uuid))
    });
}
