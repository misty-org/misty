//! Docs, Sheets, Slides and pages: a file opened, edited, undone and saved. The desktop app calls
//! these from its commands and the phone app through [`phone`], so both edit a file the same way.
//! The editors in the app's pages are this crate too, one part at a time (`scripts/build_engines.sh`).

#![recursion_limit = "256"]

#[cfg(feature = "docs")]
#[forbid(unsafe_code)]
#[warn(missing_debug_implementations)]
pub mod docs;
#[cfg(feature = "fonts")]
#[forbid(unsafe_code)]
#[warn(missing_debug_implementations)]
pub mod fonts;
#[cfg(any(feature = "notes-formula", feature = "notes-sheet"))]
pub mod notes;
#[cfg(feature = "phone")]
pub mod phone;
#[cfg(feature = "sheets")]
#[forbid(unsafe_code)]
#[warn(missing_debug_implementations)]
pub mod sheets;
#[cfg(feature = "slides")]
#[forbid(unsafe_code)]
#[warn(missing_debug_implementations)]
pub mod slides;
