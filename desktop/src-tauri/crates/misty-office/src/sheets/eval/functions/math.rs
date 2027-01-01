use super::*;

pub(crate) fn eval_product(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    match flatten_numbers(ev, sheet, args) {
        Ok(ns) if ns.is_empty() => Value::Number(0.0),
        Ok(ns) => Value::Number(ns.iter().product()),
        Err(e) => Value::Error(e),
    }
}

#[derive(Clone, Copy)]
pub(crate) enum RoundDir {
    Up,
    Down,
}

pub(crate) fn eval_round_dir(
    ev: &mut Evaluator<'_>,
    sheet: usize,
    args: &[Expr],
    dir: RoundDir,
) -> Value {
    if args.len() != 2 {
        return Value::Error(ErrorValue::Value);
    }
    let value = match ev.eval_expr(sheet, &args[0]).as_number() {
        Ok(n) => n,
        Err(e) => return Value::Error(e),
    };
    let digits = match ev.eval_expr(sheet, &args[1]).as_number() {
        Ok(n) => n as i32,
        Err(e) => return Value::Error(e),
    };
    let factor = 10f64.powi(digits);
    let scaled = (value * factor).abs();
    let rounded = match dir {
        RoundDir::Up => scaled.ceil(),
        RoundDir::Down => scaled.floor(),
    };
    Value::Number(value.signum() * rounded / factor)
}

pub(crate) fn eval_trunc(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    if args.is_empty() || args.len() > 2 {
        return Value::Error(ErrorValue::Value);
    }
    let value = match ev.eval_expr(sheet, &args[0]).as_number() {
        Ok(n) => n,
        Err(e) => return Value::Error(e),
    };
    let digits = match args.get(1) {
        Some(a) => match ev.eval_expr(sheet, a).as_number() {
            Ok(n) => n as i32,
            Err(e) => return Value::Error(e),
        },
        None => 0,
    };
    let factor = 10f64.powi(digits);
    Value::Number((value * factor).trunc() / factor)
}

pub(crate) fn eval_ceiling_floor(
    ev: &mut Evaluator<'_>,
    sheet: usize,
    args: &[Expr],
    up: bool,
) -> Value {
    let Some((num, sig)) = two_numbers(ev, sheet, args) else {
        return Value::Error(ErrorValue::Value);
    };
    let (num, sig) = match (num, sig) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(e), _) | (_, Err(e)) => return Value::Error(e),
    };
    if sig == 0.0 {
        return Value::Number(0.0);
    }
    if num != 0.0 && num.signum() != sig.signum() {
        return Value::Error(ErrorValue::Num);
    }
    let quotient = num / sig;
    let rounded = if up {
        quotient.ceil()
    } else {
        quotient.floor()
    };
    Value::Number(rounded * sig)
}

pub(crate) fn eval_sign(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    let Some(arg) = args.first() else {
        return Value::Error(ErrorValue::Value);
    };
    match ev.eval_expr(sheet, arg).as_number() {
        Ok(n) if n > 0.0 => Value::Number(1.0),
        Ok(n) if n < 0.0 => Value::Number(-1.0),
        Ok(_) => Value::Number(0.0),
        Err(e) => Value::Error(e),
    }
}

pub(crate) fn eval_parity(
    ev: &mut Evaluator<'_>,
    sheet: usize,
    args: &[Expr],
    even: bool,
) -> Value {
    let Some(arg) = args.first() else {
        return Value::Error(ErrorValue::Value);
    };
    match ev.eval_expr(sheet, arg).as_number() {
        Ok(n) => Value::Bool(((n.trunc() as i64).rem_euclid(2) == 0) == even),
        Err(e) => Value::Error(e),
    }
}

pub(crate) fn eval_sumproduct(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    if args.is_empty() {
        return Value::Error(ErrorValue::Value);
    }
    let mut arrays: Vec<Vec<f64>> = Vec::with_capacity(args.len());
    let mut shape = None;
    let mut error = None;
    for arg in args {
        let value = ev.eval_expr_array(sheet, arg);
        let this = value.shape();
        if *shape.get_or_insert(this) != this {
            return Value::Error(ErrorValue::Value);
        }
        let cells = match value {
            Value::Array { cells, .. } => cells,
            other => vec![other],
        };
        let mut nums = Vec::with_capacity(cells.len());
        for v in cells {
            match v {
                Value::Number(n) => nums.push(n),
                Value::Error(e) => {
                    error.get_or_insert(e);
                    nums.push(0.0);
                }
                Value::Lambda(_) => return Value::Error(ErrorValue::Value),
                _ => nums.push(0.0),
            }
        }
        arrays.push(nums);
    }
    if let Some(e) = error {
        return Value::Error(e);
    }
    let len = arrays[0].len();
    let mut total = 0.0;
    for i in 0..len {
        total += arrays.iter().map(|c| c[i]).product::<f64>();
    }
    Value::Number(total)
}

pub(crate) fn checked(
    ev: &mut Evaluator<'_>,
    sheet: usize,
    args: &[Expr],
    f: fn(f64) -> Value,
) -> Value {
    let Some(arg) = args.first() else {
        return Value::Error(ErrorValue::Value);
    };
    if args.len() != 1 {
        return Value::Error(ErrorValue::Value);
    }
    match ev.eval_expr(sheet, arg).as_number() {
        Ok(n) => f(n),
        Err(e) => Value::Error(e),
    }
}

pub(crate) fn domain(v: f64) -> Value {
    if v.is_finite() {
        Value::Number(v)
    } else {
        Value::Error(ErrorValue::Num)
    }
}

pub(crate) fn finite_or(v: f64, err: ErrorValue) -> Value {
    if v.is_finite() {
        Value::Number(v)
    } else {
        Value::Error(err)
    }
}

pub(crate) fn round_away_to(n: f64, step: f64) -> f64 {
    if n == 0.0 {
        return 0.0;
    }
    let scaled = (n.abs() / step).ceil() * step;
    if n < 0.0 { -scaled } else { scaled }
}

pub(crate) fn eval_odd(n: f64) -> f64 {
    if n == 0.0 {
        return 1.0;
    }
    let up = ((n.abs() + 1.0) / 2.0).ceil() * 2.0 - 1.0;
    if n < 0.0 { -up } else { up }
}

pub(crate) fn factorial(n: f64) -> Value {
    if !(0.0..=170.0).contains(&n) {
        return Value::Error(ErrorValue::Num);
    }
    let mut acc = 1.0f64;
    for i in 2..=(n as u64) {
        acc *= i as f64;
    }
    Value::Number(acc)
}

pub(crate) fn factorial_double(n: f64) -> Value {
    let n = n.trunc();
    if n < -1.0 {
        return Value::Error(ErrorValue::Num);
    }
    let mut acc = 1.0f64;
    let mut i = n;
    while i > 1.0 {
        acc *= i;
        i -= 2.0;
        if !acc.is_finite() {
            return Value::Error(ErrorValue::Num);
        }
    }
    Value::Number(acc)
}

pub(crate) fn eval_atan2(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    let [x, y] = match pair_of_numbers(ev, sheet, args) {
        Ok(v) => v,
        Err(e) => return e,
    };
    if x == 0.0 && y == 0.0 {
        return Value::Error(ErrorValue::Div0);
    }
    Value::Number(y.atan2(x))
}

pub(crate) fn eval_log(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    if args.is_empty() || args.len() > 2 {
        return Value::Error(ErrorValue::Value);
    }
    let n = match ev.eval_expr(sheet, &args[0]).as_number() {
        Ok(n) => n,
        Err(e) => return Value::Error(e),
    };
    let base = if args.len() == 2 {
        match ev.eval_expr(sheet, &args[1]).as_number() {
            Ok(b) => b,
            Err(e) => return Value::Error(e),
        }
    } else {
        10.0
    };
    if n <= 0.0 || base <= 0.0 || base == 1.0 {
        return Value::Error(ErrorValue::Num);
    }
    domain(n.log(base))
}

pub(crate) fn eval_quotient(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    match pair_of_numbers(ev, sheet, args) {
        Ok([_, 0.0]) => Value::Error(ErrorValue::Div0),
        Ok([a, b]) => Value::Number((a / b).trunc()),
        Err(e) => e,
    }
}

pub(crate) fn eval_mround(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    match pair_of_numbers(ev, sheet, args) {
        Ok([n, m]) => {
            if m == 0.0 {
                return Value::Number(0.0);
            }
            if n.signum() != m.signum() && n != 0.0 {
                return Value::Error(ErrorValue::Num);
            }
            Value::Number((n / m).round() * m)
        }
        Err(e) => e,
    }
}

pub(crate) fn eval_combin(
    ev: &mut Evaluator<'_>,
    sheet: usize,
    args: &[Expr],
    repeat: bool,
) -> Value {
    match pair_of_numbers(ev, sheet, args) {
        Ok([n, k]) => {
            let (n, k) = (n.trunc(), k.trunc());
            if n < 0.0 || k < 0.0 || (!repeat && k > n) {
                return Value::Error(ErrorValue::Num);
            }
            let (n, k) = if repeat { (n + k - 1.0, k) } else { (n, k) };
            binomial(n, k)
        }
        Err(e) => e,
    }
}

pub(crate) fn binomial(n: f64, k: f64) -> Value {
    if k > n {
        return Value::Number(0.0);
    }
    let k = k.min(n - k);
    let mut acc = 1.0f64;
    let mut i = 0.0;
    while i < k {
        acc = acc * (n - i) / (i + 1.0);
        i += 1.0;
    }
    if acc.is_finite() {
        Value::Number(acc.round())
    } else {
        Value::Error(ErrorValue::Num)
    }
}

pub(crate) fn eval_permut(
    ev: &mut Evaluator<'_>,
    sheet: usize,
    args: &[Expr],
    repeat: bool,
) -> Value {
    match pair_of_numbers(ev, sheet, args) {
        Ok([n, k]) => {
            let (n, k) = (n.trunc(), k.trunc());
            if n < 0.0 || k < 0.0 || (!repeat && k > n) {
                return Value::Error(ErrorValue::Num);
            }
            if repeat {
                return finite_or(n.powf(k), ErrorValue::Num);
            }
            let mut acc = 1.0f64;
            let mut i = 0.0;
            while i < k {
                acc *= n - i;
                i += 1.0;
            }
            finite_or(acc, ErrorValue::Num)
        }
        Err(e) => e,
    }
}

pub(crate) fn eval_gcd_lcm(
    ev: &mut Evaluator<'_>,
    sheet: usize,
    args: &[Expr],
    gcd_mode: bool,
) -> Value {
    let numbers = match flatten_numbers(ev, sheet, args) {
        Ok(ns) => ns,
        Err(e) => return Value::Error(e),
    };
    if numbers.is_empty() {
        return Value::Error(ErrorValue::Value);
    }
    let mut acc: u64 = if gcd_mode { 0 } else { 1 };
    for n in numbers {
        if n < 0.0 {
            return Value::Error(ErrorValue::Num);
        }
        let v = n.trunc() as u64;
        acc = if gcd_mode {
            gcd(acc, v)
        } else if v == 0 {
            return Value::Number(0.0);
        } else {
            match (acc / gcd(acc, v)).checked_mul(v) {
                Some(l) => l,
                None => return Value::Error(ErrorValue::Num),
            }
        };
    }
    Value::Number(acc as f64)
}

pub(crate) fn gcd(a: u64, b: u64) -> u64 {
    let (mut a, mut b) = (a, b);
    while b != 0 {
        let t = b;
        b = a % b;
        a = t;
    }
    a
}

pub(crate) fn eval_multinomial(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    let numbers = match flatten_numbers(ev, sheet, args) {
        Ok(ns) => ns,
        Err(e) => return Value::Error(e),
    };
    let mut acc = 1.0f64;
    let mut running = 0.0f64;
    for n in numbers {
        if n < 0.0 {
            return Value::Error(ErrorValue::Num);
        }
        let n = n.trunc();
        running += n;
        match binomial(running, n) {
            Value::Number(c) => acc *= c,
            other => return other,
        }
    }
    finite_or(acc, ErrorValue::Num)
}

pub(crate) fn eval_seriessum(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    if args.len() != 4 {
        return Value::Error(ErrorValue::Value);
    }
    let mut scalars = [0.0f64; 3];
    for (i, slot) in scalars.iter_mut().enumerate() {
        match ev.eval_expr(sheet, &args[i]).as_number() {
            Ok(v) => *slot = v,
            Err(e) => return Value::Error(e),
        }
    }
    let [x, n, m] = scalars;
    let coefficients = match flatten_numbers(ev, sheet, &args[3..]) {
        Ok(ns) => ns,
        Err(e) => return Value::Error(e),
    };
    let mut total = 0.0f64;
    for (i, c) in coefficients.iter().enumerate() {
        total += c * x.powf(n + (i as f64) * m);
    }
    finite_or(total, ErrorValue::Num)
}

pub(crate) fn pair_of_numbers(
    ev: &mut Evaluator<'_>,
    sheet: usize,
    args: &[Expr],
) -> Result<[f64; 2], Value> {
    if args.len() != 2 {
        return Err(Value::Error(ErrorValue::Value));
    }
    let a = ev
        .eval_expr(sheet, &args[0])
        .as_number()
        .map_err(Value::Error)?;
    let b = ev
        .eval_expr(sheet, &args[1])
        .as_number()
        .map_err(Value::Error)?;
    Ok([a, b])
}

pub(crate) fn eval_ceiling_variant(
    ev: &mut Evaluator<'_>,
    sheet: usize,
    args: &[Expr],
    iso: bool,
) -> Value {
    if args.is_empty() || args.len() > 2 {
        return Value::Error(ErrorValue::Value);
    }
    let n = match ev.eval_expr(sheet, &args[0]).as_number() {
        Ok(v) => v,
        Err(e) => return Value::Error(e),
    };
    let step = match args.get(1) {
        Some(a) => match ev.eval_expr(sheet, a).as_number() {
            Ok(v) => v,
            Err(e) => return Value::Error(e),
        },
        None => 1.0,
    };
    if step == 0.0 {
        return Value::Number(0.0);
    }
    let step = step.abs();
    Value::Number(if iso || n >= 0.0 {
        (n / step).ceil() * step
    } else {
        -((-n / step).ceil() * step)
    })
}

pub(crate) fn eval_cumulative(
    ev: &mut Evaluator<'_>,
    sheet: usize,
    args: &[Expr],
    interest: bool,
) -> Value {
    if args.len() != 6 {
        return Value::Error(ErrorValue::Value);
    }
    let mut v = [0.0f64; 6];
    for (i, slot) in v.iter_mut().enumerate() {
        match ev.eval_expr(sheet, &args[i]).as_number() {
            Ok(n) => *slot = n,
            Err(e) => return Value::Error(e),
        }
    }
    let [rate, nper, pv, start, end, kind] = v;
    if rate <= 0.0 || nper <= 0.0 || pv <= 0.0 || start < 1.0 || end < start || end > nper {
        return Value::Error(ErrorValue::Num);
    }
    let Some(payment) = eval_pmt_values(rate, nper, pv, 0.0, kind) else {
        return Value::Error(ErrorValue::Num);
    };
    let mut total = 0.0;
    for per in (start as u64)..=(end as u64) {
        let per = per as f64;
        let (growth, factor) = annuity_factor(rate, per - 1.0);
        let balance = pv * growth + payment * due_factor(rate, kind) * factor;
        let mut part = -balance * rate;
        if kind != 0.0 {
            part = if per == 1.0 { 0.0 } else { part / (1.0 + rate) };
        }
        total += if interest { part } else { payment - part };
    }
    Value::Number(total)
}

pub(crate) fn eval_round_to_multiple(
    ev: &mut Evaluator<'_>,
    sheet: usize,
    args: &[Expr],
    up: bool,
    has_mode: bool,
) -> Value {
    let max = if has_mode { 3 } else { 2 };
    if args.is_empty() || args.len() > max {
        return Value::Error(ErrorValue::Value);
    }
    let mut read = |i: usize, default: f64| -> Result<f64, ErrorValue> {
        match args.get(i) {
            None | Some(Expr::Empty) => Ok(default),
            Some(a) => ev.eval_expr(sheet, a).as_number(),
        }
    };
    let (n, step, mode) = match (read(0, 0.0), read(1, 1.0), read(2, 0.0)) {
        (Ok(n), Ok(s), Ok(m)) => (n, s.abs(), m),
        (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => return Value::Error(e),
    };
    if step == 0.0 || n == 0.0 {
        return Value::Number(0.0);
    }
    let up = if n < 0.0 && mode != 0.0 { !up } else { up };
    let q = n / step;
    let nearest = q.round();
    let q = if (q - nearest).abs() < 1e-12 * nearest.abs().max(1.0) {
        nearest
    } else if up {
        q.ceil()
    } else {
        q.floor()
    };
    finite_or(q * step, ErrorValue::Num)
}

pub(crate) fn eval_arabic(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    let [arg] = args else {
        return Value::Error(ErrorValue::Value);
    };
    let text = match ev.eval_expr(sheet, arg) {
        Value::Text(t) => t,
        Value::Empty => String::new(),
        Value::Error(e) => return Value::Error(e),
        _ => return Value::Error(ErrorValue::Value),
    };
    let trimmed = text.trim_matches(' ');
    if trimmed.chars().count() > 255 {
        return Value::Error(ErrorValue::Value);
    }
    let (negative, body) = match trimmed.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, trimmed),
    };
    let mut values = Vec::with_capacity(body.len());
    for c in body.chars() {
        let v = match c.to_ascii_uppercase() {
            'I' => 1.0,
            'V' => 5.0,
            'X' => 10.0,
            'L' => 50.0,
            'C' => 100.0,
            'D' => 500.0,
            'M' => 1000.0,
            _ => return Value::Error(ErrorValue::Value),
        };
        values.push(v);
    }
    let total: f64 = values
        .iter()
        .enumerate()
        .map(|(i, v)| {
            if values.get(i + 1).is_some_and(|next| next > v) {
                -v
            } else {
                *v
            }
        })
        .sum();
    Value::Number(if negative { -total } else { total })
}
