use crate::sheets::model::{CellValue, ErrorValue, StringTable};

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Empty,
    Number(f64),
    Bool(bool),
    Text(String),
    Error(ErrorValue),
    Lambda(std::rc::Rc<LambdaValue>),
    Array {
        rows: usize,
        cols: usize,
        cells: Vec<Value>,
    },
}

impl Value {
    pub fn scalar(self) -> Value {
        match self {
            Value::Array { cells, .. } => cells.into_iter().next().unwrap_or(Value::Empty),
            other => other,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LambdaValue {
    pub params: Vec<String>,
    pub body: crate::sheets::formula::Expr,
    pub captured: Vec<(String, Value)>,
}

pub(crate) fn text_to_number(text: &str) -> Option<f64> {
    crate::sheets::io::entry::value_of(text, 0.0).map(|(n, _)| n)
}

pub fn number_to_text(n: f64) -> String {
    format!("{n}")
}

impl Value {
    pub fn as_number(&self) -> Result<f64, ErrorValue> {
        match self {
            Value::Lambda(_) => Err(ErrorValue::Value),
            Value::Array { cells, .. } => cells.first().map_or(Ok(0.0), Value::as_number),
            Value::Empty => Ok(0.0),
            Value::Number(n) => Ok(*n),
            Value::Bool(b) => Ok(if *b { 1.0 } else { 0.0 }),
            Value::Text(s) => text_to_number(s).ok_or(ErrorValue::Value),
            Value::Error(e) => Err(*e),
        }
    }

    pub fn as_text(&self) -> Result<String, ErrorValue> {
        match self {
            Value::Lambda(_) => Err(ErrorValue::Value),
            Value::Array { cells, .. } => cells
                .first()
                .map_or_else(|| Ok(String::new()), Value::as_text),
            Value::Empty => Ok(String::new()),
            Value::Number(n) => Ok(number_to_text(*n)),
            Value::Bool(b) => Ok(if *b { "TRUE" } else { "FALSE" }.to_owned()),
            Value::Text(s) => Ok(s.clone()),
            Value::Error(e) => Err(*e),
        }
    }

    pub fn as_bool(&self) -> Result<bool, ErrorValue> {
        match self {
            Value::Lambda(_) => Err(ErrorValue::Value),
            Value::Array { cells, .. } => cells.first().map_or(Ok(false), Value::as_bool),
            Value::Empty => Ok(false),
            Value::Number(n) => Ok(*n != 0.0),
            Value::Bool(b) => Ok(*b),
            Value::Text(s) if s.eq_ignore_ascii_case("true") => Ok(true),
            Value::Text(s) if s.eq_ignore_ascii_case("false") => Ok(false),
            Value::Text(_) => Err(ErrorValue::Value),
            Value::Error(e) => Err(*e),
        }
    }

    pub fn as_error(&self) -> Option<ErrorValue> {
        match self {
            Value::Error(e) => Some(*e),
            _ => None,
        }
    }
}

impl Value {
    pub(crate) fn shape(&self) -> (usize, usize) {
        match self {
            Value::Array { rows, cols, .. } => (*rows, *cols),
            _ => (1, 1),
        }
    }

    pub(crate) fn broadcast_at(&self, r: usize, c: usize) -> Value {
        match self {
            Value::Array { rows, cols, cells } => {
                let pick = |i: usize, n: usize| match n {
                    1 => Some(0),
                    _ if i < n => Some(i),
                    _ => None,
                };
                match (pick(r, *rows), pick(c, *cols)) {
                    (Some(rr), Some(cc)) => {
                        cells.get(rr * *cols + cc).cloned().unwrap_or(Value::Empty)
                    }
                    _ => Value::Error(ErrorValue::Na),
                }
            }
            other => other.clone(),
        }
    }
}

pub(crate) fn broadcast_shape(values: &[&Value]) -> (usize, usize) {
    values.iter().fold((1, 1), |(rows, cols), v| {
        let (r, c) = v.shape();
        (rows.max(r), cols.max(c))
    })
}

pub fn value_from_cell(value: &CellValue, strings: &StringTable) -> Value {
    match value {
        CellValue::Empty => Value::Empty,
        CellValue::Number(n) => Value::Number(*n),
        CellValue::Bool(b) => Value::Bool(*b),
        CellValue::Error(e) => Value::Error(*e),
        CellValue::SharedString(id) | CellValue::InlineString(id) => {
            Value::Text(strings.get(*id).unwrap_or_default().to_owned())
        }
    }
}
