use std::collections::BTreeSet;

use crate::sheets::model::{AutoFilter, CellRef, CellValue, Sheet, Workbook};

#[must_use]
pub fn filter_operands(wb: &Workbook, sheet: &Sheet, row: u32, col: u32) -> (String, Option<f64>) {
    match sheet.cells.get(CellRef::new(row, col)) {
        Some(cell) => {
            let num = match cell.value {
                CellValue::Number(n) => Some(n),
                _ => None,
            };
            (crate::sheets::layout::display_text(wb, cell), num)
        }
        None => (String::new(), None),
    }
}

#[must_use]
pub fn row_passes(
    wb: &Workbook,
    sheet: &Sheet,
    filter: &AutoFilter,
    row: u32,
    skip: Option<u32>,
) -> bool {
    filter.rules.iter().all(|(&off, rule)| {
        if Some(off) == skip {
            return true;
        }
        let col = filter.range.start.col.saturating_add(off);
        let (text, num) = filter_operands(wb, sheet, row, col);
        rule.matches(&text, num)
    })
}

fn filters(sheet: &Sheet) -> impl Iterator<Item = &AutoFilter> {
    sheet
        .auto_filter
        .iter()
        .chain(sheet.tables.iter().filter_map(|t| t.auto_filter.as_ref()))
}

#[must_use]
pub fn filter_hidden_rows(wb: &Workbook, sheet: &Sheet) -> BTreeSet<u32> {
    let mut hidden = BTreeSet::new();
    for filter in filters(sheet) {
        if !filter.is_active() {
            continue;
        }
        for row in filter.body_start()..=filter.range.end.row {
            if !row_passes(wb, sheet, filter, row, None) {
                hidden.insert(row);
            }
        }
    }
    hidden
}

pub fn reconcile_filters_after_load(wb: &mut Workbook) {
    for i in 0..wb.sheets.len() {
        let sh = &wb.sheets[i];
        if !filters(sh).any(AutoFilter::is_active) {
            continue;
        }
        let hidden = filter_hidden_rows(wb, sh);
        let sh = &mut wb.sheets[i];
        for row in &hidden {
            sh.hidden_rows.remove(row);
        }
        sh.filter_hidden = hidden;
    }
}
