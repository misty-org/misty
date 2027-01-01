use std::collections::VecDeque;

use crate::sheets::formula::Expr;
use serde::{Deserialize, Serialize};

use crate::sheets::model::error::ModelError;
use crate::sheets::model::store::CellStore;
use crate::sheets::model::workbook::{SCHEMA_VERSION, SnapshotLimits, Workbook};

#[derive(Serialize, Deserialize)]
enum Part {
    Header(Box<Workbook>),
    Formulas(Vec<Expr>),
    Cells { sheet: usize, cells: CellStore },
    End { formulas: u64, cells: u64 },
}

#[derive(Debug)]
pub struct TransferWriter {
    header: Option<Workbook>,
    formulas: VecDeque<Expr>,
    sheets: Vec<CellStore>,
    sheet: usize,
    sent_formulas: u64,
    sent_cells: u64,
    total: u64,
    done: bool,
}

impl TransferWriter {
    pub fn new(mut workbook: Workbook) -> Self {
        let formulas: VecDeque<Expr> = std::mem::take(&mut workbook.formulas).into();
        let sheets: Vec<CellStore> = workbook
            .sheets
            .iter_mut()
            .map(|s| std::mem::take(&mut s.cells))
            .collect();
        let total = formulas.len() as u64 + sheets.iter().map(|s| s.len() as u64).sum::<u64>();
        Self {
            header: Some(workbook),
            formulas,
            sheets,
            sheet: 0,
            sent_formulas: 0,
            sent_cells: 0,
            total,
            done: false,
        }
    }

    #[must_use]
    pub fn total_items(&self) -> u64 {
        self.total
    }

    #[must_use]
    pub fn sent_items(&self) -> u64 {
        self.sent_formulas + self.sent_cells
    }

    pub fn next_part(&mut self, max_items: usize) -> Result<Option<Vec<u8>>, ModelError> {
        let max = max_items.max(1);
        if let Some(header) = self.header.take() {
            return Ok(Some(serde_json::to_vec(&Part::Header(Box::new(header)))?));
        }
        if !self.formulas.is_empty() {
            let n = max.min(self.formulas.len());
            let run: Vec<Expr> = self.formulas.drain(..n).collect();
            self.sent_formulas += n as u64;
            return Ok(Some(serde_json::to_vec(&Part::Formulas(run))?));
        }
        while self.sheet < self.sheets.len() {
            let store = &mut self.sheets[self.sheet];
            if store.is_empty() {
                self.sheet += 1;
                continue;
            }
            let cells = store.split_first(max);
            self.sent_cells += cells.len() as u64;
            let part = Part::Cells {
                sheet: self.sheet,
                cells,
            };
            return Ok(Some(serde_json::to_vec(&part)?));
        }
        if self.done {
            return Ok(None);
        }
        self.done = true;
        Ok(Some(serde_json::to_vec(&Part::End {
            formulas: self.sent_formulas,
            cells: self.sent_cells,
        })?))
    }
}

#[derive(Debug)]
pub struct TransferReader {
    workbook: Option<Workbook>,
    limits: SnapshotLimits,
    bytes: u64,
    cells: u64,
    formulas: u64,
    sheet: usize,
    ended: bool,
}

const OUT_OF_ORDER: ModelError = ModelError::Invariant("transfer part out of order");

impl TransferReader {
    #[must_use]
    pub fn new(limits: SnapshotLimits) -> Self {
        Self {
            workbook: None,
            limits,
            bytes: 0,
            cells: 0,
            formulas: 0,
            sheet: 0,
            ended: false,
        }
    }

    pub fn push(&mut self, part: &[u8]) -> Result<(), ModelError> {
        if self.ended {
            return Err(OUT_OF_ORDER);
        }
        self.bytes = self.bytes.saturating_add(part.len() as u64);
        if self.bytes > self.limits.max_bytes {
            return Err(ModelError::SnapshotTooLarge {
                what: "bytes",
                limit: self.limits.max_bytes,
                asked: self.bytes,
            });
        }
        match serde_json::from_slice::<Part>(part)? {
            Part::Header(header) => {
                if self.workbook.is_some() {
                    return Err(OUT_OF_ORDER);
                }
                if header.schema_version != SCHEMA_VERSION {
                    return Err(ModelError::Invariant("unsupported schema version"));
                }
                if !header.formulas.is_empty() || header.sheets.iter().any(|s| !s.cells.is_empty())
                {
                    return Err(ModelError::Invariant("transfer header carries cells"));
                }
                self.workbook = Some(*header);
            }
            Part::Formulas(run) => {
                let wb = self.workbook.as_mut().ok_or(OUT_OF_ORDER)?;
                if self.cells > 0 {
                    return Err(OUT_OF_ORDER);
                }
                self.formulas += run.len() as u64;
                wb.formulas.extend(run);
            }
            Part::Cells { sheet, cells } => {
                let wb = self.workbook.as_mut().ok_or(OUT_OF_ORDER)?;
                if sheet < self.sheet || sheet >= wb.sheets.len() {
                    return Err(OUT_OF_ORDER);
                }
                self.sheet = sheet;
                self.cells += cells.len() as u64;
                if self.cells > self.limits.max_populated_cells as u64 {
                    return Err(ModelError::SnapshotTooLarge {
                        what: "populated cells",
                        limit: self.limits.max_populated_cells as u64,
                        asked: self.cells,
                    });
                }
                for (_, cell) in cells.iter() {
                    wb.validate_cell(cell)?;
                }
                let store = &mut wb.sheets[sheet].cells;
                if let (Some((_, last)), Some((first, _))) = (store.bounds(), cells.bounds())
                    && first <= last
                {
                    return Err(OUT_OF_ORDER);
                }
                store.absorb(cells);
            }
            Part::End { formulas, cells } => {
                if self.workbook.is_none() || formulas != self.formulas || cells != self.cells {
                    return Err(ModelError::Invariant("transfer cut short"));
                }
                self.ended = true;
            }
        }
        Ok(())
    }

    #[must_use]
    pub fn received_items(&self) -> u64 {
        self.formulas + self.cells
    }

    pub fn finish(self) -> Result<Workbook, ModelError> {
        if !self.ended {
            return Err(ModelError::Invariant("transfer cut short"));
        }
        let mut workbook = self.workbook.ok_or(OUT_OF_ORDER)?;
        workbook.reindex_formulas();
        workbook.validate_shape()?;
        Ok(workbook)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sheets::formula::parse;
    use crate::sheets::model::{Cell, CellRef, CellValue, Id, Sheet, SheetId};

    fn sample(rows: u32) -> Workbook {
        let mut wb = Workbook::new(Id::from_parts(1, 1));
        for s in 0..2u64 {
            let mut sheet = Sheet::new(SheetId(Id::from_parts(2, s + 1)), format!("S{s}"));
            for r in 0..rows {
                let text = wb.intern_string(&format!("t{r}"));
                sheet.cells.set(
                    CellRef::new(r, 0),
                    Cell::value(CellValue::Number(f64::from(r) * 0.1)),
                );
                sheet.cells.set(
                    CellRef::new(r, 1),
                    Cell::value(CellValue::SharedString(text)),
                );
                let expr = parse(&format!("A{}*2+{}", r + 1, r % 7)).unwrap();
                let handle =
                    wb.store_formula_at(expr, crate::sheets::formula::stored::Origin::at(r, 2));
                let mut cell = Cell::value(CellValue::Number(f64::from(r)));
                cell.formula = Some(handle);
                sheet.cells.set(CellRef::new(r, 2), cell);
            }
            for (id, headers) in [(1, 1), (2, 0)] {
                sheet.tables.push(crate::sheets::model::Table {
                    id: id + 10 * s as u32,
                    name: format!("T{s}_{id}"),
                    display_name: format!("T{s}_{id}"),
                    range: crate::sheets::model::CellRange {
                        start: CellRef::new(0, 4 * id),
                        end: CellRef::new(5, 4 * id),
                    },
                    header_row_count: headers,
                    totals_row_count: 0,
                    columns: vec![crate::sheets::model::TableColumn {
                        id: 1,
                        name: "C".to_owned(),
                        totals_row_function: None,
                        totals_row_label: None,
                        calculated_column_formula: None,
                        totals_row_formula: None,
                    }],
                    auto_filter: None,
                    style: Default::default(),
                    attrs: Default::default(),
                });
            }
            wb.sheets.push(sheet);
        }
        wb
    }

    #[test]
    fn a_table_keeps_its_header_row() {
        let wb = sample(3);
        let got = receive(&send(wb.clone(), 100)).unwrap();
        let counts = |w: &Workbook| -> Vec<u32> {
            w.sheets
                .iter()
                .flat_map(|s| s.tables.iter().map(|t| t.header_row_count))
                .collect()
        };
        assert_eq!(counts(&got), vec![1, 0, 1, 0]);
        let snap = Workbook::from_snapshot(&wb.to_snapshot().unwrap()).unwrap();
        assert_eq!(counts(&snap), vec![1, 0, 1, 0]);
    }

    fn send(wb: Workbook, max: usize) -> Vec<Vec<u8>> {
        let mut w = TransferWriter::new(wb);
        let mut parts = Vec::new();
        while let Some(p) = w.next_part(max).unwrap() {
            parts.push(p);
        }
        parts
    }

    fn receive(parts: &[Vec<u8>]) -> Result<Workbook, ModelError> {
        let mut r = TransferReader::new(SnapshotLimits::default());
        for p in parts {
            r.push(p)?;
        }
        r.finish()
    }

    #[test]
    fn a_transfer_reproduces_the_workbook() {
        let wb = sample(300);
        let want = String::from_utf8(wb.to_snapshot().unwrap()).unwrap();
        for max in [1, 7, 64, 100_000] {
            let parts = send(wb.clone(), max);
            let got = receive(&parts).unwrap();
            let got_snapshot = String::from_utf8(got.to_snapshot().unwrap()).unwrap();
            assert_eq!(got_snapshot, want, "part size {max}");
            let mut got = got;
            let before = got.formulas.len();
            got.store_formula(got.formulas[0].clone());
            assert_eq!(got.formulas.len(), before, "part size {max}");
        }
    }

    #[test]
    fn parts_hold_at_most_the_asked_number_of_items() {
        let wb = sample(100);
        let mut w = TransferWriter::new(wb);
        assert_eq!(w.total_items(), w.formulas.len() as u64 + 600);
        let mut n = 0;
        while let Some(p) = w.next_part(16).unwrap() {
            n += 1;
            match serde_json::from_slice::<Part>(&p).unwrap() {
                Part::Formulas(f) => assert!(f.len() <= 16),
                Part::Cells { cells, .. } => assert!(cells.len() <= 16),
                _ => {}
            }
        }
        assert!(n > 600 / 16);
    }

    #[test]
    fn a_truncated_transfer_is_refused() {
        let parts = send(sample(50), 10);
        let err = receive(&parts[..parts.len() - 2]).expect_err("refused");
        assert!(err.to_string().contains("cut short"), "{err}");
        let err = receive(&parts[..parts.len() - 1]).expect_err("refused");
        assert!(err.to_string().contains("cut short"), "{err}");
        let mut gapped = parts.clone();
        gapped.remove(parts.len() - 2);
        let err = receive(&gapped).expect_err("refused");
        assert!(err.to_string().contains("cut short"), "{err}");
    }

    #[test]
    fn parts_out_of_order_are_refused() {
        let parts = send(sample(50), 10);
        let mut r = TransferReader::new(SnapshotLimits::default());
        assert!(r.push(&parts[1]).is_err(), "a part before the header");

        let mut r = TransferReader::new(SnapshotLimits::default());
        r.push(&parts[0]).unwrap();
        assert!(r.push(&parts[0]).is_err(), "a second header");

        let first_cells = parts
            .iter()
            .position(|p| {
                matches!(
                    serde_json::from_slice::<Part>(p).unwrap(),
                    Part::Cells { .. }
                )
            })
            .unwrap();
        let mut r = TransferReader::new(SnapshotLimits::default());
        for p in &parts[..=first_cells] {
            r.push(p).unwrap();
        }
        assert!(r.push(&parts[first_cells]).is_err(), "a rewound cell part");
    }

    #[test]
    fn the_snapshot_limits_hold() {
        let parts = send(sample(50), 10);
        let mut r = TransferReader::new(SnapshotLimits {
            max_bytes: u64::MAX,
            max_populated_cells: 120,
        });
        let err = parts
            .iter()
            .try_for_each(|p| r.push(p))
            .expect_err("refused");
        assert!(
            matches!(
                err,
                ModelError::SnapshotTooLarge {
                    what: "populated cells",
                    ..
                }
            ),
            "{err}"
        );

        let mut r = TransferReader::new(SnapshotLimits {
            max_bytes: 64,
            max_populated_cells: usize::MAX,
        });
        let err = r.push(&parts[0]).expect_err("refused");
        assert!(
            matches!(err, ModelError::SnapshotTooLarge { what: "bytes", .. }),
            "{err}"
        );
    }

    #[test]
    fn a_dangling_cell_is_refused() {
        let mut wb = sample(5);
        wb.sheets[0].cells.set(
            CellRef::new(99, 0),
            Cell::value(CellValue::SharedString(crate::sheets::model::StringId(
                std::num::NonZero::new(9_999).unwrap(),
            ))),
        );
        let parts = send(wb, 1000);
        let err = receive(&parts).expect_err("refused");
        assert!(err.to_string().contains("dangling string"), "{err}");
    }
}
