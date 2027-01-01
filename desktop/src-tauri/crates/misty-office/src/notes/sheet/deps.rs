// SPDX-License-Identifier: Apache-2.0

use std::collections::{BTreeSet, HashMap, HashSet};

use crate::sheets::formula::Expr;
use crate::sheets::model::{CellRef, Workbook};

pub(crate) type Key = (usize, u32, u32);
type Block = (usize, u32, u32, u32, u32);

const BAND: u32 = 256;
const MAX_BANDS: u32 = 8;

#[derive(Debug, Default)]
pub(crate) struct Deps {
    direct: HashMap<Key, Vec<Key>>,
    reads: HashMap<Key, Vec<Block>>,
    bands: HashMap<(usize, u32), Vec<Key>>,
    tall: Vec<Key>,
    always: BTreeSet<Key>,
}

impl Deps {
    pub(crate) fn build(wb: &Workbook, cells: impl Iterator<Item = Key>) -> Self {
        let mut d = Deps::default();
        for k in cells {
            d.add(wb, k);
        }
        d
    }

    pub(crate) fn repoint(&mut self, wb: &Workbook, cell: Key) {
        self.remove(cell);
        self.add(wb, cell);
    }

    fn add(&mut self, wb: &Workbook, cell: Key) {
        let at = CellRef {
            row: cell.1,
            col: cell.2,
        };
        let Some(expr) = wb
            .sheets
            .get(cell.0)
            .and_then(|s| s.cells.get(at))
            .and_then(|c| c.formula)
            .and_then(|h| wb.formula(h))
        else {
            return;
        };
        if !plain(expr, wb) {
            self.always.insert(cell);
        }
        let blocks = crate::sheets::eval::precedents_of(wb, cell.0, at);
        for &(s, r0, c0, r1, c1) in &blocks {
            if r0 == r1 && c0 == c1 {
                self.direct.entry((s, r0, c0)).or_default().push(cell);
            } else if let Some(bands) = bands(r0, r1) {
                for b in bands {
                    self.bands.entry((s, b)).or_default().push(cell);
                }
            } else {
                self.tall.push(cell);
            }
        }
        if !blocks.is_empty() {
            self.reads.insert(cell, blocks);
        }
    }

    fn remove(&mut self, cell: Key) {
        self.always.remove(&cell);
        let Some(blocks) = self.reads.remove(&cell) else {
            return;
        };
        for (s, r0, c0, r1, c1) in blocks {
            if r0 == r1 && c0 == c1 {
                if let Some(v) = self.direct.get_mut(&(s, r0, c0)) {
                    v.retain(|&d| d != cell);
                }
            } else if let Some(bands) = bands(r0, r1) {
                for b in bands {
                    if let Some(v) = self.bands.get_mut(&(s, b)) {
                        v.retain(|&d| d != cell);
                    }
                }
            } else {
                self.tall.retain(|&d| d != cell);
            }
        }
    }

    pub(crate) fn affected(&self, changed: &[Key]) -> HashSet<Key> {
        let mut out: HashSet<Key> = HashSet::new();
        let mut work: Vec<Key> = Vec::new();
        for &k in changed.iter().chain(self.always.iter()) {
            if out.insert(k) {
                work.push(k);
            }
        }
        while let Some(x) = work.pop() {
            if let Some(ds) = self.direct.get(&x) {
                for &d in ds {
                    if out.insert(d) {
                        work.push(d);
                    }
                }
            }
            let bucket = self
                .bands
                .get(&(x.0, x.1 / BAND))
                .map_or(&[][..], Vec::as_slice);
            for &d in bucket.iter().chain(self.tall.iter()) {
                if out.contains(&d) {
                    continue;
                }
                let covers = self.reads.get(&d).is_some_and(|bs| {
                    bs.iter().any(|&(s, r0, c0, r1, c1)| {
                        s == x.0 && (r0..=r1).contains(&x.1) && (c0..=c1).contains(&x.2)
                    })
                });
                if covers {
                    out.insert(d);
                    work.push(d);
                }
            }
        }
        out
    }
}

fn bands(r0: u32, r1: u32) -> Option<std::ops::RangeInclusive<u32>> {
    let (lo, hi) = (r0 / BAND, r1 / BAND);
    (hi - lo < MAX_BANDS).then_some(lo..=hi)
}

fn plain(e: &Expr, wb: &Workbook) -> bool {
    match e {
        Expr::Number(_)
        | Expr::Bool(_)
        | Expr::Text(_)
        | Expr::Error(_)
        | Expr::Empty
        | Expr::Array(_)
        | Expr::Reference(_) => true,
        Expr::Range(a, b) => {
            !(a.row_implicit || b.row_implicit || a.col_implicit || b.col_implicit)
        }
        Expr::Unary { operand, .. } => plain(operand, wb),
        Expr::Binary { left, right, .. } => plain(left, wb) && plain(right, wb),
        Expr::Function { name, args } => {
            !matches!(
                name.as_str(),
                "TODAY" | "NOW" | "RAND" | "RANDBETWEEN" | "RANDARRAY" | "INDIRECT" | "OFFSET"
            ) && wb.custom.spec(name).is_none()
                && args.iter().all(|a| plain(a, wb))
        }
        _ => false,
    }
}
