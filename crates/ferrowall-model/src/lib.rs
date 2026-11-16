//! OPNsense model definitions and the `config.xml` sections they mount, read and written the
//! way the stock GUI's `Config` and `BaseModel` do.
#![forbid(unsafe_code)]

mod backend;
mod config;
mod definition;
pub mod fields;
mod model;
mod php;
pub mod syslog;
pub mod validation;
mod xml;

pub use backend::Backend;
pub use config::{Config, Revision};
pub use definition::{ModelDefinition, Mount, NodeDefinition, OptionData};
pub use fields::{Context, Field};
pub use model::load_fields;
pub use php::{strnatcasecmp, Pattern};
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
