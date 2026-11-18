//! Twins of `controllers/OPNsense/Core/Api/`.

pub mod menu;
pub mod tunables;

use crate::mvc::router::Endpoints;

pub fn routes(api: &mut Endpoints) {
    api.route("core", "menu", "tree", menu::tree_action);
    api.route("core", "menu", "search", menu::search_action);
    tunables::routes(api);
}
