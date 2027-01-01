use core::fmt;

use crate::sheets::formula::ast::{BinaryOp, Expr, UnaryOp};
use crate::sheets::formula::stored::{ABSOLUTE, Origin, StoredRef};

const PREFIX_BP: u8 = 50;

const ATOM_BP: u8 = u8::MAX;

const INTERSECTION_RIGHT_BP: u8 = 60;

fn binary_bp(op: BinaryOp) -> (u8, u8) {
    match op {
        BinaryOp::Equal
        | BinaryOp::NotEqual
        | BinaryOp::Less
        | BinaryOp::LessEqual
        | BinaryOp::Greater
        | BinaryOp::GreaterEqual => (5, 6),
        BinaryOp::Concat => (10, 11),
        BinaryOp::Add | BinaryOp::Subtract => (20, 21),
        BinaryOp::Multiply | BinaryOp::Divide => (30, 31),
        BinaryOp::Power => (40, 41),
    }
}

fn bp(expr: &Expr) -> (u8, u8) {
    match expr {
        Expr::Binary { op, .. } => binary_bp(*op),
        Expr::Unary {
            op: UnaryOp::Percent,
            ..
        } => (ATOM_BP, ATOM_BP),
        Expr::Unary { .. } => (PREFIX_BP, PREFIX_BP),
        Expr::Function { name, args }
            if name == crate::sheets::formula::parse::SINGLE && args.len() == 1 =>
        {
            (ATOM_BP, INTERSECTION_RIGHT_BP)
        }
        _ => (ATOM_BP, ATOM_BP),
    }
}

fn write_child(
    f: &mut fmt::Formatter<'_>,
    child: &Expr,
    origin: Origin,
    needs: bool,
) -> fmt::Result {
    let child = At(child, origin);
    if needs {
        write!(f, "({child})")
    } else {
        write!(f, "{child}")
    }
}

fn binary_symbol(op: BinaryOp) -> &'static str {
    match op {
        BinaryOp::Add => "+",
        BinaryOp::Subtract => "-",
        BinaryOp::Multiply => "*",
        BinaryOp::Divide => "/",
        BinaryOp::Power => "^",
        BinaryOp::Concat => "&",
        BinaryOp::Equal => "=",
        BinaryOp::NotEqual => "<>",
        BinaryOp::Less => "<",
        BinaryOp::LessEqual => "<=",
        BinaryOp::Greater => ">",
        BinaryOp::GreaterEqual => ">=",
    }
}

fn write_string_literal(f: &mut fmt::Formatter<'_>, text: &str) -> fmt::Result {
    f.write_str("\"")?;
    f.write_str(&text.replace('"', "\"\""))?;
    f.write_str("\"")
}

#[must_use]
pub fn print_at(expr: &Expr, origin: Origin) -> String {
    At(expr, origin).to_string()
}

struct At<'a>(&'a Expr, Origin);

impl fmt::Display for Expr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", At(self, ABSOLUTE))
    }
}

impl fmt::Display for At<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let origin = self.1;
        match self.0 {
            Expr::Unary { op, operand } => match op {
                UnaryOp::Negate => {
                    f.write_str("-")?;
                    write_child(f, operand, origin, bp(operand).0 < PREFIX_BP)
                }
                UnaryOp::Plus => {
                    f.write_str("+")?;
                    write_child(f, operand, origin, bp(operand).0 < PREFIX_BP)
                }
                UnaryOp::Percent => {
                    write_child(f, operand, origin, bp(operand).1 < ATOM_BP)?;
                    f.write_str("%")
                }
            },
            Expr::Binary { op, left, right } => {
                let (lbp, rbp) = binary_bp(*op);
                write_child(f, left, origin, bp(left).1 <= lbp)?;
                f.write_str(binary_symbol(*op))?;
                write_child(f, right, origin, bp(right).0 < rbp)
            }
            other => write_operand(f, other, origin),
        }
    }
}

#[inline(never)]
fn write_operand(f: &mut fmt::Formatter<'_>, expr: &Expr, origin: Origin) -> fmt::Result {
    match expr {
        Expr::Number(n) => write!(f, "{n}"),
        Expr::Bool(b) => f.write_str(if *b { "TRUE" } else { "FALSE" }),
        Expr::Text(s) => write_string_literal(f, s),
        Expr::Error(s) => f.write_str(s),
        Expr::Reference(r) => write_ref(f, r, origin),
        Expr::Range(a, b) => {
            write_ref(f, a, origin)?;
            f.write_str(":")?;
            write_ref(f, b, origin)
        }
        Expr::Reference3d(r) => write_3d(f, r, origin),
        Expr::Raw(text) => write!(f, "{text}"),
        Expr::Empty => Ok(()),
        Expr::Call { callee, args } => write_call(f, callee, args, origin),
        Expr::Name(name) => f.write_str(name),
        Expr::StructuredRef { table, spec } => {
            if let Some(table) = table {
                f.write_str(table)?;
            }
            write!(f, "[{spec}]")
        }
        Expr::Array(rows) => write_array(f, rows, origin),
        Expr::Function { name, args }
            if name == crate::sheets::formula::parse::ANCHORARRAY && spill_anchor(args) =>
        {
            write_spill(f, &args[0], origin)
        }
        Expr::Function { name, args }
            if name == crate::sheets::formula::parse::SINGLE && args.len() == 1 =>
        {
            write_intersection(f, &args[0], origin)
        }
        Expr::Function { name, args } => {
            f.write_str(name)?;
            f.write_str("(")?;
            for (i, arg) in args.iter().enumerate() {
                if i > 0 {
                    f.write_str(",")?;
                }
                write!(f, "{}", At(arg, origin))?;
            }
            f.write_str(")")
        }
        Expr::Unary { .. } | Expr::Binary { .. } => write!(f, "{}", At(expr, origin)),
    }
}

#[inline(never)]
fn write_array(f: &mut fmt::Formatter<'_>, rows: &[Vec<Expr>], origin: Origin) -> fmt::Result {
    f.write_str("{")?;
    for (r, row) in rows.iter().enumerate() {
        if r > 0 {
            f.write_str(";")?;
        }
        for (c, item) in row.iter().enumerate() {
            if c > 0 {
                f.write_str(",")?;
            }
            write!(f, "{}", At(item, origin))?;
        }
    }
    f.write_str("}")
}

#[inline(never)]
fn write_3d(
    f: &mut fmt::Formatter<'_>,
    r: &crate::sheets::formula::ast::Reference3d,
    origin: Origin,
) -> fmt::Result {
    if r.start.at(origin).is_none() || r.end.as_ref().is_some_and(|e| e.at(origin).is_none()) {
        return f.write_str("#REF!");
    }
    let quote = crate::sheets::formula::reference::sheet_name_needs_quoting(&r.first)
        || crate::sheets::formula::reference::sheet_name_needs_quoting(&r.last);
    if quote {
        write!(
            f,
            "'{}:{}'!",
            r.first.replace('\'', "''"),
            r.last.replace('\'', "''")
        )?;
    } else {
        write!(f, "{}:{}!", r.first, r.last)?;
    }
    write_ref(f, &r.start, origin)?;
    if let Some(end) = &r.end {
        f.write_str(":")?;
        write_ref(f, end, origin)?;
    }
    Ok(())
}

#[inline(never)]
fn write_spill(f: &mut fmt::Formatter<'_>, anchor: &Expr, origin: Origin) -> fmt::Result {
    if let Expr::Reference(r) = anchor
        && r.at(origin).is_none()
    {
        return f.write_str("#REF!");
    }
    write!(f, "{}#", At(anchor, origin))
}

#[inline(never)]
fn write_intersection(f: &mut fmt::Formatter<'_>, operand: &Expr, origin: Origin) -> fmt::Result {
    f.write_str("@")?;
    let nested = matches!(operand, Expr::Function { name, args }
        if name == crate::sheets::formula::parse::SINGLE && args.len() == 1);
    write_child(f, operand, origin, nested || bp(operand).0 < ATOM_BP)
}

#[inline(never)]
fn write_call(
    f: &mut fmt::Formatter<'_>,
    callee: &Expr,
    args: &[Expr],
    origin: Origin,
) -> fmt::Result {
    match callee {
        Expr::Function { name, args: inner }
            if name == crate::sheets::formula::parse::SINGLE && inner.len() == 1 =>
        {
            write!(
                f,
                "{}({})(",
                crate::sheets::formula::parse::SINGLE,
                At(&inner[0], origin)
            )?;
        }
        Expr::Function { name, args: inner }
            if name == crate::sheets::formula::parse::ANCHORARRAY && spill_anchor(inner) =>
        {
            write!(
                f,
                "{}({})(",
                crate::sheets::formula::parse::ANCHORARRAY,
                At(&inner[0], origin)
            )?;
        }
        _ => write!(f, "{}(", At(callee, origin))?,
    }
    for (i, a) in args.iter().enumerate() {
        if i > 0 {
            f.write_str(",")?;
        }
        write!(f, "{}", At(a, origin))?;
    }
    f.write_str(")")
}

fn spill_anchor(args: &[Expr]) -> bool {
    match args {
        [Expr::Reference(r)] => !r.row_implicit && !r.col_implicit,
        [Expr::Name(_)] => true,
        _ => false,
    }
}

fn write_ref(f: &mut fmt::Formatter<'_>, reference: &StoredRef, origin: Origin) -> fmt::Result {
    match reference.at(origin) {
        Some(absolute) => write!(f, "{absolute}"),
        None => f.write_str("#REF!"),
    }
}
