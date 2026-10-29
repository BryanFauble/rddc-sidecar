//! Core of the `rddc-sidecar` tool: model types, detection, generation and
//! validation of RDDC metadata sidecars. Used by the CLI; not a published API.

pub mod artifacts;
pub mod content;
pub mod detect;
pub mod error;
pub mod identifiers;
pub mod model;
pub mod omop_cdm;
pub mod report;
pub(crate) mod store;

pub use error::{Error, Result};
pub mod batch;
pub mod confirm;
pub mod generate;
pub mod ids;
pub mod inspect;
pub mod io;
pub mod manifest;
pub mod notice;
pub mod schema;
pub mod standards;
pub mod validate;
