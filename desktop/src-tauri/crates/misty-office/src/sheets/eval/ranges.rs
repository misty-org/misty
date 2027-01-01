use crate::sheets::formula::stored::{Origin, StoredRef};
use crate::sheets::model::Sheet;

#[must_use]
pub fn range_bounds(
    sheet: &Sheet,
    a: &StoredRef,
    b: &StoredRef,
    origin: Origin,
) -> (u32, u32, u32, u32) {
    let (a, b) = match (a.resolve(origin), b.resolve(origin)) {
        (Some(a), Some(b)) => (a, b),
        _ => return (0, 0, 0, 0),
    };
    let (mut r0, mut r1) = (a.row.min(b.row), a.row.max(b.row));
    let (mut c0, mut c1) = (a.col.min(b.col), a.col.max(b.col));

    if a.row_implicit || b.row_implicit {
        r0 = 0;
        r1 = sheet.cells.last_row().unwrap_or(0);
    }
    if a.col_implicit || b.col_implicit {
        c0 = 0;
        c1 = sheet.cells.last_col_in_rows(r0, r1).unwrap_or(0);
    }
    (r0, c0, r1, c1)
}

#[must_use]
pub fn is_open(a: &StoredRef, b: &StoredRef) -> bool {
    a.row_implicit || b.row_implicit || a.col_implicit || b.col_implicit
}
