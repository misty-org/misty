use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::sheets::model::cell::Cell;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CellRef {
    pub row: u32,
    pub col: u32,
}

pub const GRID_MAX_ROW: u32 = (1 << 20) - 1;
pub const GRID_MAX_COL: u32 = (1 << 14) - 1;

impl CellRef {
    pub fn new(row: u32, col: u32) -> Self {
        Self { row, col }
    }

    #[must_use]
    pub fn in_grid(&self) -> bool {
        self.row <= GRID_MAX_ROW && self.col <= GRID_MAX_COL
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CellRange {
    pub start: CellRef,
    pub end: CellRef,
}

impl CellRange {
    pub fn new(a: CellRef, b: CellRef) -> Self {
        Self {
            start: CellRef::new(a.row.min(b.row), a.col.min(b.col)),
            end: CellRef::new(a.row.max(b.row), a.col.max(b.col)),
        }
    }

    #[must_use]
    pub fn in_grid(&self) -> bool {
        self.start.in_grid() && self.end.in_grid()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct StoredCell {
    row: u32,
    col: u32,
    cell: Cell,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(from = "Vec<StoredCell>", into = "Vec<StoredCell>")]
pub struct CellStore {
    cells: BTreeMap<CellRef, Cell>,
}

impl CellStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.cells.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    pub fn get(&self, at: CellRef) -> Option<&Cell> {
        self.cells.get(&at)
    }

    pub fn set(&mut self, at: CellRef, cell: Cell) {
        if cell.is_blank() {
            self.cells.remove(&at);
        } else {
            self.cells.insert(at, cell);
        }
    }

    pub fn clear(&mut self, at: CellRef) -> Option<Cell> {
        self.cells.remove(&at)
    }

    pub(crate) fn split_first(&mut self, n: usize) -> CellStore {
        if n >= self.cells.len() {
            return std::mem::take(self);
        }
        let Some(at) = self.cells.keys().nth(n).copied() else {
            return std::mem::take(self);
        };
        let rest = self.cells.split_off(&at);
        CellStore {
            cells: std::mem::replace(&mut self.cells, rest),
        }
    }

    pub(crate) fn bounds(&self) -> Option<(CellRef, CellRef)> {
        Some((*self.cells.keys().next()?, *self.cells.keys().next_back()?))
    }

    pub(crate) fn absorb(&mut self, mut other: CellStore) {
        self.cells.append(&mut other.cells);
    }

    pub fn iter(&self) -> impl Iterator<Item = (CellRef, &Cell)> {
        self.cells.iter().map(|(r, c)| (*r, c))
    }

    #[must_use]
    pub fn last_row(&self) -> Option<u32> {
        self.cells.keys().next_back().map(|at| at.row)
    }

    #[must_use]
    pub fn last_col_in_rows(&self, first_row: u32, last_row: u32) -> Option<u32> {
        self.row_band(first_row, last_row)
            .map(|(at, _)| at.col)
            .max()
    }

    pub fn row_band(
        &self,
        first_row: u32,
        last_row: u32,
    ) -> impl Iterator<Item = (CellRef, &Cell)> {
        let start = CellRef::new(first_row, 0);
        let end = CellRef::new(last_row.saturating_add(1), 0);
        self.cells.range(start..end).map(|(r, c)| (*r, c))
    }
}

impl From<Vec<StoredCell>> for CellStore {
    fn from(entries: Vec<StoredCell>) -> Self {
        let mut cells = BTreeMap::new();
        for entry in entries {
            let at = CellRef::new(entry.row, entry.col);
            if !entry.cell.is_blank() {
                cells.insert(at, entry.cell);
            }
        }
        Self { cells }
    }
}

impl From<CellStore> for Vec<StoredCell> {
    fn from(store: CellStore) -> Self {
        store
            .cells
            .into_iter()
            .map(|(at, cell)| StoredCell {
                row: at.row,
                col: at.col,
                cell,
            })
            .collect()
    }
}
