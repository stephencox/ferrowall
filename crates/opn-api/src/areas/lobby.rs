//! Lobby, Reporting and Power pages ported from the PHP GUI. See `areas/mod.rs` for the contract:
//! return `Some(response)` for an action this area owns, `None` otherwise.
//!
//! One submodule per PHP controller family:
//! - `dashboard`: `Core/Api/DashboardController` and the endpoints its widgets call.
//! - `unbound`: `Unbound/Api/OverviewController` (Reporting: Unbound DNS).
//! - `health`: Reporting: Health settings, reconfigure, RRD reset and CSV export.
//! - `password`: the legacy `system_usermanager_passwordmg.php` page.
//! - `netflow`: `Diagnostics/Api/NetflowController` and `NetworkinsightController`.
//! - `status`: `Core/Api/SystemController` status/dismiss_status (the header's status dot).
//! - `menu`: `Core/Api/MenuController` (`tree`, `search`) over the menu system.

use axum::response::Response;

use super::Request;
use crate::App;

mod dashboard;
mod health;
mod menu;
mod netflow;
mod password;
mod status;
mod unbound;

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    if let Some(response) = menu::answer(app, request).await {
        return Some(response);
    }
    if let Some(response) = status::answer(app, request).await {
        return Some(response);
    }
    if let Some(response) = dashboard::answer(app, request).await {
        return Some(response);
    }
    if let Some(response) = health::answer(app, request).await {
        return Some(response);
    }
    if let Some(response) = password::answer(app, request).await {
        return Some(response);
    }
    if let Some(response) = unbound::answer(app, request).await {
        return Some(response);
    }
    netflow::answer(app, request).await
}
