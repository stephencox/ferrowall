//! Twins of `controllers/OPNsense/Core/Api/`.

pub mod backup;
pub mod dashboard;
pub mod defaults;
pub mod diff;
pub mod firmware;
pub mod hasync;
pub mod hasync_status;
pub mod initial_setup;
pub mod menu;
pub mod service;
pub mod snapshots;
pub mod system;
pub mod tunables;

use crate::mvc::router::Endpoints;

pub fn routes(api: &mut Endpoints) {
    api.route("core", "menu", "tree", menu::tree_action);
    api.route("core", "menu", "search", menu::search_action);
    api.route("core", "menu", "set_favorite", menu::set_favorite_action);
    backup::routes(api);
    dashboard::routes(api);
    defaults::routes(api);
    firmware::routes(api);
    hasync::routes(api);
    hasync_status::routes(api);
    initial_setup::routes(api);
    service::routes(api);
    snapshots::routes(api);
    system::routes(api);
    tunables::routes(api);
}
