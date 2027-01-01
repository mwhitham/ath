//! Athletic Standard: an open, local-first record of an athlete's training and
//! recovery data. SQLite is the live local record. JSON is the complete
//! portable package.
//!
//! Module responsibilities are described in
//! `docs/project/contribute/how-ath-is-built.mdx`.

pub mod assets;
pub mod calculate;
#[cfg(feature = "cli")]
pub mod cli;
pub mod error;
pub mod files;
pub mod follow_up;
pub mod ids;
#[cfg(feature = "cli")]
pub mod import;
pub mod input_policy;
#[cfg(feature = "cli")]
pub mod log;
#[cfg(feature = "cli")]
pub mod mcp;
pub use athleticstandard_core::{access, json, mdx, model, model_enum, model_object};
pub mod package;
#[cfg(feature = "cli")]
pub mod prediction;
pub mod protocol;
#[cfg(feature = "cli")]
pub mod runtime;
pub mod store;
pub mod text;
pub mod view;

pub use error::{Error, Result};

#[cfg(test)]
mod stopped_writes;
