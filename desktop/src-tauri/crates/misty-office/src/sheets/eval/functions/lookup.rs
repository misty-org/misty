use super::*;

pub(crate) struct Grid {
    pub(crate) rows: usize,
    pub(crate) cols: usize,
    pub(crate) cells: Vec<Value>,
}

impl Grid {
    pub(crate) fn get(&self, row: usize, col: usize) -> &Value {
        &self.cells[row * self.cols + col]
    }
}

pub(crate) fn eval_range_2d(
    ev: &mut Evaluator<'_>,
    sheet: usize,
    arg: &Expr,
) -> Result<Grid, ErrorValue> {
    if let Expr::Range(a, b) = arg {
        let target = ev.resolve_sheet(&a.sheet, sheet).ok_or(ErrorValue::Ref)?;
        let (r0, c0, r1, c1) = ev.range_bounds(target, a, b);
        let area = (r1 - r0 + 1) as u64 * (c1 - c0 + 1) as u64;
        if area > MAX_RANGE_CELLS {
            return Err(ErrorValue::Num);
        }
        let rows = (r1 - r0 + 1) as usize;
        let cols = (c1 - c0 + 1) as usize;
        let mut cells = Vec::with_capacity(rows * cols);
        for row in r0..=r1 {
            for col in c0..=c1 {
                cells.push(ev.eval_cell(target, CellRef::new(row, col)));
            }
        }
        Ok(Grid { rows, cols, cells })
    } else {
        match ev.eval_expr_array(sheet, arg) {
            Value::Array { rows, cols, cells } => Ok(Grid { rows, cols, cells }),
            other => Ok(Grid {
                rows: 1,
                cols: 1,
                cells: vec![other],
            }),
        }
    }
}

pub(crate) fn loose_cmp(a: &Value, b: &Value) -> Option<Ordering> {
    match (numeric_of(a), numeric_of(b)) {
        (Some(x), Some(y)) => crate::sheets::eval::approx::approx_cmp(x, y),
        _ => {
            let sa = a.as_text().unwrap_or_default().to_uppercase();
            let sb = b.as_text().unwrap_or_default().to_uppercase();
            Some(sa.cmp(&sb))
        }
    }
}

pub(crate) fn numeric_of(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => Some(*n),
        Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        _ => None,
    }
}

pub(crate) fn eval_vlookup(
    ev: &mut Evaluator<'_>,
    sheet: usize,
    args: &[Expr],
    vertical: bool,
) -> Value {
    if args.len() < 3 || args.len() > 4 {
        return Value::Error(ErrorValue::Value);
    }
    let key = ev.eval_expr(sheet, &args[0]);
    if let Some(e) = key.as_error() {
        return Value::Error(e);
    }
    let grid = match eval_range_2d(ev, sheet, &args[1]) {
        Ok(g) => g,
        Err(e) => return Value::Error(e),
    };
    let index = match ev.eval_expr(sheet, &args[2]).as_number() {
        Ok(n) => n as i64,
        Err(e) => return Value::Error(e),
    };
    let approximate = match args.get(3) {
        Some(a) => match ev.eval_expr(sheet, a).as_bool() {
            Ok(b) => b,
            Err(e) => return Value::Error(e),
        },
        None => true,
    };
    if index < 1 {
        return Value::Error(ErrorValue::Value);
    }
    let index = index as usize;
    let (search_len, index_bound) = if vertical {
        (grid.rows, grid.cols)
    } else {
        (grid.cols, grid.rows)
    };
    if index > index_bound {
        return Value::Error(ErrorValue::Ref);
    }
    let at = |g: &Grid, i: usize| -> Value {
        if vertical {
            g.get(i, 0).clone()
        } else {
            g.get(0, i).clone()
        }
    };
    let found = if approximate {
        let mut best: Option<usize> = None;
        for i in 0..search_len {
            match loose_cmp(&at(&grid, i), &key) {
                Some(Ordering::Less) | Some(Ordering::Equal) => best = Some(i),
                _ => break,
            }
        }
        best
    } else {
        (0..search_len).find(|&i| loose_cmp(&at(&grid, i), &key) == Some(Ordering::Equal))
    };
    match found {
        Some(i) if vertical => grid.get(i, index - 1).clone(),
        Some(i) => grid.get(index - 1, i).clone(),
        None => Value::Error(ErrorValue::Na),
    }
}

pub(crate) fn eval_index(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    if args.len() < 2 || args.len() > 3 {
        return Value::Error(ErrorValue::Value);
    }
    let grid = match eval_range_2d(ev, sheet, &args[0]) {
        Ok(g) => g,
        Err(e) => return Value::Error(e),
    };
    let first = match ev.eval_expr(sheet, &args[1]).as_number() {
        Ok(n) => n as i64,
        Err(e) => return Value::Error(e),
    };
    let second = match args.get(2) {
        Some(a) => match ev.eval_expr(sheet, a).as_number() {
            Ok(n) => Some(n as i64),
            Err(e) => return Value::Error(e),
        },
        None => None,
    };
    let (row, col) = match second {
        Some(c) => (first, c),
        None => {
            if grid.rows == 1 {
                (1, first)
            } else if grid.cols == 1 {
                (first, 1)
            } else {
                return Value::Error(ErrorValue::Ref);
            }
        }
    };
    if row < 0 || col < 0 || row as usize > grid.rows || col as usize > grid.cols {
        return Value::Error(ErrorValue::Ref);
    }
    let rows: Vec<usize> = if row == 0 {
        (0..grid.rows).collect()
    } else {
        vec![row as usize - 1]
    };
    let cols: Vec<usize> = if col == 0 {
        (0..grid.cols).collect()
    } else {
        vec![col as usize - 1]
    };
    if rows.len() == 1 && cols.len() == 1 {
        return grid.get(rows[0], cols[0]).clone();
    }
    let mut cells = Vec::with_capacity(rows.len() * cols.len());
    for &r in &rows {
        for &c in &cols {
            cells.push(grid.get(r, c).clone());
        }
    }
    Value::Array {
        rows: rows.len(),
        cols: cols.len(),
        cells,
    }
}

pub(crate) fn eval_match(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    if args.len() < 2 || args.len() > 3 {
        return Value::Error(ErrorValue::Value);
    }
    let key = ev.eval_expr(sheet, &args[0]);
    if let Some(e) = key.as_error() {
        return Value::Error(e);
    }
    let grid = match eval_range_2d(ev, sheet, &args[1]) {
        Ok(g) => g,
        Err(e) => return Value::Error(e),
    };
    let match_type = match args.get(2) {
        Some(a) => match ev.eval_expr(sheet, a).as_number() {
            Ok(n) => n as i64,
            Err(e) => return Value::Error(e),
        },
        None => 1,
    };
    let line: Vec<&Value> = grid.cells.iter().collect();
    let found = match match_type {
        0 => line
            .iter()
            .position(|v| loose_cmp(v, &key) == Some(Ordering::Equal)),
        1 => {
            let mut best = None;
            for (i, v) in line.iter().enumerate() {
                match loose_cmp(v, &key) {
                    Some(Ordering::Less) | Some(Ordering::Equal) => best = Some(i),
                    _ => break,
                }
            }
            best
        }
        _ => {
            let mut best = None;
            for (i, v) in line.iter().enumerate() {
                match loose_cmp(v, &key) {
                    Some(Ordering::Greater) | Some(Ordering::Equal) => best = Some(i),
                    _ => break,
                }
            }
            best
        }
    };
    match found {
        Some(i) => Value::Number(i as f64 + 1.0),
        None => Value::Error(ErrorValue::Na),
    }
}

pub(crate) fn eval_choose(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    if args.len() < 2 {
        return Value::Error(ErrorValue::Value);
    }
    let choices = &args[1..];
    let index = match ev.eval_expr_array(sheet, &args[0]) {
        Value::Array { rows, cols, cells } => {
            return choose_each(ev, sheet, choices, rows, cols, &cells);
        }
        scalar => scalar,
    };
    let index = match index.as_number() {
        Ok(n) => n as i64,
        Err(e) => return Value::Error(e),
    };
    if index < 1 || index as usize > choices.len() {
        return Value::Error(ErrorValue::Value);
    }
    ev.eval_expr(sheet, &choices[index as usize - 1])
}

fn choose_each(
    ev: &mut Evaluator<'_>,
    sheet: usize,
    choices: &[Expr],
    rows: usize,
    cols: usize,
    indexes: &[Value],
) -> Value {
    let pick_of = |v: &Value| match v {
        Value::Error(e) => Err(*e),
        v => match v.as_number() {
            Ok(n) if n >= 1.0 && (n as usize) <= choices.len() => Ok(n as usize - 1),
            Ok(_) => Err(ErrorValue::Value),
            Err(e) => Err(e),
        },
    };
    let mut chosen: Vec<Option<Value>> = vec![None; choices.len()];
    for index in indexes {
        if let Ok(i) = pick_of(index)
            && chosen[i].is_none()
        {
            chosen[i] = Some(ev.eval_expr_array(sheet, &choices[i]));
        }
    }
    let shapes: Vec<&Value> = chosen.iter().flatten().collect();
    let (mut out_rows, mut out_cols) = crate::sheets::eval::value::broadcast_shape(&shapes);
    out_rows = out_rows.max(rows);
    out_cols = out_cols.max(cols);
    if let Err(e) = super::checked_array_size(out_rows, out_cols) {
        return Value::Error(e);
    }
    let index_array = Value::Array {
        rows,
        cols,
        cells: indexes.to_vec(),
    };
    let mut cells = Vec::with_capacity(out_rows * out_cols);
    for r in 0..out_rows {
        for c in 0..out_cols {
            cells.push(match pick_of(&index_array.broadcast_at(r, c)) {
                Ok(i) => chosen[i]
                    .as_ref()
                    .map_or(Value::Error(ErrorValue::Value), |v| v.broadcast_at(r, c)),
                Err(e) => Value::Error(e),
            });
        }
    }
    Value::Array {
        rows: out_rows,
        cols: out_cols,
        cells,
    }
}

pub(crate) fn eval_dim(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr], rows: bool) -> Value {
    if args.len() != 1 {
        return Value::Error(ErrorValue::Value);
    }
    match args.first() {
        Some(Expr::Range(a, b)) => match (a.resolve(ev.origin()), b.resolve(ev.origin())) {
            (Some(a), Some(b)) => {
                let n = if rows {
                    a.row.abs_diff(b.row)
                } else {
                    a.col.abs_diff(b.col)
                };
                Value::Number(f64::from(n) + 1.0)
            }
            _ => Value::Error(ErrorValue::Ref),
        },
        Some(Expr::Reference(_)) => Value::Number(1.0),
        Some(other) => match ev.eval_expr_array(sheet, other) {
            Value::Error(e) => Value::Error(e),
            v => {
                let (r, c) = v.shape();
                Value::Number(if rows { r } else { c } as f64)
            }
        },
        None => Value::Error(ErrorValue::Value),
    }
}

pub(crate) fn eval_row_col(ev: &mut Evaluator<'_>, args: &[Expr], row: bool) -> Value {
    let index = match args.first() {
        None => match ev.current_cell() {
            Some((_, at)) => {
                if row {
                    at.row
                } else {
                    at.col
                }
            }
            None => return Value::Error(ErrorValue::Value),
        },
        Some(Expr::Reference(r)) => {
            let Some(at) = r.resolve(ev.origin()) else {
                return Value::Error(ErrorValue::Ref);
            };
            if row { at.row } else { at.col }
        }
        Some(Expr::Range(a, _)) => {
            let Some(at) = a.resolve(ev.origin()) else {
                return Value::Error(ErrorValue::Ref);
            };
            if row { at.row } else { at.col }
        }
        Some(_) => return Value::Error(ErrorValue::Value),
    };
    Value::Number((index + 1) as f64)
}

pub(crate) fn eval_address(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    if args.is_empty() || args.len() > 5 {
        return Value::Error(ErrorValue::Value);
    }
    let mut number = |i: usize, default: f64| -> Result<f64, Value> {
        match args.get(i) {
            Some(a) => ev.eval_expr(sheet, a).as_number().map_err(Value::Error),
            None => Ok(default),
        }
    };
    let row = match number(0, 1.0) {
        Ok(v) => v as i64,
        Err(e) => return e,
    };
    let col = match number(1, 1.0) {
        Ok(v) => v as i64,
        Err(e) => return e,
    };
    let abs = match number(2, 1.0) {
        Ok(v) => v as i64,
        Err(e) => return e,
    };
    if row < 1 || col < 1 || !(1..=4).contains(&abs) {
        return Value::Error(ErrorValue::Value);
    }
    let (row_abs, col_abs) = match abs {
        1 => (true, true),
        2 => (true, false),
        3 => (false, true),
        _ => (false, false),
    };
    let letters = crate::sheets::formula::column_to_letters((col - 1) as u32);
    let mut out = format!(
        "{}{letters}{}{row}",
        if col_abs { "$" } else { "" },
        if row_abs { "$" } else { "" }
    );
    if let Some(arg) = args.get(4) {
        match ev.eval_expr(sheet, arg) {
            Value::Text(name) if !name.is_empty() => out = format!("{name}!{out}"),
            Value::Error(e) => return Value::Error(e),
            _ => {}
        }
    }
    Value::Text(out)
}

pub(crate) fn eval_areas(args: &[Expr]) -> Value {
    match args {
        [Expr::Reference(_) | Expr::Range(..) | Expr::StructuredRef { .. }] => Value::Number(1.0),
        [_] => Value::Error(ErrorValue::Value),
        _ => Value::Error(ErrorValue::Value),
    }
}

pub(crate) fn eval_lookup(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    if args.len() < 2 || args.len() > 3 {
        return Value::Error(ErrorValue::Value);
    }
    let target = ev.eval_expr(sheet, &args[0]);
    if let Value::Error(e) = target {
        return Value::Error(e);
    }
    if !matches!(args[1], Expr::Range(..) | Expr::StructuredRef { .. }) {
        return lookup_in_arrays(ev, sheet, &target, args);
    }
    let Some(lookup) = range_cells(ev, sheet, &args[1]) else {
        return Value::Error(ErrorValue::Value);
    };
    let result = match args.get(2) {
        Some(a) => match range_cells(ev, sheet, a) {
            Some(cells) => Some(cells),
            None => return Value::Error(ErrorValue::Value),
        },
        None => None,
    };

    let mut best: Option<usize> = None;
    for (i, at) in lookup.1.iter().enumerate() {
        let value = ev.eval_cell(lookup.0, *at);
        if matches!(loose_cmp(&value, &target), Some(Ordering::Greater)) {
            break;
        }
        if loose_cmp(&value, &target).is_some() {
            best = Some(i);
        }
    }
    let Some(index) = best else {
        return Value::Error(ErrorValue::Na);
    };
    match result {
        Some((rs, cells)) => match cells.get(index) {
            Some(at) => ev.eval_cell(rs, *at),
            None => Value::Error(ErrorValue::Na),
        },
        None => ev.eval_cell(lookup.0, lookup.1[index]),
    }
}

fn lookup_in_arrays(ev: &mut Evaluator<'_>, sheet: usize, target: &Value, args: &[Expr]) -> Value {
    let grid = match eval_range_2d(ev, sheet, &args[1]) {
        Ok(g) => g,
        Err(e) => return Value::Error(e),
    };
    let (keys, results): (Vec<Value>, Vec<Value>) = match args.get(2) {
        Some(result) => {
            let result = match eval_range_2d(ev, sheet, result) {
                Ok(g) => g,
                Err(e) => return Value::Error(e),
            };
            (grid.cells, result.cells)
        }
        None if grid.cols > grid.rows => (
            (0..grid.cols).map(|c| grid.get(0, c).clone()).collect(),
            (0..grid.cols)
                .map(|c| grid.get(grid.rows - 1, c).clone())
                .collect(),
        ),
        None => (
            (0..grid.rows).map(|r| grid.get(r, 0).clone()).collect(),
            (0..grid.rows)
                .map(|r| grid.get(r, grid.cols - 1).clone())
                .collect(),
        ),
    };
    let mut best: Option<usize> = None;
    for (i, value) in keys.iter().enumerate() {
        match loose_cmp(value, target) {
            Some(Ordering::Greater) => break,
            Some(_) => best = Some(i),
            None => {}
        }
    }
    match best.and_then(|i| results.get(i)) {
        Some(v) => v.clone(),
        None => Value::Error(ErrorValue::Na),
    }
}

pub(crate) fn range_cells(
    ev: &mut Evaluator<'_>,
    sheet: usize,
    expr: &Expr,
) -> Option<(usize, Vec<CellRef>)> {
    let (target, range) = match expr {
        Expr::Range(a, b) => {
            let target = ev.resolve_sheet(&a.sheet, sheet)?;
            (target, ev.range_bounds(target, a, b))
        }
        Expr::StructuredRef { table, spec } => {
            let (target, range) = ev.resolve_structured(sheet, table.as_deref(), spec).ok()?;
            (
                target,
                (
                    range.start.row,
                    range.start.col,
                    range.end.row,
                    range.end.col,
                ),
            )
        }
        Expr::Name(name) => {
            let (scope, formula) = ev.defined_formula(sheet, name)?;
            return match formula {
                Expr::Range(..) | Expr::StructuredRef { .. } => range_cells(ev, scope, &formula),
                Expr::Reference(r) => {
                    let target = ev.resolve_sheet(&r.sheet, scope)?;
                    let at = r.resolve(ev.origin())?;
                    Some((target, vec![CellRef::new(at.row, at.col)]))
                }
                _ => None,
            };
        }
        _ => return None,
    };
    let (r0, c0, r1, c1) = range;
    if (r1 - r0 + 1) as u64 * (c1 - c0 + 1) as u64 > MAX_RANGE_CELLS {
        return None;
    }
    let mut out = Vec::new();
    for row in r0..=r1 {
        for col in c0..=c1 {
            out.push(CellRef::new(row, col));
        }
    }
    Some((target, out))
}

pub(crate) fn eval_indirect(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    if args.is_empty() || args.len() > 2 {
        return Value::Error(ErrorValue::Value);
    }
    if let Some(arg) = args.get(1) {
        match ev.eval_expr(sheet, arg).as_bool() {
            Ok(true) => {}
            Ok(false) => return Value::Error(ErrorValue::Value),
            Err(e) => return Value::Error(e),
        }
    }
    let text = match ev.eval_expr(sheet, &args[0]) {
        Value::Text(t) => t,
        Value::Error(e) => return Value::Error(e),
        other => match other.as_number() {
            Ok(n) => n.to_string(),
            Err(e) => return Value::Error(e),
        },
    };
    let (sheet_name, cell) = match text.rsplit_once('!') {
        Some((name, cell)) => (Some(name.trim_matches('\'').to_owned()), cell),
        None => (None, text.as_str()),
    };
    let Some(mut reference) = crate::sheets::formula::parse_a1(cell) else {
        return Value::Error(ErrorValue::Ref);
    };
    reference.sheet = sheet_name;
    let reference =
        crate::sheets::formula::stored::ResolvedRef::from(&reference).store(ev.origin());
    ev.eval_expr(sheet, &Expr::Reference(reference))
}

pub(crate) fn eval_offset(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    if args.len() < 3 || args.len() > 5 {
        return Value::Error(ErrorValue::Value);
    }
    let Expr::Reference(base) = &args[0] else {
        return Value::Error(ErrorValue::Value);
    };
    let number = |ev: &mut Evaluator<'_>, i: usize, default: f64| -> Result<f64, Value> {
        match args.get(i) {
            Some(a) => ev.eval_expr(sheet, a).as_number().map_err(Value::Error),
            None => Ok(default),
        }
    };
    let rows = match number(ev, 1, 0.0) {
        Ok(v) => v as i64,
        Err(e) => return e,
    };
    let cols = match number(ev, 2, 0.0) {
        Ok(v) => v as i64,
        Err(e) => return e,
    };
    let height = match number(ev, 3, 1.0) {
        Ok(v) => v as i64,
        Err(e) => return e,
    };
    let width = match number(ev, 4, 1.0) {
        Ok(v) => v as i64,
        Err(e) => return e,
    };
    if height != 1 || width != 1 {
        return Value::Error(ErrorValue::Value);
    }
    let Some(base_at) = base.resolve(ev.origin()) else {
        return Value::Error(ErrorValue::Ref);
    };
    let row = i64::from(base_at.row) + rows;
    let col = i64::from(base_at.col) + cols;
    if row < 0 || col < 0 {
        return Value::Error(ErrorValue::Ref);
    }
    let target = crate::sheets::formula::stored::ResolvedRef {
        row: row as u32,
        col: col as u32,
        ..base_at
    }
    .store(ev.origin());
    ev.eval_expr(sheet, &Expr::Reference(target))
}
