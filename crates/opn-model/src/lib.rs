//! A slice of the OPNsense model runtime.
//!
//! The engine reads model XML and `config.xml`. Field types it knows how to
//! validate are checked. Every other leaf type is stored as text so a model
//! still loads and round-trips. The core constraint types are checked.
//! Interface, certificate, group, virtual IP, alias, and relation lists are
//! checked when a [`Catalog`] is supplied. Migrations are not implemented.

#![forbid(unsafe_code)]

mod catalog;
mod constraints;
mod fields;
mod model;
mod php;
mod port;
mod xml;

pub use catalog::{Catalog, RelationRow, RelationSource};
pub use model::{
    coverage_dir, php_version, root_attributes, ArrayItem, Bound, Coverage, FieldKind, FieldSpec,
    Issue, Model, NodeKind, NodeSchema, NodeValue,
};
pub use xml::{Document, Element, Node};
pub use php::{strnatcasecmp, zend_sort};

use std::path::Path;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("xml: {0}")]
    Xml(String),
    #[error("model: {0}")]
    Model(String),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
}

impl Model {
    pub fn load_file(path: impl AsRef<Path>) -> Result<Self, Error> {
        let text = std::fs::read_to_string(path)?;
        Self::parse(&text)
    }
}

impl Document {
    pub fn load_file(path: impl AsRef<Path>) -> Result<Self, Error> {
        let text = std::fs::read_to_string(path)?;
        Self::parse(&text)
    }

    pub fn save_file(&self, path: impl AsRef<Path>) -> Result<(), Error> {
        let path = path.as_ref();
        let xml = self.to_xml()?;
        let tmp = path.with_extension("xml.tmp");
        std::fs::write(&tmp, xml)?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    }
}
