use crate::sheets::formula::Expr;

use crate::sheets::eval::eval::Evaluator;
use crate::sheets::eval::value::Value;

use super::{checked_array_size, dispatch};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ParamKind {
    Scalar,
    Array,
}

use ParamKind::{Array as A, Scalar as S};

const SCALARS: &[ParamKind] = &[S];

const PARAM_KINDS: &[(&str, &[ParamKind])] = &[
    ("ABS", SCALARS),
    ("ACOS", SCALARS),
    ("ACOSH", SCALARS),
    ("ACOT", SCALARS),
    ("ACOTH", SCALARS),
    ("ASIN", SCALARS),
    ("ASINH", SCALARS),
    ("ATAN", SCALARS),
    ("ATAN2", SCALARS),
    ("ATANH", SCALARS),
    ("AVERAGEIF", &[A, S, A]),
    ("BASE", SCALARS),
    ("CEILING", SCALARS),
    ("CEILING.MATH", SCALARS),
    ("CEILING.PRECISE", SCALARS),
    ("CHAR", SCALARS),
    ("CLEAN", SCALARS),
    ("CODE", SCALARS),
    ("COMBIN", SCALARS),
    ("COMBINA", SCALARS),
    ("CONCATENATE", SCALARS),
    ("COS", SCALARS),
    ("COSH", SCALARS),
    ("COT", SCALARS),
    ("COTH", SCALARS),
    ("COUNTIF", &[A, S]),
    ("CSC", SCALARS),
    ("CSCH", SCALARS),
    ("DATE", SCALARS),
    ("DAY", SCALARS),
    ("DAYS", SCALARS),
    ("DECIMAL", SCALARS),
    ("DEGREES", SCALARS),
    ("EDATE", SCALARS),
    ("EOMONTH", SCALARS),
    ("EVEN", SCALARS),
    ("EXACT", SCALARS),
    ("EXP", SCALARS),
    ("FACT", SCALARS),
    ("FACTDOUBLE", SCALARS),
    ("FIND", SCALARS),
    ("FIXED", SCALARS),
    ("FLOOR", SCALARS),
    ("FLOOR.MATH", SCALARS),
    ("FLOOR.PRECISE", SCALARS),
    ("HOUR", SCALARS),
    ("INT", SCALARS),
    ("ISBLANK", SCALARS),
    ("ISERR", SCALARS),
    ("ISERROR", SCALARS),
    ("ISEVEN", SCALARS),
    ("ISLOGICAL", SCALARS),
    ("ISNA", SCALARS),
    ("ISNONTEXT", SCALARS),
    ("ISNUMBER", SCALARS),
    ("ISO.CEILING", SCALARS),
    ("ISODD", SCALARS),
    ("ISOWEEKNUM", SCALARS),
    ("ISTEXT", SCALARS),
    ("LEFT", SCALARS),
    ("LEN", SCALARS),
    ("LN", SCALARS),
    ("LOG", SCALARS),
    ("LOG10", SCALARS),
    ("LOWER", SCALARS),
    ("MID", SCALARS),
    ("MINUTE", SCALARS),
    ("MOD", SCALARS),
    ("MONTH", SCALARS),
    ("MROUND", SCALARS),
    ("NOT", SCALARS),
    ("NUMBERVALUE", SCALARS),
    ("ODD", SCALARS),
    ("PERMUT", SCALARS),
    ("POWER", SCALARS),
    ("PROPER", SCALARS),
    ("QUOTIENT", SCALARS),
    ("RADIANS", SCALARS),
    ("REPLACE", SCALARS),
    ("REPT", SCALARS),
    ("RIGHT", SCALARS),
    ("ROMAN", SCALARS),
    ("ROUND", SCALARS),
    ("ROUNDDOWN", SCALARS),
    ("ROUNDUP", SCALARS),
    ("SEARCH", SCALARS),
    ("SEC", SCALARS),
    ("SECH", SCALARS),
    ("SECOND", SCALARS),
    ("SIGN", SCALARS),
    ("SIN", SCALARS),
    ("SINH", SCALARS),
    ("SQRT", SCALARS),
    ("SQRTPI", SCALARS),
    ("SUBSTITUTE", SCALARS),
    ("SUMIF", &[A, S, A]),
    ("TAN", SCALARS),
    ("TANH", SCALARS),
    ("TEXT", SCALARS),
    ("TIME", SCALARS),
    ("TRIM", SCALARS),
    ("TRUNC", SCALARS),
    ("UNICHAR", SCALARS),
    ("UNICODE", SCALARS),
    ("UPPER", SCALARS),
    ("VALUE", SCALARS),
    ("WEEKDAY", SCALARS),
    ("WEEKNUM", SCALARS),
    ("YEAR", SCALARS),
];

fn param_kinds(name: &str) -> Option<&'static [ParamKind]> {
    PARAM_KINDS
        .binary_search_by(|(n, _)| (*n).cmp(name))
        .ok()
        .map(|i| PARAM_KINDS[i].1)
}

fn kind_at(kinds: &[ParamKind], index: usize) -> ParamKind {
    kinds
        .get(index)
        .or_else(|| kinds.last())
        .copied()
        .unwrap_or(ParamKind::Array)
}

#[cfg(test)]
pub(crate) fn lifted_functions() -> impl Iterator<Item = &'static str> {
    PARAM_KINDS.iter().map(|(n, _)| *n)
}

fn may_be_array(expr: &Expr) -> bool {
    match expr {
        Expr::Number(_)
        | Expr::Bool(_)
        | Expr::Text(_)
        | Expr::Error(_)
        | Expr::Reference(_)
        | Expr::Empty
        | Expr::Raw(_)
        | Expr::Reference3d(_) => false,
        Expr::StructuredRef { .. } => true,
        Expr::Unary { operand, .. } => may_be_array(operand),
        Expr::Binary { left, right, .. } => may_be_array(left) || may_be_array(right),
        Expr::Function { name, args } => match param_kinds(name) {
            Some(kinds) => args
                .iter()
                .enumerate()
                .any(|(i, a)| kind_at(kinds, i) == ParamKind::Scalar && may_be_array(a)),
            None => true,
        },
        Expr::Array(rows) => rows.len() > 1 || rows.first().is_some_and(|r| r.len() > 1),
        Expr::Range(..) | Expr::Name(_) | Expr::Call { .. } => true,
    }
}

fn bound_name(index: usize) -> String {
    format!("\u{1}lift{index}")
}

pub(crate) fn call_lifted(
    ev: &mut Evaluator<'_>,
    sheet: usize,
    name: &str,
    args: &[Expr],
) -> Option<Value> {
    let kinds = param_kinds(name)?;
    let positions: Vec<usize> = args
        .iter()
        .enumerate()
        .filter(|(i, a)| kind_at(kinds, *i) == ParamKind::Scalar && may_be_array(a))
        .map(|(i, _)| i)
        .collect();
    if positions.is_empty() {
        return None;
    }

    let values: Vec<Value> = positions
        .iter()
        .map(|&i| ev.eval_expr_array(sheet, &args[i]))
        .collect();

    let mut call: Vec<Expr> = args.to_vec();
    for (k, &i) in positions.iter().enumerate() {
        call[i] = Expr::Name(bound_name(k));
    }
    let mark = ev.scope_len();

    let is_block = |v: &Value| {
        let (r, c) = v.shape();
        r * c > 1
    };
    if !values.iter().any(is_block) {
        for (k, v) in values.into_iter().enumerate() {
            ev.bind(bound_name(k), v);
        }
        let result = dispatch(ev, sheet, name, &call);
        ev.unbind_to(mark);
        return Some(result);
    }

    let refs: Vec<&Value> = values.iter().collect();
    let (rows, cols) = crate::sheets::eval::value::broadcast_shape(&refs);
    if let Err(e) = checked_array_size(rows, cols) {
        return Some(Value::Error(e));
    }
    for k in 0..values.len() {
        ev.bind(bound_name(k), Value::Empty);
    }
    let mut cells = Vec::with_capacity(rows * cols);
    for r in 0..rows {
        for c in 0..cols {
            for (k, v) in values.iter().enumerate() {
                ev.rebind(mark + k, v.broadcast_at(r, c));
            }
            cells.push(dispatch(ev, sheet, name, &call).scalar());
        }
    }
    ev.unbind_to(mark);
    Some(Value::Array { rows, cols, cells })
}
