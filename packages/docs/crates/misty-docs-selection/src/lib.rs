// SPDX-License-Identifier: Apache-2.0

//! Validated logical caret, text-range and table-cell-range state for Misty Docs
//! sessions.
//!
//! Two selection kinds live here, because both have to be transformed the same
//! way when OT lands (ADR-033, `docs/107`): [`TextSelection`], a directed pair of
//! logical text positions, and [`TableCellSelection`], a rectangular block of
//! table cells derived from an anchor cell and a focus cell.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

use std::error::Error;
use std::fmt;

use misty_docs_model::NodeId;

pub mod table_cells;

pub use table_cells::{CellRange, CellSelectionError, TableCellSelection, cell_grid_start};
// Its own line so parallel lanes do not collide in the sorted block above.
pub use table_cells::{CellMerge, cell_merge};
