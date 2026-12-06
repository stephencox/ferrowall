//! OPNsense model definitions and the `config.xml` sections they mount, read and written the
//! way the stock GUI's `Config` and `BaseModel` do.
//!
//! A request reads `config.xml` with [`Config::open`], loads the models it needs with
//! [`ModelDefinition::load`] and [`Model::load`] in a [`Context`], changes them, and writes
//! them back with [`Model::serialize_to_config`] and [`Config::save`].
//!
//! The field classes of OPNsense's own modules (`OPNsense\Firewall\FieldTypes\...`) are
//! ported with their area. Until then a model that uses one fails to load, naming the class.
#![forbid(unsafe_code)]

pub mod acl;
pub mod api_key;
pub mod autoconf;
mod backend;
pub mod captiveportal;
mod config;
pub mod config_maintenance;
mod constraints;
mod definition;
pub mod dhcrelay;
pub mod dnsmasq;
pub mod fields;
pub mod filter_inc;
pub mod firewall;
pub mod gettext;
pub mod idassoc;
pub mod ids;
pub mod initial_setup;
pub mod interfaces;
pub mod interfaces_inc;
pub mod ipsec;
pub mod json;
pub mod kea;
pub mod legacy_config;
mod model;
mod model_rules;
pub mod monit;
pub mod netflow;
pub mod network_interface;
pub mod openvpn;
mod php;
pub mod radvd;
pub mod routing;
pub mod syslog;
pub mod trafficshaper;
pub mod trust;
pub mod unbound;
pub mod validation;
pub mod wireguard;
mod xml;

pub use backend::Backend;
pub use config::{Config, Revision};
pub use definition::{ModelDefinition, Mount, NodeDefinition, OptionData};
pub use fields::{Context, Field};
pub use model::{InstalledModels, Model, ModelSource};
pub use php::{
    base64_decode_strict, compare_keys, generate_uuid, intval, is_link_local, is_numeric,
    serialize, sprintf, strnatcasecmp, strnatcmp, unserialize, Pattern,
};
pub use xml::{Document, Element, Node};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Xml(String),
    #[error("{0}")]
    Model(String),
    #[error("{0}")]
    Validation(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}
