//! Decks: reading, drawing, editing and saving them, and the sessions the apps hold open.

pub mod export;
pub mod geometry;
pub mod import;
pub mod model;
pub mod ooxml;
pub mod package;
pub mod render;
pub mod style;
pub mod text;
pub mod transaction;
pub mod wasm;

#[cfg(feature = "app")]
#[allow(missing_debug_implementations)]
mod app;
#[cfg(feature = "app")]
pub use app::*;
