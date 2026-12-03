//! Twins of `models/OPNsense/Base/Menu/`: the menu built from the installed `Menu.xml` files,
//! and the `Menu/Menu.php` collectors that add items from the config.

mod core;
mod firewall;
mod interfaces;
mod menu_item;
mod menu_system;

pub(crate) use core::favorites;
pub use menu_item::{Entry, MenuItem};
pub use menu_system::MenuSystem;
