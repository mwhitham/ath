//! Athletic Standard core (D312): the record model and its checks, the JSON
//! rules, the arithmetic of the calculations, and the exact database changes
//! a save needs. It has no file, database, or network access, so the native
//! program, the WebAssembly build, and the phone library run the same code.
//!
//! - `json`: parsing and writing JSON exactly as the format requires.
//! - `model`: every record shape, its checks, and the package model.
//! - `thresholds`: the arithmetic of the threshold methods and the maximum
//!   heart-rate estimates (D320, D322).
//! - `calculate`: calculation settings, methods, receipts, and the reader
//!   interface they read their data through (D326).
//! - `calendar`: calendar days in a time zone.
//! - `assets`: the shipped skill and calculation text.
//! - `engine`: one JSON request in, one answer out; the WebAssembly build's
//!   only entry point.
//! - `save`: the typed rows and child rows a record's current state is
//!   stored as, and the statements that store them.
//! - `limits`: the size and time limits a live provider connection keeps.
//! - `access`: the data categories and the one access filter every place
//!   data leaves the record calls (D339–D348).
//! - `route`: GPS routes as recordings, and the kilometre splits and
//!   elevation gain worked out from them (D349–D351).
//! - `mdx`: the shared text rules of the generated docs pages (D365).

// Every public item needs a description: UniFFI copies it into the Swift and
// Kotlin that Xcode and Android Studio show, and the desktop reads it too.
#![deny(missing_docs)]

pub mod access;
pub mod assets;
pub mod calculate;
pub mod calendar;
pub mod engine;
mod error;
pub mod json;
pub mod limits;
pub mod mdx;
pub mod model;
pub mod route;
pub mod save;
pub mod thresholds;

pub use error::{Error, Result};

#[cfg(feature = "uniffi")]
uniffi::setup_scaffolding!("athleticstandard_core");
