// SPDX-License-Identifier: Apache-2.0

//! Creates blank documents for the desktop app.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

mod blank;
mod document;

pub use document::{Document, Error, Format, SaveMode};
