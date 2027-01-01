use crate::sheets::model::Sheet;

use crate::sheets::layout::axis::Axis;

pub const DEFAULT_COL_WIDTH: i64 = 960;
pub const DEFAULT_ROW_HEIGHT: i64 = 300;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GridGeometry {
    pub columns: Axis,
    pub rows: Axis,
}

impl Default for GridGeometry {
    fn default() -> Self {
        Self {
            columns: Axis::uniform(DEFAULT_COL_WIDTH),
            rows: Axis::uniform(DEFAULT_ROW_HEIGHT),
        }
    }
}

impl GridGeometry {
    pub fn for_sheet(sheet: &Sheet) -> Self {
        let col_default = sheet.columns.default.unwrap_or(DEFAULT_COL_WIDTH);
        let row_default = sheet.rows.default.unwrap_or(DEFAULT_ROW_HEIGHT);
        let cols = sheet
            .columns
            .sizes
            .iter()
            .map(|(&k, &v)| (k, v))
            .chain(sheet.hidden_cols.iter().map(|&c| (c, 0)));
        let rows = sheet
            .rows
            .sizes
            .iter()
            .map(|(&k, &v)| (k, v))
            .chain(sheet.hidden_rows.iter().map(|&r| (r, 0)))
            .chain(sheet.filter_hidden.iter().map(|&r| (r, 0)));
        Self {
            columns: Axis::with_sizes(col_default, cols),
            rows: Axis::with_sizes(row_default, rows),
        }
    }
}
