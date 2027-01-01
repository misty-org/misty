use std::collections::{HashMap, HashSet};

use crate::sheets::formula::Expr;
use crate::sheets::formula::stored::{Origin, StoredRef};
use crate::sheets::model::{CellRef, Workbook};

pub(crate) type CellKey = (usize, u32, u32);

#[derive(PartialEq, Eq, PartialOrd, Ord, Debug, Clone)]
struct RangeEdge {
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
    dependent: CellKey,
}

const BAND_ROWS: u32 = 256;

const MAX_BANDS_PER_EDGE: u32 = 8;

const fn band_of(row: u32) -> u32 {
    row / BAND_ROWS
}

impl RangeEdge {
    fn bands(&self) -> Option<std::ops::RangeInclusive<u32>> {
        let (lo, hi) = (band_of(self.r0), band_of(self.r1));
        if hi.saturating_sub(lo).saturating_add(1) > MAX_BANDS_PER_EDGE {
            return None;
        }
        Some(lo..=hi)
    }

    const fn covers(&self, sheet: usize, row: u32, col: u32) -> bool {
        self.sheet == sheet && row >= self.r0 && row <= self.r1 && col >= self.c0 && col <= self.c1
    }
}

#[derive(Debug)]
pub(crate) struct Precedents {
    direct: HashMap<CellKey, Vec<CellKey>>,
    ranges: Vec<RangeEdge>,
    bands: HashMap<(usize, u32), Vec<usize>>,
    tall: Vec<usize>,
    name_users: Vec<CellKey>,
    outgoing: HashMap<CellKey, Node>,
}

#[derive(Debug, Default)]
struct Node {
    reads: Vec<CellKey>,
    spans: Vec<usize>,
    uses_name: bool,
}

impl Precedents {
    pub(crate) fn build(workbook: &Workbook) -> Self {
        let mut this = Self {
            direct: HashMap::new(),
            ranges: Vec::new(),
            bands: HashMap::new(),
            tall: Vec::new(),
            name_users: Vec::new(),
            outgoing: HashMap::new(),
        };
        for (sheet_index, sheet) in workbook.sheets.iter().enumerate() {
            for (at, _) in sheet.cells.iter() {
                this.attach(workbook, (sheet_index, at.row, at.col));
            }
        }
        this
    }

    fn index(&mut self, slot: usize) {
        match self.ranges[slot].bands() {
            Some(bands) => {
                let sheet = self.ranges[slot].sheet;
                for band in bands {
                    self.bands.entry((sheet, band)).or_default().push(slot);
                }
            }
            None => self.tall.push(slot),
        }
    }

    fn unindex(&mut self, slot: usize) {
        match self.ranges[slot].bands() {
            Some(bands) => {
                let sheet = self.ranges[slot].sheet;
                for band in bands {
                    if let Some(bucket) = self.bands.get_mut(&(sheet, band))
                        && let Some(i) = bucket.iter().position(|&s| s == slot)
                    {
                        bucket.swap_remove(i);
                    }
                }
            }
            None => {
                if let Some(i) = self.tall.iter().position(|&s| s == slot) {
                    self.tall.swap_remove(i);
                }
            }
        }
    }

    pub(crate) fn repoint(&mut self, workbook: &Workbook, cell: CellKey) {
        self.detach(cell);
        self.attach(workbook, cell);
    }

    fn attach(&mut self, workbook: &Workbook, cell: CellKey) {
        let (sheet_index, row, col) = cell;
        let Some(expr) = workbook
            .sheets
            .get(sheet_index)
            .and_then(|s| s.cells.get(CellRef::new(row, col)))
            .and_then(|c| c.formula)
            .and_then(|handle| workbook.formula(handle))
        else {
            return;
        };

        let (direct, ranges) = (&mut self.direct, &mut self.ranges);
        let (mut reads, mut spans) = (Vec::new(), Vec::new());
        let mut uses_name = false;
        collect_precedents(
            expr,
            Origin::at(cell.1, cell.2),
            sheet_index,
            workbook,
            &mut |p| {
                direct.entry(p).or_default().push(cell);
                reads.push(p);
            },
            &mut |sheet, r0, c0, r1, c1| {
                spans.push(ranges.len());
                ranges.push(RangeEdge {
                    sheet,
                    r0,
                    c0,
                    r1,
                    c1,
                    dependent: cell,
                });
            },
            &mut uses_name,
        );
        for &slot in &spans {
            self.index(slot);
        }
        if uses_name {
            self.name_users.push(cell);
        }
        if !reads.is_empty() || !spans.is_empty() || uses_name {
            self.outgoing.insert(
                cell,
                Node {
                    reads,
                    spans,
                    uses_name,
                },
            );
        }
    }

    fn detach(&mut self, cell: CellKey) {
        let Some(node) = self.outgoing.remove(&cell) else {
            return;
        };

        for p in node.reads {
            if let Some(dependents) = self.direct.get_mut(&p) {
                if let Some(i) = dependents.iter().position(|&d| d == cell) {
                    dependents.swap_remove(i);
                }
                if dependents.is_empty() {
                    self.direct.remove(&p);
                }
            }
        }

        let mut spans = node.spans;
        spans.sort_unstable_by(|a, b| b.cmp(a));
        for slot in spans {
            let vacated = self.ranges.len() - 1;
            self.unindex(slot);
            if vacated != slot {
                self.unindex(vacated);
            }
            self.ranges.swap_remove(slot);
            if vacated != slot {
                self.index(slot);
                let owner = self.ranges[slot].dependent;
                debug_assert_ne!(owner, cell, "a detached cell cannot own a moved edge");
                if let Some(s) = self
                    .outgoing
                    .get_mut(&owner)
                    .and_then(|n| n.spans.iter_mut().find(|s| **s == vacated))
                {
                    *s = slot;
                }
            }
        }

        if node.uses_name
            && let Some(i) = self.name_users.iter().position(|&d| d == cell)
        {
            self.name_users.swap_remove(i);
        }
    }
}

pub(crate) fn dirty_set(workbook: &Workbook, changed: &[CellKey]) -> HashSet<CellKey> {
    dirty_from(&Precedents::build(workbook), workbook, changed)
}

pub(crate) fn dirty_from(
    graph: &Precedents,
    workbook: &Workbook,
    changed: &[CellKey],
) -> HashSet<CellKey> {
    let Precedents {
        direct,
        ranges,
        bands,
        tall,
        name_users,
        ..
    } = graph;

    let is_formula = |k: CellKey| {
        workbook
            .sheets
            .get(k.0)
            .and_then(|s| s.cells.get(crate::sheets::model::CellRef::new(k.1, k.2)))
            .is_some_and(|c| c.formula.is_some())
    };

    let mut dirty: HashSet<CellKey> = HashSet::new();
    let mut work: Vec<CellKey> = Vec::new();
    for &c in changed {
        work.push(c);
        if is_formula(c) {
            dirty.insert(c);
        }
    }
    for &n in name_users {
        if dirty.insert(n) {
            work.push(n);
        }
    }

    while let Some(x) = work.pop() {
        if let Some(deps) = direct.get(&x) {
            for &d in deps {
                if dirty.insert(d) {
                    work.push(d);
                }
            }
        }
        let bucket = bands
            .get(&(x.0, band_of(x.1)))
            .map_or(&[][..], Vec::as_slice);
        for &slot in bucket.iter().chain(tall.iter()) {
            let e = &ranges[slot];
            if e.covers(x.0, x.1, x.2) && dirty.insert(e.dependent) {
                work.push(e.dependent);
            }
        }
    }
    dirty
}

pub fn precedents_of(
    workbook: &Workbook,
    sheet: usize,
    at: CellRef,
) -> Vec<(usize, u32, u32, u32, u32)> {
    let Some(cell) = workbook.sheets.get(sheet).and_then(|sh| sh.cells.get(at)) else {
        return Vec::new();
    };
    let Some(expr) = cell
        .formula
        .and_then(|id| workbook.formulas.get(id.0 as usize))
    else {
        return Vec::new();
    };
    let mut cells = Vec::new();
    let mut ranges = Vec::new();
    let mut uses_name = false;
    collect_precedents(
        expr,
        Origin::at(at.row, at.col),
        sheet,
        workbook,
        &mut |(si, r, c)| cells.push((si, r, c, r, c)),
        &mut |si, r0, c0, r1, c1| ranges.push((si, r0, c0, r1, c1)),
        &mut uses_name,
    );
    let mut out = cells;
    out.extend(ranges);
    out.sort_unstable();
    out.dedup();
    out
}

pub fn dependents_of(workbook: &Workbook, sheet: usize, at: CellRef) -> Vec<(usize, u32, u32)> {
    let mut out = Vec::new();
    for (si, sh) in workbook.sheets.iter().enumerate() {
        for (addr, cell) in sh.cells.iter() {
            let Some(expr) = cell
                .formula
                .and_then(|id| workbook.formulas.get(id.0 as usize))
            else {
                continue;
            };
            let mut by_cell = false;
            let mut by_range = false;
            let mut uses_name = false;
            collect_precedents(
                expr,
                Origin::at(addr.row, addr.col),
                si,
                workbook,
                &mut |(ps, r, c)| {
                    if ps == sheet && r == at.row && c == at.col {
                        by_cell = true;
                    }
                },
                &mut |ps, r0, c0, r1, c1| {
                    if ps == sheet && at.row >= r0 && at.row <= r1 && at.col >= c0 && at.col <= c1 {
                        by_range = true;
                    }
                },
                &mut uses_name,
            );
            if by_cell || by_range {
                out.push((si, addr.row, addr.col));
            }
        }
    }
    out.sort_unstable();
    out
}

fn collect_precedents(
    expr: &Expr,
    origin: Origin,
    ctx_sheet: usize,
    workbook: &Workbook,
    on_cell: &mut impl FnMut(CellKey),
    on_range: &mut impl FnMut(usize, u32, u32, u32, u32),
    uses_name: &mut bool,
) {
    match expr {
        Expr::StructuredRef { .. } => *uses_name = true,
        Expr::Raw(_) => *uses_name = true,
        Expr::Reference3d(_) => *uses_name = true,
        Expr::Empty | Expr::Array(_) => {}
        Expr::Call { callee, args } => {
            collect_precedents(
                callee, origin, ctx_sheet, workbook, on_cell, on_range, uses_name,
            );
            for a in args {
                collect_precedents(a, origin, ctx_sheet, workbook, on_cell, on_range, uses_name);
            }
        }
        Expr::Reference(r) => {
            if let (Some(si), Some(at)) = (resolve_sheet(r, ctx_sheet, workbook), r.resolve(origin))
            {
                on_cell((si, at.row, at.col));
            }
        }
        Expr::Range(a, b) => {
            if crate::sheets::eval::ranges::is_open(a, b) {
                *uses_name = true;
            } else if let (Some(si), Some(a), Some(b)) = (
                resolve_sheet(a, ctx_sheet, workbook),
                a.resolve(origin),
                b.resolve(origin),
            ) {
                on_range(
                    si,
                    a.row.min(b.row),
                    a.col.min(b.col),
                    a.row.max(b.row),
                    a.col.max(b.col),
                );
            }
        }
        Expr::Name(_) => *uses_name = true,
        Expr::Unary { operand, .. } => collect_precedents(
            operand, origin, ctx_sheet, workbook, on_cell, on_range, uses_name,
        ),
        Expr::Binary { left, right, .. } => {
            collect_precedents(
                left, origin, ctx_sheet, workbook, on_cell, on_range, uses_name,
            );
            collect_precedents(
                right, origin, ctx_sheet, workbook, on_cell, on_range, uses_name,
            );
        }
        Expr::Function { name, args } => {
            if matches!(
                name.as_str(),
                "TODAY" | "NOW" | "RAND" | "RANDBETWEEN" | "RANDARRAY"
            ) || workbook.custom.spec(name).is_some_and(|s| s.volatile)
            {
                *uses_name = true;
            }
            if matches!(name.as_str(), "INDIRECT" | "OFFSET") {
                *uses_name = true;
            }
            for a in args {
                collect_precedents(a, origin, ctx_sheet, workbook, on_cell, on_range, uses_name);
            }
        }
        Expr::Number(_) | Expr::Bool(_) | Expr::Text(_) | Expr::Error(_) => {}
    }
}

fn resolve_sheet(r: &StoredRef, ctx_sheet: usize, workbook: &Workbook) -> Option<usize> {
    match &r.sheet {
        Some(name) => workbook
            .sheets
            .iter()
            .position(|s| s.name.eq_ignore_ascii_case(name)),
        None => Some(ctx_sheet),
    }
}

#[cfg(test)]
mod precedents_tests {
    use std::collections::{BTreeMap, BTreeSet};

    use crate::sheets::model::{Cell, CellRef, CellValue, Id, Sheet, SheetId, Workbook};

    use super::*;

    fn workbook() -> Workbook {
        let mut wb = Workbook::new(Id::from_parts(1, 1));
        let mut sheet = Sheet::new(SheetId(Id::from_parts(2, 1)), "S");
        for row in 0..4u32 {
            sheet.cells.set(
                CellRef::new(row, 0),
                Cell::value(CellValue::Number(f64::from(row))),
            );
        }
        wb.sheets.push(sheet);

        let put = |wb: &mut Workbook, at: CellRef, formula: &str| {
            let handle = wb.store_formula_at(
                crate::sheets::formula::parse(formula).unwrap(),
                Origin::at(at.row, at.col),
            );
            let mut cell = Cell::value(CellValue::Number(0.0));
            cell.formula = Some(handle);
            wb.sheets[0].cells.set(at, cell);
        };
        put(&mut wb, CellRef::new(0, 1), "A1*2");
        put(&mut wb, CellRef::new(1, 1), "SUM(A1:A4)");
        wb
    }

    #[test]
    fn the_band_index_agrees_with_the_scan_it_replaced() {
        fn by_scan(g: &Precedents, wb: &Workbook, changed: &[CellKey]) -> BTreeSet<CellKey> {
            let mut dirty: BTreeSet<CellKey> = BTreeSet::new();
            let mut work: Vec<CellKey> = Vec::new();
            for &c in changed {
                if wb
                    .sheets
                    .get(c.0)
                    .and_then(|s| s.cells.get(CellRef::new(c.1, c.2)))
                    .and_then(|cell| cell.formula)
                    .is_some()
                    && dirty.insert(c)
                {
                    work.push(c);
                }
                work.push(c);
            }
            for &n in &g.name_users {
                if dirty.insert(n) {
                    work.push(n);
                }
            }
            while let Some(x) = work.pop() {
                if let Some(deps) = g.direct.get(&x) {
                    for &d in deps {
                        if dirty.insert(d) {
                            work.push(d);
                        }
                    }
                }
                for e in &g.ranges {
                    if e.sheet == x.0
                        && x.1 >= e.r0
                        && x.1 <= e.r1
                        && x.2 >= e.c0
                        && x.2 <= e.c1
                        && dirty.insert(e.dependent)
                    {
                        work.push(e.dependent);
                    }
                }
            }
            dirty
        }

        let mut wb = Workbook::new(Id::from_parts(1, 1));
        for (n, name) in ["S", "T"].iter().enumerate() {
            wb.sheets.push(Sheet::new(
                SheetId(Id::from_parts(2 + n as u64, 1)),
                (*name).to_owned(),
            ));
        }
        let put = |wb: &mut Workbook, sheet: usize, at: CellRef, formula: &str| {
            let handle = wb.store_formula_at(
                crate::sheets::formula::parse(formula).unwrap(),
                Origin::at(at.row, at.col),
            );
            let mut cell = Cell::value(CellValue::Number(0.0));
            cell.formula = Some(handle);
            wb.sheets[sheet].cells.set(at, cell);
        };

        let formulas = [
            "SUM(A1:A10)",
            "SUM(A251:A261)",
            "SUM(A1:A5000)",
            "SUM(A600:A700)",
            "SUM(B1:D300)",
            "SUM(T!A1:A400)",
        ];
        for (i, f) in formulas.iter().enumerate() {
            put(&mut wb, 0, CellRef::new(i as u32, 9), f);
        }
        put(&mut wb, 1, CellRef::new(0, 9), "SUM(A1:A400)");

        let mut graph = Precedents::build(&wb);
        assert!(
            !graph.tall.is_empty(),
            "no unbucketed edge — the tall path is untested"
        );
        assert!(graph.bands.len() > 1, "everything landed in one band");

        let probes: Vec<u32> = (0..12)
            .chain([249, 250, 255, 256, 257, 260, 261, 262])
            .chain([511, 512, 513, 599, 600, 700, 701, 4999, 5000, 5001])
            .collect();
        fn consistent(g: &Precedents, note: &str) {
            for ((sheet, band), bucket) in &g.bands {
                for &slot in bucket {
                    assert!(
                        slot < g.ranges.len(),
                        "{note}: band ({sheet},{band}) holds slot {slot}, past the end of {} edges",
                        g.ranges.len()
                    );
                    let e = &g.ranges[slot];
                    assert_eq!(e.sheet, *sheet, "{note}: edge filed under the wrong sheet");
                    let covered = e.bands().expect("a bucketed edge must be bucketable");
                    assert!(
                        covered.contains(band),
                        "{note}: edge at slot {slot} filed in band {band}, which it does not cover"
                    );
                }
            }
            for &slot in &g.tall {
                assert!(
                    slot < g.ranges.len(),
                    "{note}: tall holds a stale slot {slot}"
                );
                assert!(
                    g.ranges[slot].bands().is_none(),
                    "{note}: a bucketable edge is sitting in `tall`"
                );
            }
            let mut seen = vec![0usize; g.ranges.len()];
            for bucket in g.bands.values() {
                for &slot in bucket {
                    seen[slot] += 1;
                }
            }
            for &slot in &g.tall {
                seen[slot] += 1;
            }
            for (slot, &count) in seen.iter().enumerate() {
                let want = g.ranges[slot]
                    .bands()
                    .map_or(1, |b| (b.end() - b.start() + 1) as usize);
                assert_eq!(
                    count, want,
                    "{note}: edge {slot} appears {count} times in the index, expected {want}"
                );
            }
        }

        let check = |g: &Precedents, wb: &Workbook, note: &str| {
            consistent(g, note);
            for sheet in 0..2usize {
                for &row in &probes {
                    for col in 0..5u32 {
                        let changed = [(sheet, row, col)];
                        let got: BTreeSet<CellKey> =
                            dirty_from(g, wb, &changed).into_iter().collect();
                        assert_eq!(
                            got,
                            by_scan(g, wb, &changed),
                            "{note}: index and scan disagree for a change at sheet {sheet} r{row} c{col}"
                        );
                    }
                }
            }
        };
        check(&graph, &wb, "freshly built");

        for i in [0usize, 1, 3] {
            graph.detach((0, i as u32, 9));
            wb.sheets[0].cells.clear(CellRef::new(i as u32, 9));
            check(&graph, &wb, "after detaching a formula");
        }
        put(&mut wb, 0, CellRef::new(0, 9), "SUM(A1:A10)");
        put(&mut wb, 0, CellRef::new(3, 9), "SUM(A600:A700)");
        graph.attach(&wb, (0, 0, 9));
        graph.attach(&wb, (0, 3, 9));
        check(&graph, &wb, "after re-attaching");

        graph.detach((0, 2, 9));
        wb.sheets[0].cells.clear(CellRef::new(2, 9));
        check(&graph, &wb, "after detaching the unbucketed edge");
    }

    #[test]
    fn the_graph_separates_direct_edges_from_ranges() {
        let wb = workbook();
        let graph = Precedents::build(&wb);

        let a1 = (0usize, 0u32, 0u32);
        assert_eq!(
            graph.direct.get(&a1).map(Vec::as_slice),
            Some([(0usize, 0u32, 1u32)].as_slice()),
            "A1 is read directly by exactly B1"
        );
        assert_eq!(graph.ranges.len(), 1, "and by exactly one range");
        assert_eq!(graph.ranges[0].dependent, (0, 1, 1), "which B2 reads");
        assert!(
            graph.name_users.is_empty(),
            "nothing here uses a defined name"
        );
    }

    #[test]
    fn building_twice_gives_the_same_graph() {
        let wb = workbook();
        assert_eq!(
            canonical(&Precedents::build(&wb)),
            canonical(&Precedents::build(&wb))
        );
    }

    type Canonical = (
        BTreeMap<CellKey, Vec<CellKey>>,
        Vec<RangeEdge>,
        Vec<CellKey>,
        BTreeMap<CellKey, (Vec<CellKey>, Vec<RangeEdge>, bool)>,
    );

    fn canonical(g: &Precedents) -> Canonical {
        let direct: BTreeMap<_, _> = g
            .direct
            .iter()
            .map(|(k, v)| {
                let mut v = v.clone();
                v.sort_unstable();
                (*k, v)
            })
            .collect();
        let mut ranges = g.ranges.clone();
        ranges.sort_unstable();
        let mut names = g.name_users.clone();
        names.sort_unstable();
        let outgoing = g
            .outgoing
            .iter()
            .map(|(k, n)| {
                let mut reads = n.reads.clone();
                reads.sort_unstable();
                let mut spans: Vec<RangeEdge> =
                    n.spans.iter().map(|&i| g.ranges[i].clone()).collect();
                spans.sort_unstable();
                (*k, (reads, spans, n.uses_name))
            })
            .collect();
        (direct, ranges, names, outgoing)
    }

    fn put(wb: &mut Workbook, at: CellRef, formula: &str) {
        let handle = wb.store_formula_at(
            crate::sheets::formula::parse(formula).unwrap(),
            Origin::at(at.row, at.col),
        );
        let mut cell = Cell::value(CellValue::Number(0.0));
        cell.formula = Some(handle);
        wb.sheets[0].cells.set(at, cell);
    }

    #[test]
    fn a_patched_graph_equals_a_rebuilt_one() {
        let mut wb = workbook();
        put(&mut wb, CellRef::new(2, 1), "SUM(A1:A2)");
        put(&mut wb, CellRef::new(3, 1), "SUM(A2:A4)");
        let mut graph = Precedents::build(&wb);

        let edits: Vec<(CellRef, Option<&str>)> = vec![
            (CellRef::new(0, 1), Some("A2*3")),
            (CellRef::new(1, 1), Some("A1+A4")),
            (CellRef::new(2, 1), None),
            (CellRef::new(0, 2), Some("SUM(A1:A4)")),
            (CellRef::new(3, 1), Some("7")),
            (CellRef::new(0, 1), None),
        ];

        for (at, formula) in edits {
            match formula {
                Some(f) => put(&mut wb, at, f),
                None => {
                    wb.sheets[0]
                        .cells
                        .set(at, Cell::value(CellValue::Number(1.0)));
                }
            }
            graph.repoint(&wb, (0, at.row, at.col));
            assert_eq!(
                canonical(&graph),
                canonical(&Precedents::build(&wb)),
                "graph diverged from a rebuild after editing {at:?}"
            );
        }
    }

    #[test]
    fn removing_a_range_edge_repairs_the_edge_that_moved() {
        let mut wb = workbook();
        put(&mut wb, CellRef::new(2, 1), "SUM(A1:A3)");
        let mut graph = Precedents::build(&wb);
        assert_eq!(graph.ranges.len(), 2);

        wb.sheets[0]
            .cells
            .set(CellRef::new(1, 1), Cell::value(CellValue::Number(0.0)));
        graph.repoint(&wb, (0, 1, 1));

        let survivor = (0usize, 2u32, 1u32);
        assert_eq!(graph.ranges.len(), 1);
        assert_eq!(graph.ranges[0].dependent, survivor);
        assert_eq!(
            graph.outgoing[&survivor].spans,
            vec![0],
            "the surviving edge's recorded slot follows it"
        );

        wb.sheets[0]
            .cells
            .set(CellRef::new(2, 1), Cell::value(CellValue::Number(0.0)));
        graph.repoint(&wb, (0, 2, 1));
        assert!(graph.ranges.is_empty());
        assert_eq!(canonical(&graph), canonical(&Precedents::build(&wb)));
    }

    #[test]
    fn a_value_cell_holds_no_bookkeeping() {
        let mut wb = workbook();
        let graph = Precedents::build(&wb);
        assert!(!graph.outgoing.contains_key(&(0, 0, 0)), "A1 reads nothing");

        let mut graph = graph;
        let before = canonical(&graph);
        for _ in 0..3 {
            graph.repoint(&wb, (0, 0, 0));
        }
        assert_eq!(canonical(&graph), before);
        let _ = &mut wb;
    }
}
