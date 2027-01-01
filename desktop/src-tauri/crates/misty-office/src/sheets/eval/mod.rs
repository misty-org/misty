mod approx;
pub mod conditional;
mod custom;
mod eval;
mod functions;
pub mod goal_seek;
mod graph;
pub mod links;
pub mod pivot;
mod ranges;
mod structured;

pub use graph::{dependents_of, precedents_of};
mod value;

pub use eval::Evaluator;
pub use functions::{FUNCTIONS, is_builtin};
pub use value::Value;
pub use value::number_to_text;

use crate::sheets::model::{CellFlags, CellRef, CellValue, ErrorValue, Workbook};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecalcLimits {
    pub max_cell_evaluations: usize,
}

impl Default for RecalcLimits {
    fn default() -> Self {
        Self {
            max_cell_evaluations: 50_000_000,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recalculated {
    Fully,
    OverBudget,
    Cancelled,
}

pub fn recalculate_cancellable(
    workbook: &mut Workbook,
    cancel: &dyn crate::sheets::model::Cancel,
) -> Recalculated {
    recalculate_within(workbook, cancel, RecalcLimits::default())
}

pub fn recalculate_within(
    workbook: &mut Workbook,
    cancel: &dyn crate::sheets::model::Cancel,
    limits: RecalcLimits,
) -> Recalculated {
    let spent = std::cell::Cell::new(0usize);
    match recalculate_once_within(workbook, cancel, limits, &spent) {
        Stopped::Cancelled => return Recalculated::Cancelled,
        Stopped::OverBudget => return Recalculated::OverBudget,
        Stopped::No(true) => match recalculate_once_within(workbook, cancel, limits, &spent) {
            Stopped::Cancelled => return Recalculated::Cancelled,
            Stopped::OverBudget => return Recalculated::OverBudget,
            Stopped::No(_) => {}
        },
        Stopped::No(false) => {}
    }
    match iterate_within(workbook, cancel, limits, &spent) {
        Stopped::Cancelled => Recalculated::Cancelled,
        Stopped::OverBudget => Recalculated::OverBudget,
        Stopped::No(_) => Recalculated::Fully,
    }
}

enum Stopped {
    No(bool),
    Cancelled,
    OverBudget,
}

pub fn recalculate(workbook: &mut Workbook) {
    if recalculate_once(workbook) {
        recalculate_once(workbook);
    }
    iterate_to_convergence(workbook);
}

fn iterate_to_convergence(workbook: &mut Workbook) {
    iterate_to_convergence_cancellable(workbook, &crate::sheets::model::Never);
}

fn iterate_to_convergence_cancellable(
    workbook: &mut Workbook,
    cancel: &dyn crate::sheets::model::Cancel,
) -> bool {
    let spent = std::cell::Cell::new(0usize);
    !matches!(
        iterate_within(
            workbook,
            cancel,
            RecalcLimits {
                max_cell_evaluations: usize::MAX,
            },
            &spent,
        ),
        Stopped::Cancelled | Stopped::OverBudget
    )
}

fn iterate_within(
    workbook: &mut Workbook,
    cancel: &dyn crate::sheets::model::Cancel,
    limits: RecalcLimits,
    spent: &std::cell::Cell<usize>,
) -> Stopped {
    let iteration = workbook.settings.iteration();
    if !iteration.enabled || iteration.max_count == 0 {
        return Stopped::No(false);
    }
    for _ in 1..iteration.max_count {
        if cancel.cancelled() {
            return Stopped::Cancelled;
        }
        let before = formula_values(workbook);
        match recalculate_once_within(workbook, cancel, limits, spent) {
            Stopped::No(_) => {}
            stopped => return stopped,
        }
        let after = formula_values(workbook);
        if converged(&before, &after, iteration.max_change) {
            return Stopped::No(false);
        }
    }
    Stopped::No(false)
}

fn formula_values(workbook: &Workbook) -> Vec<CellValue> {
    let mut out = Vec::new();
    for sheet in &workbook.sheets {
        for (_, cell) in sheet.cells.iter() {
            if cell.formula.is_some() {
                out.push(cell.value.clone());
            }
        }
    }
    out
}

fn converged(before: &[CellValue], after: &[CellValue], max_change: f64) -> bool {
    if before.len() != after.len() {
        return false;
    }
    before.iter().zip(after).all(|(a, b)| match (a, b) {
        (CellValue::Number(x), CellValue::Number(y)) => {
            if x.is_nan() && y.is_nan() {
                return true;
            }
            (x - y).abs() <= max_change
        }
        _ => a == b,
    })
}

fn recalculate_once(workbook: &mut Workbook) -> bool {
    recalculate_once_cancellable(workbook, &crate::sheets::model::Never)
        .expect("`Never` never cancels")
}

fn recalculate_once_cancellable(
    workbook: &mut Workbook,
    cancel: &dyn crate::sheets::model::Cancel,
) -> Option<bool> {
    let spent = std::cell::Cell::new(0usize);
    match recalculate_once_within(
        workbook,
        cancel,
        RecalcLimits {
            max_cell_evaluations: usize::MAX,
        },
        &spent,
    ) {
        Stopped::No(spilled) => Some(spilled),
        _ => None,
    }
}

fn recalculate_once_within(
    workbook: &mut Workbook,
    cancel: &dyn crate::sheets::model::Cancel,
    limits: RecalcLimits,
    spent: &std::cell::Cell<usize>,
) -> Stopped {
    let updates = {
        let mut evaluator = Evaluator::new(workbook);
        let mut updates: Vec<(usize, CellRef, Value)> = Vec::new();
        for (sheet_index, sheet) in workbook.sheets.iter().enumerate() {
            for (at, cell) in sheet.cells.iter() {
                if cell.formula.is_some() {
                    spent.set(spent.get() + 1);
                    if spent.get() > limits.max_cell_evaluations {
                        return Stopped::OverBudget;
                    }
                    if crate::sheets::model::should_check(spent.get()) && cancel.cancelled() {
                        return Stopped::Cancelled;
                    }
                    let value = evaluator.eval_cell_array(sheet_index, at);
                    updates.push((sheet_index, at, value));
                }
            }
        }
        (updates, evaluator.take_custom_requests())
    };
    let (updates, requests) = updates;
    want_custom_calls(workbook, requests);

    clear_spill_children(workbook);
    let mut spilled = false;
    for (sheet_index, at, value) in updates {
        spilled |= write_result(workbook, sheet_index, at, value);
    }
    Stopped::No(spilled)
}

fn want_custom_calls(workbook: &mut Workbook, requests: Vec<crate::sheets::model::CustomCallKey>) {
    for key in requests {
        let cell = key.cell;
        if !workbook.custom.request(key) {
            workbook.custom.defer(cell);
        }
    }
}

pub(crate) fn keeps_file_value(workbook: &Workbook, cell: &crate::sheets::model::Cell) -> bool {
    cell.flags.contains(CellFlags::FILE_CACHED)
        && cell
            .formula
            .and_then(|h| workbook.formula(h))
            .is_some_and(|expr| !cannot_compute(workbook, expr).is_empty())
}

#[must_use]
pub fn cannot_compute(workbook: &Workbook, expr: &crate::sheets::formula::Expr) -> Vec<String> {
    use crate::sheets::formula::Expr;
    fn bound(expr: &Expr, out: &mut Vec<String>) {
        match expr {
            Expr::Function { name, args } => {
                if name == "LET" || name == "LAMBDA" {
                    for a in args {
                        if let Expr::Name(n) = a {
                            out.push(n.to_ascii_uppercase());
                        }
                    }
                }
                args.iter().for_each(|a| bound(a, out));
            }
            Expr::Call { callee, args } => {
                bound(callee, out);
                args.iter().for_each(|a| bound(a, out));
            }
            Expr::Unary { operand, .. } => bound(operand, out),
            Expr::Binary { left, right, .. } => {
                bound(left, out);
                bound(right, out);
            }
            _ => {}
        }
    }
    fn walk(workbook: &Workbook, expr: &Expr, bound: &[String], out: &mut Vec<String>) {
        match expr {
            Expr::Raw(_) => out.push("(unparsed formula)".to_owned()),
            Expr::Function { name, args } => {
                let known = functions::is_builtin(name)
                    || workbook.custom.spec(name).is_some()
                    || bound.iter().any(|b| b.eq_ignore_ascii_case(name))
                    || workbook
                        .defined_names
                        .iter()
                        .any(|d| d.name.eq_ignore_ascii_case(name));
                if !known && !out.contains(name) {
                    out.push(name.clone());
                }
                args.iter().for_each(|a| walk(workbook, a, bound, out));
            }
            Expr::Call { callee, args } => {
                walk(workbook, callee, bound, out);
                args.iter().for_each(|a| walk(workbook, a, bound, out));
            }
            Expr::Unary { operand, .. } => walk(workbook, operand, bound, out),
            Expr::Binary { left, right, .. } => {
                walk(workbook, left, bound, out);
                walk(workbook, right, bound, out);
            }
            _ => {}
        }
    }
    let mut names = Vec::new();
    bound(expr, &mut names);
    let mut out = Vec::new();
    walk(workbook, expr, &names, &mut out);
    out
}

fn clear_spill_children(workbook: &mut Workbook) {
    for sheet in workbook.sheets.iter_mut() {
        let children: Vec<CellRef> = sheet
            .cells
            .iter()
            .filter(|(_, c)| c.flags.contains(CellFlags::SPILL_CHILD))
            .map(|(at, _)| at)
            .collect();
        for at in children {
            sheet.cells.clear(at);
        }
    }
}

fn write_result(workbook: &mut Workbook, sheet_index: usize, at: CellRef, value: Value) -> bool {
    if let Some(existing) = workbook
        .sheets
        .get(sheet_index)
        .and_then(|s| s.cells.get(at))
        && existing.flags.contains(CellFlags::FILE_CACHED)
    {
        if keeps_file_value(workbook, existing) {
            return false;
        }
        let mut updated = existing.clone();
        updated.flags.remove(CellFlags::FILE_CACHED);
        workbook.sheets[sheet_index].cells.set(at, updated);
    }
    let Value::Array { rows, cols, cells } = value else {
        let cell_value = value_to_cell(workbook, value);
        if let Some(existing) = workbook.sheets[sheet_index].cells.get(at) {
            let mut updated = existing.clone();
            updated.value = cell_value;
            updated.flags.remove(CellFlags::SPILL_ANCHOR);
            workbook.sheets[sheet_index].cells.set(at, updated);
        }
        return false;
    };
    if rows <= 1 && cols <= 1 {
        let first = cells.into_iter().next().unwrap_or(Value::Empty);
        return write_result(workbook, sheet_index, at, first);
    }

    let blocked = {
        let Some(sheet) = workbook.sheets.get(sheet_index) else {
            return false;
        };
        (0..rows).any(|r| {
            (0..cols).any(|c| {
                if r == 0 && c == 0 {
                    return false;
                }
                let target = CellRef::new(at.row + r as u32, at.col + c as u32);
                sheet.cells.get(target).is_some_and(|cell| {
                    !cell.is_blank() && !cell.flags.contains(CellFlags::SPILL_CHILD)
                })
            })
        })
    };
    if blocked {
        write_result(workbook, sheet_index, at, Value::Error(ErrorValue::Spill));
        return true;
    }

    for (i, item) in cells.into_iter().enumerate() {
        let (r, c) = (i / cols, i % cols);
        let target = CellRef::new(at.row + r as u32, at.col + c as u32);
        let cell_value = value_to_cell(workbook, item);
        let sheet = &mut workbook.sheets[sheet_index];
        if r == 0 && c == 0 {
            if let Some(existing) = sheet.cells.get(target) {
                let mut updated = existing.clone();
                updated.value = cell_value;
                updated.flags.insert(CellFlags::SPILL_ANCHOR);
                sheet.cells.set(target, updated);
            }
        } else {
            let mut child = crate::sheets::model::Cell::value(cell_value);
            child.flags.insert(CellFlags::SPILL_CHILD);
            sheet.cells.set(target, child);
        }
    }
    true
}

#[derive(Debug, Default)]
pub struct Recalculator {
    graph: Option<graph::Precedents>,
}

impl Recalculator {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn recalculate(&mut self, workbook: &mut Workbook, changed: &[(usize, CellRef)]) {
        let keys: Vec<graph::CellKey> = changed.iter().map(|(s, c)| (*s, c.row, c.col)).collect();
        let graph = self
            .graph
            .get_or_insert_with(|| graph::Precedents::build(workbook));
        for &key in &keys {
            graph.repoint(workbook, key);
        }
        let dirty = graph::dirty_from(graph, workbook, &keys);
        apply_dirty(workbook, &dirty);
    }

    pub fn invalidate(&mut self) {
        self.graph = None;
    }
}

pub fn recalculate_incremental(workbook: &mut Workbook, changed: &[(usize, CellRef)]) {
    let keys: Vec<(usize, u32, u32)> = changed.iter().map(|(s, c)| (*s, c.row, c.col)).collect();
    let dirty = graph::dirty_set(workbook, &keys);
    apply_dirty(workbook, &dirty);
}

fn apply_dirty(workbook: &mut Workbook, dirty: &std::collections::HashSet<(usize, u32, u32)>) {
    if dirty.is_empty() {
        return;
    }

    let mut order: Vec<(usize, u32, u32)> = dirty.iter().copied().collect();
    order.sort_unstable();

    let updates = {
        let mut evaluator = Evaluator::with_dirty(workbook, dirty);
        let mut updates: Vec<(usize, CellRef, Value)> = Vec::new();
        for (sheet_index, row, col) in order {
            let at = CellRef::new(row, col);
            let is_formula = workbook
                .sheets
                .get(sheet_index)
                .and_then(|s| s.cells.get(at))
                .is_some_and(|c| c.formula.is_some());
            if is_formula {
                let value = evaluator.eval_cell_array(sheet_index, at);
                updates.push((sheet_index, at, value));
            }
        }
        (updates, evaluator.take_custom_requests())
    };
    let (updates, requests) = updates;
    want_custom_calls(workbook, requests);

    let mut spilled = false;
    for (sheet_index, at, value) in updates {
        spilled |= write_result(workbook, sheet_index, at, value);
    }
    if spilled {
        recalculate(workbook);
    }
}

fn value_to_cell(workbook: &mut Workbook, value: Value) -> CellValue {
    match value {
        Value::Empty => CellValue::Empty,
        Value::Number(n) => CellValue::Number(n),
        Value::Bool(b) => CellValue::Bool(b),
        Value::Error(e) => CellValue::Error(e),
        Value::Text(s) => CellValue::InlineString(workbook.intern_string(&s)),
        Value::Lambda(_) => CellValue::Error(ErrorValue::Calc),
        Value::Array { cells, .. } => {
            let first = cells.into_iter().next().unwrap_or(Value::Empty);
            value_to_cell(workbook, first)
        }
    }
}

#[cfg(test)]
mod conditional_tests;
#[cfg(test)]
mod pivot_tests;
#[cfg(test)]
mod semantics_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod xl_functions_tests;
