//! Athletic Standard core (D312): the record model and its checks, the JSON
//! rules, the arithmetic of the calculations, and the exact database changes
//! a save needs. It has no file, database, or network access, so the native
//! program and the WebAssembly build run the same code.
//!
//! - `json`: parsing and writing JSON exactly as the format requires.
//! - `model`: every record shape, its checks, and the package model.
//! - `thresholds`: the arithmetic of the threshold methods and the maximum
//!   heart-rate estimates (D320, D322).
//! - `engine`: one JSON request in, one answer out; the WebAssembly build's
//!   only entry point.
//! - `save`: the typed rows and child rows a record's current state is
//!   stored as, and the statements that store them.

pub mod engine;
pub mod json;
pub mod model;
pub mod save;
pub mod thresholds;
