use serde::{Deserialize, Serialize};

use crate::sheets::formula::stored::StoredRef;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum UnaryOp {
    Negate,
    Plus,
    Percent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BinaryOp {
    Add,
    Subtract,
    Multiply,
    Divide,
    Power,
    Concat,
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Reference3d {
    pub first: String,
    pub last: String,
    pub start: StoredRef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<StoredRef>,
}

impl Reference3d {
    #[must_use]
    pub fn into_expr(self) -> Expr {
        if !self.first.eq_ignore_ascii_case(&self.last) {
            return Expr::Reference3d(Box::new(self));
        }
        let on = |mut corner: StoredRef| {
            corner.sheet = Some(self.first.clone());
            corner
        };
        match self.end.clone() {
            Some(end) => Expr::Range(on(self.start.clone()), end),
            None => Expr::Reference(on(self.start.clone())),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Expr {
    Number(f64),
    Bool(bool),
    Text(String),
    Error(String),
    Reference(StoredRef),
    Range(StoredRef, StoredRef),
    Reference3d(Box<Reference3d>),
    Name(String),
    Call {
        callee: Box<Expr>,
        args: Vec<Expr>,
    },
    Empty,
    Raw(String),
    StructuredRef {
        table: Option<String>,
        spec: String,
    },
    Unary {
        op: UnaryOp,
        operand: Box<Expr>,
    },
    Binary {
        op: BinaryOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    Array(Vec<Vec<Expr>>),
    Function {
        name: String,
        args: Vec<Expr>,
    },
}

impl Expr {
    #[must_use]
    pub fn fingerprint(&self) -> u64 {
        use std::hash::Hasher;
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.hash_into(&mut hasher);
        hasher.finish()
    }

    fn hash_into(&self, state: &mut impl std::hash::Hasher) {
        use std::hash::Hash;
        std::mem::discriminant(self).hash(state);
        match self {
            Expr::Number(n) => n.to_bits().hash(state),
            Expr::Bool(b) => b.hash(state),
            Expr::Text(s) | Expr::Error(s) | Expr::Name(s) | Expr::Raw(s) => s.hash(state),
            Expr::Reference(r) => r.hash(state),
            Expr::Range(a, b) => {
                a.hash(state);
                b.hash(state);
            }
            Expr::Reference3d(r) => {
                r.first.hash(state);
                r.last.hash(state);
                r.start.hash(state);
                r.end.hash(state);
            }
            Expr::Call { callee, args } => {
                callee.hash_into(state);
                args.len().hash(state);
                for arg in args {
                    arg.hash_into(state);
                }
            }
            Expr::Empty => {}
            Expr::StructuredRef { table, spec } => {
                table.hash(state);
                spec.hash(state);
            }
            Expr::Unary { op, operand } => {
                op.hash(state);
                operand.hash_into(state);
            }
            Expr::Binary { op, left, right } => {
                op.hash(state);
                left.hash_into(state);
                right.hash_into(state);
            }
            Expr::Array(rows) => {
                rows.len().hash(state);
                for row in rows {
                    row.len().hash(state);
                    for item in row {
                        item.hash_into(state);
                    }
                }
            }
            Expr::Function { name, args } => {
                name.hash(state);
                args.len().hash(state);
                for arg in args {
                    arg.hash_into(state);
                }
            }
        }
    }
}
