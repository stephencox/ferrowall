//! The update guard (spec: "Version mismatch"): the checksums of the OPNsense files each
//! release was verified with, what has changed on the installed box since, and which pages
//! stand on changed files and so are read-only in ferrowall.

pub mod manifest;
pub mod pages;
pub mod state;
