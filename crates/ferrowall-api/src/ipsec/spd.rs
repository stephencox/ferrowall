//! `controllers/OPNsense/IPsec/Api/SpdController.php`: the kernel's security policies
//! (`ipsec list spd`), each linked to its tunnel by reqid, and a delete
//! (`ipsec spddelete '<id>'`).

use super::sad::delete;
use super::status::linked_records;
use crate::base::api_mutable_model_controller_base::ModelController;
use crate::mvc::router::Endpoints;

pub(super) fn routes(api: &mut Endpoints) {
    api.route("ipsec", "spd", "search", |call| {
        Box::pin(ModelController::run(call, |state, call| {
            linked_records(state, call, "ipsec list spd")
        }))
    });
    api.route("ipsec", "spd", "delete", |call| {
        Box::pin(ModelController::run(call, |state, call| {
            Ok(delete(state, call, "ipsec spddelete"))
        }))
    });
}
