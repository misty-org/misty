use crate::sheets::formula::stored::ABSOLUTE;
use crate::sheets::formula::{Expr, parse};
use crate::sheets::model::{Cell, CellRef, CellValue, Workbook};

use crate::sheets::layout::display_text;

pub const MAX_SERIES_POINTS: usize = 65_536;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RefStrip {
    pub sheet: usize,
    pub start: CellRef,
    pub end: CellRef,
    pub truncated: usize,
}

impl RefStrip {
    #[must_use]
    pub fn len(&self) -> usize {
        self.rows() * self.width()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    #[must_use]
    pub fn named(&self) -> usize {
        self.len().saturating_add(self.truncated)
    }

    fn rows(&self) -> usize {
        (self.end.row - self.start.row) as usize + 1
    }

    fn width(&self) -> usize {
        (self.end.col - self.start.col) as usize + 1
    }
}

#[must_use]
pub fn ref_strip(wb: &Workbook, default_sheet: usize, reference: &str) -> Option<RefStrip> {
    let expr = parse(reference.trim().trim_start_matches('=')).ok()?;
    let (a, b) = match &expr {
        Expr::Range(a, b) => (a.resolve(ABSOLUTE)?, b.resolve(ABSOLUTE)?),
        Expr::Reference(r) => {
            let one = r.resolve(ABSOLUTE)?;
            (one.clone(), one)
        }
        _ => return None,
    };
    let sheet = match &a.sheet {
        Some(name) => wb
            .sheets
            .iter()
            .position(|s| s.name.eq_ignore_ascii_case(name))?,
        None => default_sheet,
    };
    let (r0, r1) = (a.row.min(b.row), a.row.max(b.row));
    let (c0, c1) = (a.col.min(b.col), a.col.max(b.col));

    let width = u64::from(c1 - c0) + 1;
    let rows = u64::from(r1 - r0) + 1;
    let cap = MAX_SERIES_POINTS as u64;
    let rows_kept = (cap / width).clamp(1, rows);
    let truncated = usize::try_from((rows - rows_kept).saturating_mul(width)).unwrap_or(usize::MAX);

    Some(RefStrip {
        sheet,
        start: CellRef::new(r0, c0),
        end: CellRef::new(r0 + u32::try_from(rows_kept - 1).unwrap_or(0), c1),
        truncated,
    })
}

fn read_strip<T: Clone>(
    wb: &Workbook,
    strip: RefStrip,
    blank: T,
    of: impl Fn(&Workbook, &Cell) -> T,
) -> Vec<T> {
    let mut out = vec![blank; strip.len()];
    let Some(sheet) = wb.sheets.get(strip.sheet) else {
        return out;
    };
    let width = strip.width();
    for (at, cell) in sheet.cells.row_band(strip.start.row, strip.end.row) {
        if at.col < strip.start.col || at.col > strip.end.col {
            continue;
        }
        let i = (at.row - strip.start.row) as usize * width + (at.col - strip.start.col) as usize;
        out[i] = of(wb, cell);
    }
    out
}

#[must_use]
pub fn ref_cells(wb: &Workbook, default_sheet: usize, reference: &str) -> Vec<(usize, CellRef)> {
    let Some(strip) = ref_strip(wb, default_sheet, reference) else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(strip.len());
    for r in strip.start.row..=strip.end.row {
        for c in strip.start.col..=strip.end.col {
            out.push((strip.sheet, CellRef::new(r, c)));
        }
    }
    out
}

#[must_use]
pub fn strip_text(wb: &Workbook, strip: RefStrip) -> Vec<String> {
    read_strip(wb, strip, String::new(), display_text)
}

#[must_use]
pub fn strip_numbers(wb: &Workbook, strip: RefStrip) -> Vec<Option<f64>> {
    read_strip(wb, strip, None, |_, cell| match cell.value {
        CellValue::Number(n) => Some(n),
        CellValue::Bool(b) => Some(if b { 1.0 } else { 0.0 }),
        _ => None,
    })
}

#[must_use]
pub fn ref_text(wb: &Workbook, default_sheet: usize, reference: &str) -> Vec<String> {
    match ref_strip(wb, default_sheet, reference) {
        Some(strip) => strip_text(wb, strip),
        None => Vec::new(),
    }
}

#[must_use]
pub fn ref_numbers(wb: &Workbook, default_sheet: usize, reference: &str) -> Vec<Option<f64>> {
    match ref_strip(wb, default_sheet, reference) {
        Some(strip) => strip_numbers(wb, strip),
        None => Vec::new(),
    }
}
