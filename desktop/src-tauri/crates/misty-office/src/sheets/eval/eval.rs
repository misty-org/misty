use std::collections::{HashMap, HashSet};

use crate::sheets::formula::stored::{ABSOLUTE, Origin, StoredRef};
use crate::sheets::formula::{BinaryOp, Expr, UnaryOp};
use crate::sheets::model::{CellRange, CellRef, ErrorValue, Workbook};

use crate::sheets::eval::functions::call_function;
use crate::sheets::eval::value::{Value, value_from_cell};

type CellKey = (usize, u32, u32);

#[derive(Debug)]
pub struct Evaluator<'a> {
    workbook: &'a Workbook,
    memo: HashMap<CellKey, Value>,
    in_progress: HashSet<CellKey>,
    dirty: Option<&'a HashSet<CellKey>>,
    iteration: crate::sheets::model::Iteration,
    current: Option<(usize, CellRef)>,
    scope: Vec<(String, Value)>,
    depth: u32,
    rand_counter: u64,
    custom_requests: Vec<crate::sheets::model::CustomCallKey>,
}

impl<'a> Evaluator<'a> {
    pub fn new(workbook: &'a Workbook) -> Self {
        Self {
            workbook,
            memo: HashMap::new(),
            in_progress: HashSet::new(),
            iteration: workbook.settings.iteration(),
            dirty: None,
            current: None,
            scope: Vec::new(),
            depth: 0,
            rand_counter: 0,
            custom_requests: Vec::new(),
        }
    }

    pub fn with_dirty(workbook: &'a Workbook, dirty: &'a HashSet<CellKey>) -> Self {
        Self {
            workbook,
            memo: HashMap::new(),
            in_progress: HashSet::new(),
            iteration: workbook.settings.iteration(),
            dirty: Some(dirty),
            current: None,
            scope: Vec::new(),
            depth: 0,
            rand_counter: 0,
            custom_requests: Vec::new(),
        }
    }

    pub fn workbook(&self) -> &'a Workbook {
        self.workbook
    }

    pub fn eval_cell(&mut self, sheet_index: usize, at: CellRef) -> Value {
        self.eval_cell_array(sheet_index, at).scalar()
    }

    pub fn eval_cell_array(&mut self, sheet_index: usize, at: CellRef) -> Value {
        let key = (sheet_index, at.row, at.col);
        if let Some(value) = self.memo.get(&key) {
            return value.clone();
        }
        if !self.in_progress.insert(key) {
            if self.iteration.enabled {
                return self.cached_value(sheet_index, at);
            }
            return Value::Error(ErrorValue::Ref);
        }
        let value = self.compute_cell(sheet_index, at);
        self.in_progress.remove(&key);
        self.memo.insert(key, value.clone());
        value
    }

    fn cached_value(&self, sheet_index: usize, at: CellRef) -> Value {
        self.workbook
            .sheets
            .get(sheet_index)
            .and_then(|sheet| sheet.cells.get(at))
            .map_or(Value::Empty, |cell| {
                value_from_cell(&cell.value, &self.workbook.strings)
            })
    }

    fn compute_cell(&mut self, sheet_index: usize, at: CellRef) -> Value {
        let Some(sheet) = self.workbook.sheets.get(sheet_index) else {
            return Value::Error(ErrorValue::Ref);
        };
        let Some(cell) = sheet.cells.get(at) else {
            return Value::Empty;
        };
        if let Some(handle) = cell.formula {
            if let Some(dirty) = self.dirty
                && !dirty.contains(&(sheet_index, at.row, at.col))
            {
                return value_from_cell(&cell.value, &self.workbook.strings);
            }
            if crate::sheets::eval::keeps_file_value(self.workbook, cell) {
                return value_from_cell(&cell.value, &self.workbook.strings);
            }
            return match self.workbook.formula(handle) {
                Some(expr) => {
                    let previous = self.current;
                    self.current = Some((sheet_index, at));
                    let value = match expr {
                        Expr::Binary {
                            op: op @ (BinaryOp::Add | BinaryOp::Subtract),
                            left,
                            right,
                        } => self.eval_binary(sheet_index, *op, left, right, true),
                        _ => self.eval_expr_array(sheet_index, expr),
                    };
                    self.current = previous;
                    value
                }
                None => Value::Empty,
            };
        }
        value_from_cell(&cell.value, &self.workbook.strings)
    }

    pub fn current_cell(&self) -> Option<(usize, CellRef)> {
        self.current
    }

    pub fn resolve_structured(
        &self,
        sheet_index: usize,
        table: Option<&str>,
        spec: &str,
    ) -> Result<(usize, CellRange), ErrorValue> {
        use crate::sheets::eval::structured::{Rows, parse_spec};
        let (si, found) = match table {
            Some(name) => self.workbook.sheets.iter().enumerate().find_map(|(i, s)| {
                s.tables
                    .iter()
                    .find(|t| t.name.eq_ignore_ascii_case(name))
                    .map(|t| (i, t))
            }),
            None => self.current_cell().and_then(|(_, at)| {
                let sheet = self.workbook.sheets.get(sheet_index)?;
                let table = sheet.tables.iter().find(|t| {
                    at.row >= t.range.start.row
                        && at.row <= t.range.end.row
                        && at.col >= t.range.start.col
                        && at.col <= t.range.end.col
                })?;
                Some((sheet_index, table))
            }),
        }
        .ok_or(ErrorValue::Ref)?;

        let spec = parse_spec(spec).ok_or(ErrorValue::Ref)?;
        let (start, end) = (found.range.start.row, found.range.end.row);
        let first_data = start + found.header_row_count;
        let last_data = end.saturating_sub(found.totals_row_count);
        let has_headers = found.header_row_count > 0;
        let has_totals = found.totals_row_count > 0;

        let (top, bottom) = match spec.rows {
            Rows::All => (start, end),
            Rows::Data => (first_data, last_data),
            Rows::Headers if has_headers => (start, first_data - 1),
            Rows::Totals if has_totals => (last_data + 1, end),
            Rows::HeadersData => (start, last_data),
            Rows::DataTotals => (first_data, end),
            Rows::Headers | Rows::Totals => return Err(ErrorValue::Ref),
            Rows::ThisRow => {
                let (_, at) = self.current_cell().ok_or(ErrorValue::Value)?;
                if at.row < first_data || at.row > last_data {
                    return Err(ErrorValue::Value);
                }
                (at.row, at.row)
            }
        };
        if top > bottom {
            return Err(ErrorValue::Ref);
        }

        let column = |name: &str| -> Result<u32, ErrorValue> {
            let index = found
                .columns
                .iter()
                .position(|c| c.name.eq_ignore_ascii_case(name))
                .or_else(|| {
                    let name = name.trim();
                    found
                        .columns
                        .iter()
                        .position(|c| c.name.trim().eq_ignore_ascii_case(name))
                })
                .ok_or(ErrorValue::Ref)?;
            Ok(found.range.start.col + index as u32)
        };
        let (left, right) = match &spec.columns {
            None => (found.range.start.col, found.range.end.col),
            Some((a, b)) => {
                let (a, b) = (column(a)?, column(b)?);
                (a.min(b), a.max(b))
            }
        };
        Ok((
            si,
            CellRange {
                start: CellRef::new(top, left),
                end: CellRef::new(bottom, right),
            },
        ))
    }

    pub fn eval_expr(&mut self, sheet_index: usize, expr: &Expr) -> Value {
        self.eval_expr_inner(sheet_index, expr).scalar()
    }

    pub fn eval_expr_at(&mut self, sheet_index: usize, at: CellRef, expr: &Expr) -> Value {
        let previous = self.current;
        self.current = Some((sheet_index, at));
        let value = self.eval_expr_inner(sheet_index, expr).scalar();
        self.current = previous;
        value
    }

    pub fn eval_expr_array(&mut self, sheet_index: usize, expr: &Expr) -> Value {
        match expr {
            Expr::Range(a, b) => self.range_as_array(sheet_index, a, b),
            Expr::StructuredRef { table, spec } => {
                match self.resolve_structured(sheet_index, table.as_deref(), spec) {
                    Ok((target, range)) if range.start == range.end => {
                        self.eval_cell(target, range.start)
                    }
                    Ok((target, range)) => self.block_as_array(
                        target,
                        (
                            range.start.row,
                            range.start.col,
                            range.end.row,
                            range.end.col,
                        ),
                    ),
                    Err(e) => Value::Error(e),
                }
            }
            Expr::Name(name) => self.eval_name_in(sheet_index, name, true),
            _ => self.eval_expr_inner(sheet_index, expr),
        }
    }

    fn range_as_array(&mut self, sheet_index: usize, a: &StoredRef, b: &StoredRef) -> Value {
        let Some(target) = self.resolve_sheet(&a.sheet, sheet_index) else {
            return Value::Error(ErrorValue::Ref);
        };
        let bounds = self.range_bounds(target, a, b);
        self.block_as_array(target, bounds)
    }

    fn block_as_array(&mut self, target: usize, (r0, c0, r1, c1): (u32, u32, u32, u32)) -> Value {
        let (rows, cols) = ((r1 - r0 + 1) as usize, (c1 - c0 + 1) as usize);
        if rows.saturating_mul(cols) > 2_000_000 {
            return Value::Error(ErrorValue::Num);
        }
        let mut cells = Vec::with_capacity(rows * cols);
        for r in r0..=r1 {
            for c in c0..=c1 {
                cells.push(self.eval_cell(target, CellRef::new(r, c)));
            }
        }
        Value::Array { rows, cols, cells }
    }

    fn eval_expr_inner(&mut self, sheet_index: usize, expr: &Expr) -> Value {
        match expr {
            Expr::Number(n) => Value::Number(*n),
            Expr::Bool(b) => Value::Bool(*b),
            Expr::Text(s) => Value::Text(s.clone()),
            Expr::Error(token) => Value::Error(error_from_token(token)),
            Expr::Reference(reference) => self.eval_reference(sheet_index, reference),
            Expr::Range(..) => Value::Error(ErrorValue::Value),
            Expr::Reference3d(_) => Value::Error(ErrorValue::Value),
            Expr::Raw(_) => Value::Error(ErrorValue::Name),
            Expr::Empty => Value::Empty,
            Expr::Name(name) => self.eval_name_in(sheet_index, name, false),
            Expr::StructuredRef { table, spec } => {
                match self.resolve_structured(sheet_index, table.as_deref(), spec) {
                    Ok((target, range)) if range.start == range.end => {
                        self.eval_cell(target, range.start)
                    }
                    Ok(_) => Value::Error(ErrorValue::Value),
                    Err(e) => Value::Error(e),
                }
            }
            Expr::Unary { op, operand } => self.eval_unary(sheet_index, *op, operand),
            Expr::Binary { op, left, right } => {
                self.eval_binary(sheet_index, *op, left, right, false)
            }
            Expr::Function { name, args } if name == "LET" => self.eval_let(sheet_index, args),
            Expr::Function { name, args } if name == crate::sheets::formula::parse::ANCHORARRAY => {
                self.eval_anchor_array(sheet_index, args)
            }
            Expr::Function { name, args } if name == crate::sheets::formula::parse::SINGLE => {
                self.eval_single(sheet_index, args)
            }
            Expr::Function { name, args } if name == "LAMBDA" => self.make_lambda(args),
            Expr::Function { name, args }
                if args.iter().any(|a| matches!(a, Expr::Reference3d(_))) =>
            {
                self.call_3d(sheet_index, name, args)
            }
            Expr::Function { name, args } => {
                if !crate::sheets::eval::functions::is_builtin(name) {
                    if let Some(body) = self.lambda_named(sheet_index, name) {
                        return self.apply_lambda(sheet_index, &body, args);
                    }
                    if let Some(spec) = self.workbook.custom.spec(name) {
                        return crate::sheets::eval::custom::call(self, sheet_index, spec, args);
                    }
                }
                call_function(self, sheet_index, name, args)
            }
            Expr::Call { callee, args } => self.eval_call(sheet_index, callee, args),
            Expr::Array(rows) => self.array_constant(sheet_index, rows),
        }
    }

    #[inline(never)]
    fn array_constant(&mut self, sheet_index: usize, rows: &[Vec<Expr>]) -> Value {
        let cols = rows.first().map_or(0, Vec::len);
        if cols == 0 || rows.iter().any(|row| row.len() != cols) {
            return Value::Error(ErrorValue::Value);
        }
        if let Err(e) = crate::sheets::eval::functions::checked_array_size(rows.len(), cols) {
            return Value::Error(e);
        }
        let mut cells = Vec::with_capacity(rows.len() * cols);
        for item in rows.iter().flatten() {
            cells.push(match item {
                Expr::Number(_) | Expr::Text(_) | Expr::Bool(_) | Expr::Error(_) => {
                    self.eval_expr_inner(sheet_index, item)
                }
                _ => Value::Error(ErrorValue::Value),
            });
        }
        Value::Array {
            rows: rows.len(),
            cols,
            cells,
        }
    }

    #[inline(never)]
    fn call_3d(&mut self, sheet_index: usize, name: &str, args: &[Expr]) -> Value {
        if !accepts_3d(name) {
            return Value::Error(ErrorValue::Value);
        }
        let expanded = self.expand_3d(args);
        call_function(self, sheet_index, name, &expanded)
    }

    #[inline(never)]
    fn expand_3d(&self, args: &[Expr]) -> Vec<Expr> {
        let mut out = Vec::with_capacity(args.len());
        for arg in args {
            let Expr::Reference3d(r) = arg else {
                out.push(arg.clone());
                continue;
            };
            let (Some(a), Some(b)) = (
                self.sheet_index_by_name(&r.first),
                self.sheet_index_by_name(&r.last),
            ) else {
                out.push(Expr::Error("#REF!".to_owned()));
                continue;
            };
            for sheet in &self.workbook.sheets[a.min(b)..=a.max(b)] {
                let on = |corner: &StoredRef| StoredRef {
                    sheet: Some(sheet.name.clone()),
                    ..corner.clone()
                };
                out.push(match &r.end {
                    Some(end) => Expr::Range(on(&r.start), end.clone()),
                    None => Expr::Reference(on(&r.start)),
                });
            }
        }
        out
    }

    fn spill_anchor(&self, sheet_index: usize, arg: &Expr) -> Option<(usize, CellRef)> {
        match arg {
            Expr::Reference(r) => {
                let target = self.resolve_sheet(&r.sheet, sheet_index)?;
                let at = r.resolve(self.origin())?;
                Some((target, CellRef::new(at.row, at.col)))
            }
            Expr::Name(name) => {
                let defined = defined_name_in_scope(self.workbook, sheet_index, name)?;
                let scope = defined
                    .sheet
                    .and_then(|id| self.workbook.sheets.iter().position(|s| s.id == id))
                    .unwrap_or(sheet_index);
                let Expr::Reference(r) = &defined.formula else {
                    return None;
                };
                let target = self.resolve_sheet(&r.sheet, scope)?;
                let at = r.resolve(ABSOLUTE)?;
                Some((target, CellRef::new(at.row, at.col)))
            }
            _ => None,
        }
    }

    #[inline(never)]
    fn eval_anchor_array(&mut self, sheet_index: usize, args: &[Expr]) -> Value {
        let [arg] = args else {
            return Value::Error(ErrorValue::Value);
        };
        let Some((target, at)) = self.spill_anchor(sheet_index, arg) else {
            return Value::Error(ErrorValue::Ref);
        };
        match self.eval_cell_array(target, at) {
            spill @ Value::Array { .. } => spill,
            _ => Value::Error(ErrorValue::Ref),
        }
    }

    #[inline(never)]
    fn eval_single(&mut self, sheet_index: usize, args: &[Expr]) -> Value {
        let [arg] = args else {
            return Value::Error(ErrorValue::Value);
        };
        if let Expr::Name(_) = arg {
            let (mut scope, mut expr) = (sheet_index, arg.clone());
            for _ in 0..16 {
                let Expr::Name(name) = &expr else { break };
                let Some(next) = self.defined_formula(scope, name) else {
                    break;
                };
                (scope, expr) = next;
            }
            let reference = match &expr {
                Expr::Range(..) | Expr::StructuredRef { .. } => true,
                Expr::Function { name, .. } => name == crate::sheets::formula::parse::ANCHORARRAY,
                _ => false,
            };
            if reference {
                return self.eval_single(scope, std::slice::from_ref(&expr));
            }
        }
        let range = match arg {
            Expr::Range(a, b) => {
                let (Some(target), Some(a), Some(b)) = (
                    self.resolve_sheet(&a.sheet, sheet_index),
                    a.resolve(self.origin()),
                    b.resolve(self.origin()),
                ) else {
                    return Value::Error(ErrorValue::Ref);
                };
                Some((
                    target,
                    a.row.min(b.row),
                    a.col.min(b.col),
                    a.row.max(b.row),
                    a.col.max(b.col),
                ))
            }
            Expr::StructuredRef { table, spec } => {
                match self.resolve_structured(sheet_index, table.as_deref(), spec) {
                    Ok((target, r)) => {
                        Some((target, r.start.row, r.start.col, r.end.row, r.end.col))
                    }
                    Err(e) => return Value::Error(e),
                }
            }
            Expr::Function { name, args } if name == crate::sheets::formula::parse::ANCHORARRAY => {
                let spill = self.eval_anchor_array(sheet_index, args);
                let Value::Array { rows, cols, cells } = &spill else {
                    return spill;
                };
                let Some((_, anchor)) =
                    args.first().and_then(|a| self.spill_anchor(sheet_index, a))
                else {
                    return Value::Error(ErrorValue::Ref);
                };
                let bounds = (
                    anchor.row,
                    anchor.col,
                    anchor.row + (*rows as u32).saturating_sub(1),
                    anchor.col + (*cols as u32).saturating_sub(1),
                );
                return match self.in_line(bounds) {
                    Some((r, c)) => cells
                        .get((r - anchor.row) as usize * cols + (c - anchor.col) as usize)
                        .cloned()
                        .unwrap_or(Value::Error(ErrorValue::Value)),
                    None => Value::Error(ErrorValue::Value),
                };
            }
            _ => None,
        };
        match range {
            Some((target, r0, c0, r1, c1)) => match self.in_line((r0, c0, r1, c1)) {
                Some((r, c)) => self.eval_cell(target, CellRef::new(r, c)),
                None => Value::Error(ErrorValue::Value),
            },
            None => self.eval_expr_array(sheet_index, arg).scalar(),
        }
    }

    fn in_line(&self, (r0, c0, r1, c1): (u32, u32, u32, u32)) -> Option<(u32, u32)> {
        let (_, here) = self.current?;
        let pick = |lo: u32, hi: u32, at: u32| {
            if lo == hi {
                Some(lo)
            } else {
                (lo..=hi).contains(&at).then_some(at)
            }
        };
        Some((pick(r0, r1, here.row)?, pick(c0, c1, here.col)?))
    }

    pub fn take_custom_requests(&mut self) -> Vec<crate::sheets::model::CustomCallKey> {
        std::mem::take(&mut self.custom_requests)
    }

    pub(crate) fn want_custom(&mut self, key: crate::sheets::model::CustomCallKey) {
        self.custom_requests.push(key);
    }

    pub(crate) fn scope_len(&self) -> usize {
        self.scope.len()
    }

    pub(crate) fn bind(&mut self, name: String, value: Value) {
        self.scope.push((name, value));
    }

    pub(crate) fn rebind(&mut self, index: usize, value: Value) {
        if let Some(slot) = self.scope.get_mut(index) {
            slot.1 = value;
        }
    }

    pub(crate) fn unbind_to(&mut self, mark: usize) {
        self.scope.truncate(mark);
    }

    pub(crate) fn origin(&self) -> Origin {
        self.current
            .map_or(ABSOLUTE, |(_, at)| Origin::at(at.row, at.col))
    }

    fn eval_reference(&mut self, sheet_index: usize, reference: &StoredRef) -> Value {
        let target_sheet = match &reference.sheet {
            Some(name) => match self.sheet_index_by_name(name) {
                Some(i) => i,
                None => return Value::Error(ErrorValue::Ref),
            },
            None => sheet_index,
        };
        let Some(at) = reference.resolve(self.origin()) else {
            return Value::Error(ErrorValue::Ref);
        };
        self.eval_cell(target_sheet, CellRef::new(at.row, at.col))
    }

    fn eval_let(&mut self, sheet_index: usize, args: &[Expr]) -> Value {
        if args.len() < 3 || args.len().is_multiple_of(2) {
            return Value::Error(ErrorValue::Value);
        }
        let bindings = (args.len() - 1) / 2;
        let mut pushed = 0;
        for i in 0..bindings {
            let Expr::Name(name) = &args[i * 2] else {
                self.scope.truncate(self.scope.len() - pushed);
                return Value::Error(ErrorValue::Value);
            };
            let value = self.eval_expr_array(sheet_index, &args[i * 2 + 1]);
            self.scope.push((name.clone(), value));
            pushed += 1;
        }
        let result = self.eval_expr_array(sheet_index, &args[args.len() - 1]);
        self.scope.truncate(self.scope.len() - pushed);
        result
    }

    fn lambda_named(&self, sheet_index: usize, name: &str) -> Option<Expr> {
        let defined = defined_name_in_scope(self.workbook, sheet_index, name)?;
        match &defined.formula {
            Expr::Function { name, .. } if name == "LAMBDA" => Some(defined.formula.clone()),
            _ => None,
        }
    }

    fn make_lambda(&mut self, parts: &[Expr]) -> Value {
        if parts.is_empty() {
            return Value::Error(ErrorValue::Value);
        }
        let mut params = Vec::with_capacity(parts.len() - 1);
        for p in &parts[..parts.len() - 1] {
            let Expr::Name(n) = p else {
                return Value::Error(ErrorValue::Value);
            };
            params.push(n.clone());
        }
        Value::Lambda(std::rc::Rc::new(crate::sheets::eval::value::LambdaValue {
            params,
            body: parts[parts.len() - 1].clone(),
            captured: self.scope.clone(),
        }))
    }

    fn eval_call(&mut self, sheet_index: usize, callee: &Expr, args: &[Expr]) -> Value {
        if let Expr::Name(name) = callee
            && let Some(body) = self.lambda_named(sheet_index, name)
        {
            return self.apply_lambda(sheet_index, &body, args);
        }
        match self.eval_expr_array(sheet_index, callee) {
            Value::Lambda(f) => self.apply_value_lambda(sheet_index, &f, args),
            Value::Error(e) => Value::Error(e),
            _ => Value::Error(ErrorValue::Value),
        }
    }

    pub(crate) fn apply_value_lambda(
        &mut self,
        sheet_index: usize,
        f: &crate::sheets::eval::value::LambdaValue,
        args: &[Expr],
    ) -> Value {
        let values: Vec<Value> = args
            .iter()
            .map(|a| self.eval_expr_array(sheet_index, a))
            .collect();
        self.apply_lambda_values(sheet_index, f, values)
    }

    pub(crate) fn apply_lambda_values(
        &mut self,
        sheet_index: usize,
        f: &crate::sheets::eval::value::LambdaValue,
        values: Vec<Value>,
    ) -> Value {
        const MAX_DEPTH: u32 = 256;
        if values.len() != f.params.len() {
            return Value::Error(ErrorValue::Value);
        }
        if self.depth >= MAX_DEPTH {
            return Value::Error(ErrorValue::Num);
        }
        let saved = std::mem::replace(&mut self.scope, f.captured.clone());
        for (param, value) in f.params.iter().zip(values) {
            self.scope.push((param.clone(), value));
        }
        self.depth += 1;
        let result = self.eval_expr_array(sheet_index, &f.body);
        self.depth -= 1;
        self.scope = saved;
        result
    }

    fn apply_lambda(&mut self, sheet_index: usize, lambda: &Expr, args: &[Expr]) -> Value {
        const MAX_DEPTH: u32 = 256;
        let Expr::Function { args: parts, .. } = lambda else {
            return Value::Error(ErrorValue::Value);
        };
        if parts.is_empty() {
            return Value::Error(ErrorValue::Value);
        }
        let params = &parts[..parts.len() - 1];
        let body = &parts[parts.len() - 1];
        if args.len() != params.len() {
            return Value::Error(ErrorValue::Value);
        }
        if self.depth >= MAX_DEPTH {
            return Value::Error(ErrorValue::Num);
        }

        let values: Vec<Value> = args
            .iter()
            .map(|a| self.eval_expr_array(sheet_index, a))
            .collect();
        let mut pushed = 0;
        for (param, value) in params.iter().zip(values) {
            let Expr::Name(name) = param else {
                self.scope.truncate(self.scope.len() - pushed);
                return Value::Error(ErrorValue::Value);
            };
            self.scope.push((name.clone(), value));
            pushed += 1;
        }
        self.depth += 1;
        let result = self.eval_expr_array(sheet_index, body);
        self.depth -= 1;
        self.scope.truncate(self.scope.len() - pushed);
        result
    }

    fn eval_name_in(&mut self, sheet_index: usize, name: &str, array: bool) -> Value {
        if let Some((_, value)) = self
            .scope
            .iter()
            .rev()
            .find(|(bound, _)| bound.eq_ignore_ascii_case(name))
        {
            return value.clone();
        }
        match self.defined_formula(sheet_index, name) {
            Some((scope, expr)) if array => self.eval_expr_array(scope, &expr),
            Some((scope, expr)) => self.eval_expr(scope, &expr),
            None => Value::Error(ErrorValue::Name),
        }
    }

    pub(crate) fn defined_formula(&self, sheet_index: usize, name: &str) -> Option<(usize, Expr)> {
        if self
            .scope
            .iter()
            .any(|(bound, _)| bound.eq_ignore_ascii_case(name))
        {
            return None;
        }
        let dn = defined_name_in_scope(self.workbook, sheet_index, name)?;
        let scope = dn
            .sheet
            .and_then(|id| self.workbook.sheets.iter().position(|s| s.id == id))
            .unwrap_or(sheet_index);
        Some((scope, dn.formula.clone()))
    }

    fn eval_unary(&mut self, sheet_index: usize, op: UnaryOp, operand: &Expr) -> Value {
        let apply = |value: &Value| -> Value {
            let n = match value.as_number() {
                Ok(n) => n,
                Err(e) => return Value::Error(e),
            };
            match op {
                UnaryOp::Negate => Value::Number(-n),
                UnaryOp::Plus => Value::Number(n),
                UnaryOp::Percent => Value::Number(n / 100.0),
            }
        };
        match self.eval_expr_array(sheet_index, operand) {
            Value::Array { rows, cols, cells } => Value::Array {
                rows,
                cols,
                cells: cells.iter().map(apply).collect(),
            },
            scalar => apply(&scalar),
        }
    }

    fn broadcast_binary(&mut self, op: BinaryOp, lv: &Value, rv: &Value) -> Value {
        let (rows, cols) = crate::sheets::eval::value::broadcast_shape(&[lv, rv]);
        if let Err(e) = crate::sheets::eval::functions::checked_array_size(rows, cols) {
            return Value::Error(e);
        }
        let mut cells = Vec::with_capacity(rows * cols);
        for r in 0..rows {
            for c in 0..cols {
                let (a, b) = (lv.broadcast_at(r, c), rv.broadcast_at(r, c));
                cells.push(self.apply_scalar_binary(op, &a, &b));
            }
        }
        Value::Array { rows, cols, cells }
    }

    fn apply_scalar_binary(&mut self, op: BinaryOp, lv: &Value, rv: &Value) -> Value {
        if let Some(e) = lv.as_error().or_else(|| rv.as_error()) {
            return Value::Error(e);
        }
        match op {
            BinaryOp::Add
            | BinaryOp::Subtract
            | BinaryOp::Multiply
            | BinaryOp::Divide
            | BinaryOp::Power => arithmetic(op, lv, rv, false),
            BinaryOp::Concat => match (lv.as_text(), rv.as_text()) {
                (Ok(a), Ok(b)) => Value::Text(a + &b),
                (Err(e), _) | (_, Err(e)) => Value::Error(e),
            },
            _ => comparison(op, lv, rv),
        }
    }

    fn eval_binary(
        &mut self,
        sheet_index: usize,
        op: BinaryOp,
        left: &Expr,
        right: &Expr,
        snap: bool,
    ) -> Value {
        let lv = self.eval_expr_array(sheet_index, left);
        let rv = self.eval_expr_array(sheet_index, right);
        if let Some(e) = lv.as_error().or_else(|| rv.as_error()) {
            return Value::Error(e);
        }
        if matches!(lv, Value::Array { .. }) || matches!(rv, Value::Array { .. }) {
            return self.broadcast_binary(op, &lv, &rv);
        }
        match op {
            BinaryOp::Add
            | BinaryOp::Subtract
            | BinaryOp::Multiply
            | BinaryOp::Divide
            | BinaryOp::Power => arithmetic(op, &lv, &rv, snap),
            BinaryOp::Concat => match (lv.as_text(), rv.as_text()) {
                (Ok(a), Ok(b)) => Value::Text(a + &b),
                (Err(e), _) | (_, Err(e)) => Value::Error(e),
            },
            _ => comparison(op, &lv, &rv),
        }
    }

    fn sheet_index_by_name(&self, name: &str) -> Option<usize> {
        self.workbook
            .sheets
            .iter()
            .position(|s| s.name.eq_ignore_ascii_case(name))
    }

    pub(crate) fn resolve_sheet(&self, sheet: &Option<String>, default: usize) -> Option<usize> {
        match sheet {
            Some(name) => self.sheet_index_by_name(name),
            None => Some(default),
        }
    }

    pub(crate) fn now_serial(&self) -> f64 {
        self.workbook.volatile_now
    }

    pub(crate) fn next_random(&mut self) -> f64 {
        self.rand_counter = self.rand_counter.wrapping_add(1);
        let mut z = self
            .workbook
            .volatile_seed
            .wrapping_add(self.rand_counter.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        (z >> 11) as f64 / (1u64 << 53) as f64
    }

    pub(crate) fn range_bounds(
        &self,
        target: usize,
        a: &StoredRef,
        b: &StoredRef,
    ) -> (u32, u32, u32, u32) {
        match self.workbook.sheets.get(target) {
            Some(sheet) => crate::sheets::eval::ranges::range_bounds(sheet, a, b, self.origin()),
            None => match (a.resolve(self.origin()), b.resolve(self.origin())) {
                (Some(a), Some(b)) => (
                    a.row.min(b.row),
                    a.col.min(b.col),
                    a.row.max(b.row),
                    a.col.max(b.col),
                ),
                _ => (0, 0, 0, 0),
            },
        }
    }
}

pub(crate) fn defined_name_in_scope<'w>(
    workbook: &'w Workbook,
    sheet_index: usize,
    name: &str,
) -> Option<&'w crate::sheets::model::DefinedName> {
    let here = workbook.sheets.get(sheet_index).map(|s| s.id);
    let named = |d: &&crate::sheets::model::DefinedName| d.name.eq_ignore_ascii_case(name);
    let names = &workbook.defined_names;
    names
        .iter()
        .filter(named)
        .find(|d| d.sheet.is_some() && d.sheet == here)
        .or_else(|| names.iter().filter(named).find(|d| d.sheet.is_none()))
}

const THREE_D_FUNCTIONS: &[&str] = &[
    "AVERAGE", "AVERAGEA", "COUNT", "COUNTA", "HSTACK", "MAX", "MAXA", "MIN", "MINA", "PRODUCT",
    "STDEV", "STDEV.P", "STDEV.S", "STDEVA", "STDEVP", "STDEVPA", "SUM", "VAR", "VAR.P", "VAR.S",
    "VARA", "VARP", "VARPA", "VSTACK",
];

fn accepts_3d(name: &str) -> bool {
    THREE_D_FUNCTIONS.binary_search(&name).is_ok()
}

fn arithmetic(op: BinaryOp, lv: &Value, rv: &Value, snap: bool) -> Value {
    let a = match lv.as_number() {
        Ok(n) => n,
        Err(e) => return Value::Error(e),
    };
    let b = match rv.as_number() {
        Ok(n) => n,
        Err(e) => return Value::Error(e),
    };
    let result = match op {
        BinaryOp::Add if snap => crate::sheets::eval::approx::snapped_add(a, b),
        BinaryOp::Subtract if snap => crate::sheets::eval::approx::snapped_sub(a, b),
        BinaryOp::Add => a + b,
        BinaryOp::Subtract => a - b,
        BinaryOp::Multiply => a * b,
        BinaryOp::Divide => {
            if b == 0.0 {
                return Value::Error(ErrorValue::Div0);
            }
            a / b
        }
        BinaryOp::Power => a.powf(b),
        _ => unreachable!("non-arithmetic op"),
    };
    if !result.is_finite() {
        return Value::Error(ErrorValue::Num);
    }
    Value::Number(result)
}

fn type_rank(v: &Value) -> u8 {
    match v {
        Value::Number(_) => 0,
        Value::Text(_) => 1,
        Value::Bool(_) => 2,
        _ => 3,
    }
}

fn compare_values(lv: &Value, rv: &Value) -> Option<std::cmp::Ordering> {
    use std::cmp::Ordering;

    let first = |v: &Value| -> Value {
        match v {
            Value::Array { cells, .. } => cells.first().cloned().unwrap_or(Value::Empty),
            other => other.clone(),
        }
    };
    let (l, r) = (first(lv), first(rv));

    let resolve = |a: &Value, other: &Value| -> Value {
        match (a, other) {
            (Value::Empty, Value::Number(_)) => Value::Number(0.0),
            (Value::Empty, Value::Text(_)) => Value::Text(String::new()),
            (Value::Empty, Value::Bool(_)) => Value::Bool(false),
            (Value::Empty, _) => Value::Empty,
            (other_val, _) => other_val.clone(),
        }
    };
    let l = resolve(&l, &r);
    let r = resolve(&r, &l);

    if matches!((&l, &r), (Value::Empty, Value::Empty)) {
        return Some(Ordering::Equal);
    }

    match type_rank(&l).cmp(&type_rank(&r)) {
        Ordering::Equal => match (&l, &r) {
            (Value::Number(a), Value::Number(b)) => crate::sheets::eval::approx::approx_cmp(*a, *b),
            (Value::Text(a), Value::Text(b)) => Some(a.to_uppercase().cmp(&b.to_uppercase())),
            (Value::Bool(a), Value::Bool(b)) => Some(a.cmp(b)),
            _ => Some(Ordering::Equal),
        },
        other => Some(other),
    }
}

fn comparison(op: BinaryOp, lv: &Value, rv: &Value) -> Value {
    if let Value::Error(e) = lv {
        return Value::Error(*e);
    }
    if let Value::Error(e) = rv {
        return Value::Error(*e);
    }
    let Some(ordering) = compare_values(lv, rv) else {
        return Value::Error(ErrorValue::Value);
    };
    use std::cmp::Ordering;
    let result = match op {
        BinaryOp::Equal => ordering == Ordering::Equal,
        BinaryOp::NotEqual => ordering != Ordering::Equal,
        BinaryOp::Less => ordering == Ordering::Less,
        BinaryOp::LessEqual => ordering != Ordering::Greater,
        BinaryOp::Greater => ordering == Ordering::Greater,
        BinaryOp::GreaterEqual => ordering != Ordering::Less,
        _ => unreachable!("non-comparison op"),
    };
    Value::Bool(result)
}

fn error_from_token(token: &str) -> ErrorValue {
    match token {
        "#REF!" => ErrorValue::Ref,
        "#VALUE!" => ErrorValue::Value,
        "#DIV/0!" => ErrorValue::Div0,
        "#N/A" => ErrorValue::Na,
        "#NAME?" => ErrorValue::Name,
        "#NULL!" => ErrorValue::Null,
        "#NUM!" => ErrorValue::Num,
        "#SPILL!" => ErrorValue::Spill,
        "#CALC!" => ErrorValue::Calc,
        "#BUSY!" => ErrorValue::Busy,
        _ => ErrorValue::Value,
    }
}
