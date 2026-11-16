//! OPNsense model definitions and the `config.xml` sections they mount, read and written the
//! way the stock GUI's `Config` and `BaseModel` do.
#![forbid(unsafe_code)]

mod config;
mod definition;
mod php;
pub mod syslog;
mod xml;

pub use config::{Config, Revision};
pub use definition::{ModelDefinition, Mount, NodeDefinition, OptionData};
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
