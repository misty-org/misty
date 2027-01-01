use super::*;

pub(crate) fn opt_numbers<const N: usize>(
    ev: &mut Evaluator<'_>,
    sheet: usize,
    args: &[Expr],
    required: usize,
    defaults: [f64; N],
) -> Result<[f64; N], Value> {
    if args.len() < required || args.len() > N {
        return Err(Value::Error(ErrorValue::Value));
    }
    let mut out = defaults;
    for (i, slot) in out.iter_mut().enumerate() {
        if let Some(arg) = args.get(i) {
            *slot = ev.eval_expr(sheet, arg).as_number().map_err(Value::Error)?;
        }
    }
    Ok(out)
}

pub(crate) fn annuity_factor(rate: f64, nper: f64) -> (f64, f64) {
    if rate == 0.0 {
        return (1.0, nper);
    }
    let growth = (1.0 + rate).powf(nper);
    (growth, (growth - 1.0) / rate)
}

pub(crate) fn due_factor(rate: f64, kind: f64) -> f64 {
    if kind != 0.0 { 1.0 + rate } else { 1.0 }
}

pub(crate) fn eval_fv(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    let [rate, nper, pmt, pv, kind] =
        match opt_numbers(ev, sheet, args, 3, [0.0, 0.0, 0.0, 0.0, 0.0]) {
            Ok(v) => v,
            Err(e) => return e,
        };
    let (growth, factor) = annuity_factor(rate, nper);
    Value::Number(-(pv * growth + pmt * due_factor(rate, kind) * factor))
}

pub(crate) fn eval_pv(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    let [rate, nper, pmt, fv, kind] =
        match opt_numbers(ev, sheet, args, 3, [0.0, 0.0, 0.0, 0.0, 0.0]) {
            Ok(v) => v,
            Err(e) => return e,
        };
    let (growth, factor) = annuity_factor(rate, nper);
    Value::Number(-(fv + pmt * due_factor(rate, kind) * factor) / growth)
}

pub(crate) fn eval_pmt(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    let [rate, nper, pv, fv, kind] =
        match opt_numbers(ev, sheet, args, 3, [0.0, 0.0, 0.0, 0.0, 0.0]) {
            Ok(v) => v,
            Err(e) => return e,
        };
    let (growth, factor) = annuity_factor(rate, nper);
    if factor == 0.0 {
        return Value::Error(ErrorValue::Num);
    }
    Value::Number(-(pv * growth + fv) / (due_factor(rate, kind) * factor))
}

pub(crate) fn eval_nper(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    let [rate, pmt, pv, fv, kind] = match opt_numbers(ev, sheet, args, 3, [0.0, 0.0, 0.0, 0.0, 0.0])
    {
        Ok(v) => v,
        Err(e) => return e,
    };
    if rate == 0.0 {
        if pmt == 0.0 {
            return Value::Error(ErrorValue::Num);
        }
        return Value::Number(-(pv + fv) / pmt);
    }
    let adjusted = pmt * due_factor(rate, kind);
    let numerator = adjusted - fv * rate;
    let denominator = pv * rate + adjusted;
    if numerator / denominator <= 0.0 {
        return Value::Error(ErrorValue::Num);
    }
    Value::Number((numerator / denominator).ln() / (1.0 + rate).ln())
}

pub(crate) fn eval_rate(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    let [nper, pmt, pv, fv, kind, guess] =
        match opt_numbers(ev, sheet, args, 3, [0.0, 0.0, 0.0, 0.0, 0.0, 0.1]) {
            Ok(v) => v,
            Err(e) => return e,
        };
    let residual = |rate: f64| {
        let (growth, factor) = annuity_factor(rate, nper);
        pv * growth + pmt * due_factor(rate, kind) * factor + fv
    };
    let mut rate = guess;
    for _ in 0..64 {
        let f = residual(rate);
        if f.abs() < 1e-10 {
            return Value::Number(rate);
        }
        let h = 1e-7;
        let slope = (residual(rate + h) - f) / h;
        if slope.abs() < 1e-14 {
            break;
        }
        let next = rate - f / slope;
        if !next.is_finite() {
            break;
        }
        rate = next;
    }
    let (mut lo, mut hi) = (-0.999_999, 10.0);
    let (mut flo, fhi) = (residual(lo), residual(hi));
    if flo * fhi > 0.0 {
        return Value::Error(ErrorValue::Num);
    }
    for _ in 0..200 {
        let mid = (lo + hi) / 2.0;
        let fmid = residual(mid);
        if fmid.abs() < 1e-12 {
            return Value::Number(mid);
        }
        if flo * fmid < 0.0 {
            hi = mid;
        } else {
            lo = mid;
            flo = fmid;
        }
    }
    Value::Number((lo + hi) / 2.0)
}

pub(crate) fn eval_ipmt(
    ev: &mut Evaluator<'_>,
    sheet: usize,
    args: &[Expr],
    interest: bool,
) -> Value {
    let [rate, per, nper, pv, fv, kind] =
        match opt_numbers(ev, sheet, args, 4, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0]) {
            Ok(v) => v,
            Err(e) => return e,
        };
    if per < 1.0 || per > nper {
        return Value::Error(ErrorValue::Num);
    }
    let payment = match eval_pmt_values(rate, nper, pv, fv, kind) {
        Some(p) => p,
        None => return Value::Error(ErrorValue::Num),
    };
    let (growth, factor) = annuity_factor(rate, per - 1.0);
    let balance = pv * growth + payment * due_factor(rate, kind) * factor;
    let mut interest_part = -balance * rate;
    if kind != 0.0 && per > 1.0 {
        interest_part /= 1.0 + rate;
    }
    if kind != 0.0 && per == 1.0 {
        interest_part = 0.0;
    }
    Value::Number(if interest {
        interest_part
    } else {
        payment - interest_part
    })
}

pub(crate) fn eval_pmt_values(rate: f64, nper: f64, pv: f64, fv: f64, kind: f64) -> Option<f64> {
    let (growth, factor) = annuity_factor(rate, nper);
    let denominator = due_factor(rate, kind) * factor;
    (denominator != 0.0).then(|| -(pv * growth + fv) / denominator)
}

pub(crate) fn eval_ispmt(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    let [rate, per, nper, pv] = match opt_numbers(ev, sheet, args, 4, [0.0, 0.0, 0.0, 0.0]) {
        Ok(v) => v,
        Err(e) => return e,
    };
    if nper == 0.0 {
        return Value::Error(ErrorValue::Num);
    }
    Value::Number(pv * rate * (per / nper - 1.0))
}

pub(crate) fn eval_npv(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    if args.len() < 2 {
        return Value::Error(ErrorValue::Value);
    }
    let rate = match ev.eval_expr(sheet, &args[0]).as_number() {
        Ok(n) => n,
        Err(e) => return Value::Error(e),
    };
    let flows = match flatten_numbers(ev, sheet, &args[1..]) {
        Ok(v) => v,
        Err(e) => return Value::Error(e),
    };
    if rate == -1.0 {
        return Value::Error(ErrorValue::Num);
    }
    let total: f64 = flows
        .iter()
        .enumerate()
        .map(|(i, v)| v / (1.0 + rate).powi(i as i32 + 1))
        .sum();
    Value::Number(total)
}

pub(crate) fn npv_at(rate: f64, flows: &[f64]) -> f64 {
    flows
        .iter()
        .enumerate()
        .map(|(i, v)| v / (1.0 + rate).powi(i as i32))
        .sum()
}

pub(crate) fn eval_irr(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    if args.is_empty() || args.len() > 2 {
        return Value::Error(ErrorValue::Value);
    }
    let flows = match flatten_numbers(ev, sheet, &args[..1]) {
        Ok(v) => v,
        Err(e) => return Value::Error(e),
    };
    if !flows.iter().any(|v| *v > 0.0) || !flows.iter().any(|v| *v < 0.0) {
        return Value::Error(ErrorValue::Num);
    }
    match solve_rate(|r| npv_at(r, &flows)) {
        Some(r) => Value::Number(r),
        None => Value::Error(ErrorValue::Num),
    }
}

pub(crate) fn solve_rate(f: impl Fn(f64) -> f64) -> Option<f64> {
    let (mut lo, mut hi) = (-0.999_999, 10.0);
    let (mut flo, fhi) = (f(lo), f(hi));
    if !flo.is_finite() || !fhi.is_finite() || flo * fhi > 0.0 {
        return None;
    }
    for _ in 0..200 {
        let mid = (lo + hi) / 2.0;
        let fmid = f(mid);
        if fmid.abs() < 1e-12 {
            return Some(mid);
        }
        if flo * fmid < 0.0 {
            hi = mid;
        } else {
            lo = mid;
            flo = fmid;
        }
    }
    Some((lo + hi) / 2.0)
}

pub(crate) fn eval_mirr(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    if args.len() != 3 {
        return Value::Error(ErrorValue::Value);
    }
    let flows = match flatten_numbers(ev, sheet, &args[..1]) {
        Ok(v) => v,
        Err(e) => return Value::Error(e),
    };
    let (finance, reinvest) = match pair_of_numbers(ev, sheet, &args[1..3]) {
        Ok([a, b]) => (a, b),
        Err(e) => return e,
    };
    let n = flows.len() as f64;
    if n < 2.0 {
        return Value::Error(ErrorValue::Div0);
    }
    let negatives: f64 = flows
        .iter()
        .enumerate()
        .filter(|(_, v)| **v < 0.0)
        .map(|(i, v)| v / (1.0 + finance).powi(i as i32))
        .sum();
    let positives: f64 = flows
        .iter()
        .enumerate()
        .filter(|(_, v)| **v > 0.0)
        .map(|(i, v)| v * (1.0 + reinvest).powi((n as i32 - 1) - i as i32))
        .sum();
    if negatives == 0.0 {
        return Value::Error(ErrorValue::Div0);
    }
    Value::Number((-positives / negatives).powf(1.0 / (n - 1.0)) - 1.0)
}

pub(crate) fn eval_xnpv(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    if args.len() != 3 {
        return Value::Error(ErrorValue::Value);
    }
    let rate = match ev.eval_expr(sheet, &args[0]).as_number() {
        Ok(n) => n,
        Err(e) => return Value::Error(e),
    };
    let (flows, dates) = match dated_flows(ev, sheet, args) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let start = dates[0];
    Value::Number(
        flows
            .iter()
            .zip(&dates)
            .map(|(v, d)| v / (1.0 + rate).powf((d - start) / 365.0))
            .sum(),
    )
}

pub(crate) fn eval_xirr(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    if args.len() < 2 || args.len() > 3 {
        return Value::Error(ErrorValue::Value);
    }
    let (flows, dates) = match dated_flows(ev, sheet, args) {
        Ok(v) => v,
        Err(e) => return e,
    };
    if !flows.iter().any(|v| *v > 0.0) || !flows.iter().any(|v| *v < 0.0) {
        return Value::Error(ErrorValue::Num);
    }
    let start = dates[0];
    let f = |rate: f64| -> f64 {
        flows
            .iter()
            .zip(&dates)
            .map(|(v, d)| v / (1.0 + rate).powf((d - start) / 365.0))
            .sum()
    };
    match solve_rate(f) {
        Some(r) => Value::Number(r),
        None => Value::Error(ErrorValue::Num),
    }
}

pub(crate) fn dated_flows(
    ev: &mut Evaluator<'_>,
    sheet: usize,
    args: &[Expr],
) -> Result<(Vec<f64>, Vec<f64>), Value> {
    let offset = usize::from(args.len() == 3 && !matches!(args[0], Expr::Range(..)));
    let flows = flatten_numbers(ev, sheet, &args[offset..offset + 1]).map_err(Value::Error)?;
    let dates = flatten_numbers(ev, sheet, &args[offset + 1..offset + 2]).map_err(Value::Error)?;
    if flows.len() != dates.len() || flows.is_empty() {
        return Err(Value::Error(ErrorValue::Num));
    }
    Ok((flows, dates))
}

pub(crate) fn eval_fvschedule(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    if args.len() != 2 {
        return Value::Error(ErrorValue::Value);
    }
    let principal = match ev.eval_expr(sheet, &args[0]).as_number() {
        Ok(n) => n,
        Err(e) => return Value::Error(e),
    };
    let schedule = match flatten_numbers(ev, sheet, &args[1..]) {
        Ok(v) => v,
        Err(e) => return Value::Error(e),
    };
    Value::Number(schedule.iter().fold(principal, |acc, r| acc * (1.0 + r)))
}

pub(crate) fn eval_sln(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    let [cost, salvage, life] = match opt_numbers(ev, sheet, args, 3, [0.0, 0.0, 0.0]) {
        Ok(v) => v,
        Err(e) => return e,
    };
    if life == 0.0 {
        return Value::Error(ErrorValue::Div0);
    }
    Value::Number((cost - salvage) / life)
}

pub(crate) fn eval_syd(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    let [cost, salvage, life, per] = match opt_numbers(ev, sheet, args, 4, [0.0, 0.0, 0.0, 0.0]) {
        Ok(v) => v,
        Err(e) => return e,
    };
    if life <= 0.0 || per < 1.0 || per > life {
        return Value::Error(ErrorValue::Num);
    }
    Value::Number((cost - salvage) * (life - per + 1.0) * 2.0 / (life * (life + 1.0)))
}

pub(crate) fn eval_db(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    let [cost, salvage, life, period, month] =
        match opt_numbers(ev, sheet, args, 4, [0.0, 0.0, 0.0, 0.0, 12.0]) {
            Ok(v) => v,
            Err(e) => return e,
        };
    if cost <= 0.0 || life <= 0.0 || period < 1.0 {
        return Value::Error(ErrorValue::Num);
    }
    let rate = ((1.0 - (salvage / cost).powf(1.0 / life)) * 1000.0).round() / 1000.0;
    let first = cost * rate * month / 12.0;
    if period == 1.0 {
        return Value::Number(first);
    }
    let mut total = first;
    let mut current = 0.0;
    for _ in 2..=(period as u64) {
        current = (cost - total) * rate;
        total += current;
    }
    if period > life {
        current = (cost - total + current) * rate * (12.0 - month) / 12.0;
    }
    Value::Number(current)
}

pub(crate) fn eval_ddb(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    let [cost, salvage, life, period, factor] =
        match opt_numbers(ev, sheet, args, 4, [0.0, 0.0, 0.0, 0.0, 2.0]) {
            Ok(v) => v,
            Err(e) => return e,
        };
    if cost < 0.0 || life <= 0.0 || period < 1.0 || factor <= 0.0 {
        return Value::Error(ErrorValue::Num);
    }
    let mut total = 0.0;
    let mut current = 0.0;
    for _ in 1..=(period as u64) {
        current = ((cost - total) * factor / life)
            .min(cost - salvage - total)
            .max(0.0);
        total += current;
    }
    Value::Number(current)
}

pub(crate) fn eval_effect(
    ev: &mut Evaluator<'_>,
    sheet: usize,
    args: &[Expr],
    to_effective: bool,
) -> Value {
    let [rate, periods] = match pair_of_numbers(ev, sheet, args) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let periods = periods.trunc();
    if rate <= 0.0 || periods < 1.0 {
        return Value::Error(ErrorValue::Num);
    }
    Value::Number(if to_effective {
        (1.0 + rate / periods).powf(periods) - 1.0
    } else {
        ((1.0 + rate).powf(1.0 / periods) - 1.0) * periods
    })
}

pub(crate) fn eval_rri(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    let [nper, pv, fv] = match opt_numbers(ev, sheet, args, 3, [0.0, 0.0, 0.0]) {
        Ok(v) => v,
        Err(e) => return e,
    };
    if nper <= 0.0 || pv <= 0.0 {
        return Value::Error(ErrorValue::Num);
    }
    Value::Number((fv / pv).powf(1.0 / nper) - 1.0)
}

pub(crate) fn eval_pduration(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    let [rate, pv, fv] = match opt_numbers(ev, sheet, args, 3, [0.0, 0.0, 0.0]) {
        Ok(v) => v,
        Err(e) => return e,
    };
    if rate <= 0.0 || pv <= 0.0 || fv <= 0.0 {
        return Value::Error(ErrorValue::Num);
    }
    Value::Number((fv.ln() - pv.ln()) / (1.0 + rate).ln())
}

pub(crate) fn eval_dollar_frac(
    ev: &mut Evaluator<'_>,
    sheet: usize,
    args: &[Expr],
    to_decimal: bool,
) -> Value {
    let [value, fraction] = match pair_of_numbers(ev, sheet, args) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let fraction = fraction.trunc();
    if fraction < 1.0 {
        return Value::Error(ErrorValue::Num);
    }
    let whole = value.trunc();
    let rest = value - whole;
    let digits = fraction.log10().floor() + 1.0;
    let scale = 10f64.powf(digits);
    Value::Number(if to_decimal {
        whole + rest * scale / fraction
    } else {
        whole + rest * fraction / scale
    })
}

pub(crate) fn eval_disc(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    if args.len() < 4 || args.len() > 5 {
        return Value::Error(ErrorValue::Value);
    }
    let [settle, mature, price, redemption, basis] =
        match opt_numbers(ev, sheet, args, 4, [0.0, 0.0, 0.0, 0.0, 0.0]) {
            Ok(v) => v,
            Err(e) => return e,
        };
    if price <= 0.0 || redemption <= 0.0 || mature <= settle {
        return Value::Error(ErrorValue::Num);
    }
    let frac = year_fraction(settle, mature, basis as i64);
    if frac <= 0.0 {
        return Value::Error(ErrorValue::Num);
    }
    Value::Number((redemption - price) / redemption / frac)
}

pub(crate) fn eval_intrate(
    ev: &mut Evaluator<'_>,
    sheet: usize,
    args: &[Expr],
    received: bool,
) -> Value {
    if args.len() < 4 || args.len() > 5 {
        return Value::Error(ErrorValue::Value);
    }
    let [settle, mature, investment, other, basis] =
        match opt_numbers(ev, sheet, args, 4, [0.0, 0.0, 0.0, 0.0, 0.0]) {
            Ok(v) => v,
            Err(e) => return e,
        };
    if investment <= 0.0 || mature <= settle {
        return Value::Error(ErrorValue::Num);
    }
    let frac = year_fraction(settle, mature, basis as i64);
    if frac <= 0.0 {
        return Value::Error(ErrorValue::Num);
    }
    if received {
        let denominator = 1.0 - other * frac;
        if denominator == 0.0 {
            return Value::Error(ErrorValue::Num);
        }
        return Value::Number(investment / denominator);
    }
    Value::Number((other - investment) / investment / frac)
}

pub(crate) fn eval_tbill(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr], which: u8) -> Value {
    let Some(v) = three_numbers(ev, sheet, args) else {
        return Value::Error(ErrorValue::Value);
    };
    let [settle, mature, third] = match v {
        Ok(v) => v,
        Err(e) => return Value::Error(e),
    };
    let days = mature.trunc() - settle.trunc();
    if days <= 0.0 || days > 366.0 {
        return Value::Error(ErrorValue::Num);
    }
    match which {
        0 => {
            if third <= 0.0 {
                return Value::Error(ErrorValue::Num);
            }
            Value::Number(100.0 * (1.0 - third * days / 360.0))
        }
        1 => {
            if third <= 0.0 {
                return Value::Error(ErrorValue::Num);
            }
            Value::Number((100.0 - third) / third * (360.0 / days))
        }
        _ => {
            if third <= 0.0 {
                return Value::Error(ErrorValue::Num);
            }
            Value::Number(365.0 * third / (360.0 - third * days))
        }
    }
}

pub(crate) fn year_fraction(start: f64, end: f64, basis: i64) -> f64 {
    let (a, b) = (start.trunc() as i64, end.trunc() as i64);
    match basis {
        0 => eval_days360_serials(a, b, false).unwrap_or(0) as f64 / 360.0,
        1 => (b - a) as f64 / average_year_length(a, b),
        2 => (b - a) as f64 / 360.0,
        3 => (b - a) as f64 / 365.0,
        4 => eval_days360_serials(a, b, true).unwrap_or(0) as f64 / 360.0,
        _ => 0.0,
    }
}

pub(crate) fn eval_database(
    ev: &mut Evaluator<'_>,
    sheet: usize,
    name: &str,
    args: &[Expr],
) -> Value {
    if args.len() != 3 {
        return Value::Error(ErrorValue::Value);
    }
    let db = match eval_range_2d(ev, sheet, &args[0]) {
        Ok(g) => g,
        Err(e) => return Value::Error(e),
    };
    let crit = match eval_range_2d(ev, sheet, &args[2]) {
        Ok(g) => g,
        Err(e) => return Value::Error(e),
    };
    if db.rows < 1 || db.cols == 0 || crit.rows < 1 || crit.cols == 0 {
        return Value::Error(ErrorValue::Value);
    }

    let header = |g: &Grid, c: usize| g.get(0, c).as_text().unwrap_or_default().trim().to_owned();
    let db_headers: Vec<String> = (0..db.cols).map(|c| header(&db, c)).collect();

    let field_value = ev.eval_expr(sheet, &args[1]);
    let field_col: Option<usize> = match &field_value {
        Value::Number(n) => {
            let i = *n as i64;
            if i >= 1 && (i as usize) <= db.cols {
                Some(i as usize - 1)
            } else {
                None
            }
        }
        other => {
            let want = other.as_text().unwrap_or_default();
            let want = want.trim();
            db_headers.iter().position(|h| h.eq_ignore_ascii_case(want))
        }
    };
    let counting_rows = field_col.is_none() && name == "DCOUNTA";
    if field_col.is_none() && !counting_rows {
        return Value::Error(ErrorValue::Value);
    }

    let mut picked: Vec<Value> = Vec::new();
    for r in 1..db.rows {
        let mut any_row_matched = false;
        for cr in 1..crit.rows {
            let mut all = true;
            let mut had_condition = false;
            for cc in 0..crit.cols {
                let cell = crit.get(cr, cc);
                let text = cell.as_text().unwrap_or_default();
                if text.trim().is_empty() {
                    continue;
                }
                had_condition = true;
                let Some(col) = db_headers
                    .iter()
                    .position(|h| h.eq_ignore_ascii_case(header(&crit, cc).trim()))
                else {
                    all = false;
                    break;
                };
                let (op, operand) = parse_criteria(cell);
                if !criterion_matches(db.get(r, col), op, &operand) {
                    all = false;
                    break;
                }
            }
            if all && (had_condition || crit.cols > 0) {
                any_row_matched = true;
                break;
            }
        }
        if any_row_matched {
            picked.push(if counting_rows {
                Value::Number(1.0)
            } else {
                db.get(r, field_col.expect("checked")).clone()
            });
        }
    }

    let numbers: Vec<f64> = picked
        .iter()
        .filter_map(|v| match v {
            Value::Number(n) => Some(*n),
            Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
            _ => None,
        })
        .collect();

    match name {
        "DCOUNT" => Value::Number(numbers.len() as f64),
        "DCOUNTA" => {
            Value::Number(picked.iter().filter(|v| !matches!(v, Value::Empty)).count() as f64)
        }
        "DGET" => match picked.len() {
            0 => Value::Error(ErrorValue::Value),
            1 => picked.into_iter().next().expect("one"),
            _ => Value::Error(ErrorValue::Num),
        },
        _ if numbers.is_empty() => match name {
            "DSUM" | "DPRODUCT" => Value::Number(0.0),
            _ => Value::Error(ErrorValue::Div0),
        },
        "DSUM" => Value::Number(numbers.iter().sum()),
        "DPRODUCT" => Value::Number(numbers.iter().product()),
        "DAVERAGE" => Value::Number(numbers.iter().sum::<f64>() / numbers.len() as f64),
        "DMAX" => Value::Number(numbers.iter().copied().fold(f64::NEG_INFINITY, f64::max)),
        "DMIN" => Value::Number(numbers.iter().copied().fold(f64::INFINITY, f64::min)),
        "DVAR" | "DSTDEV" => {
            if numbers.len() < 2 {
                return Value::Error(ErrorValue::Div0);
            }
            let mean = numbers.iter().sum::<f64>() / numbers.len() as f64;
            let var = numbers.iter().map(|n| (n - mean).powi(2)).sum::<f64>()
                / (numbers.len() - 1) as f64;
            Value::Number(if name == "DVAR" { var } else { var.sqrt() })
        }
        "DVARP" | "DSTDEVP" => {
            let mean = numbers.iter().sum::<f64>() / numbers.len() as f64;
            let var =
                numbers.iter().map(|n| (n - mean).powi(2)).sum::<f64>() / numbers.len() as f64;
            Value::Number(if name == "DVARP" { var } else { var.sqrt() })
        }
        _ => Value::Error(ErrorValue::Name),
    }
}

pub(crate) fn bond_terms(
    settle: i64,
    mature: i64,
    freq: i64,
    basis: i64,
) -> Option<(f64, f64, f64)> {
    let (prev, next) = coupon_period(settle, mature, freq)?;
    let period = |a: i64, b: i64| -> f64 {
        match basis {
            0 => eval_days360_serials(a, b, false).unwrap_or(0) as f64,
            4 => eval_days360_serials(a, b, true).unwrap_or(0) as f64,
            _ => (b - a) as f64,
        }
    };
    let e = match basis {
        0 | 2 | 4 => 360.0 / freq as f64,
        1 => (next - prev) as f64,
        _ => 365.0 / freq as f64,
    };
    if e <= 0.0 {
        return None;
    }
    let (my, mm, _) = serial_to_ymd(mature);
    let (ny, nm, _) = serial_to_ymd(next);
    let n = ((my * 12 + mm) - (ny * 12 + nm)) / (12 / freq) + 1;
    Some((n as f64, period(settle, next) / e, period(prev, settle) / e))
}

pub(crate) fn bond_price(
    rate: f64,
    yld: f64,
    redemption: f64,
    freq: f64,
    n: f64,
    dsc_e: f64,
    a_e: f64,
) -> f64 {
    let coupon = 100.0 * rate / freq;
    let k = 1.0 + yld / freq;
    let mut price = redemption / k.powf(n - 1.0 + dsc_e);
    for i in 1..=(n as i64) {
        price += coupon / k.powf(i as f64 - 1.0 + dsc_e);
    }
    price - coupon * a_e
}

pub(crate) fn eval_bond(ev: &mut Evaluator<'_>, sheet: usize, name: &str, args: &[Expr]) -> Value {
    let wants = if matches!(name, "PRICE" | "YIELD") {
        6
    } else {
        5
    };
    if args.len() < wants || args.len() > wants + 1 {
        return Value::Error(ErrorValue::Value);
    }
    let nums = match opt_numbers(ev, sheet, args, wants, [0.0; 7]) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let (settle, mature) = (nums[0].trunc() as i64, nums[1].trunc() as i64);
    let (rate, third) = (nums[2], nums[3]);
    let (redemption, freq, basis) = if wants == 6 {
        (nums[4], nums[5], nums[6] as i64)
    } else {
        (100.0, nums[4], nums[5] as i64)
    };
    if rate < 0.0 || freq <= 0.0 || !(0..=4).contains(&basis) {
        return Value::Error(ErrorValue::Num);
    }
    let Some((n, dsc_e, a_e)) = bond_terms(settle, mature, freq as i64, basis) else {
        return Value::Error(ErrorValue::Num);
    };

    match name {
        "PRICE" => {
            if third < 0.0 || redemption <= 0.0 {
                return Value::Error(ErrorValue::Num);
            }
            Value::Number(bond_price(rate, third, redemption, freq, n, dsc_e, a_e))
        }
        "YIELD" => {
            let price = third;
            if price <= 0.0 || redemption <= 0.0 {
                return Value::Error(ErrorValue::Num);
            }
            let f = |y: f64| bond_price(rate, y, redemption, freq, n, dsc_e, a_e) - price;
            let (mut lo, mut hi) = (-0.99, 10.0);
            if f(lo) * f(hi) > 0.0 {
                return Value::Error(ErrorValue::Num);
            }
            for _ in 0..200 {
                let mid = (lo + hi) / 2.0;
                if f(lo) * f(mid) <= 0.0 {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            Value::Number((lo + hi) / 2.0)
        }
        "DURATION" | "MDURATION" => {
            let yld = third;
            let k = 1.0 + yld / freq;
            let coupon = 100.0 * rate / freq;
            let (mut pv_sum, mut weighted) = (0.0, 0.0);
            for i in 1..=(n as i64) {
                let periods = i as f64 - 1.0 + dsc_e;
                let cash = coupon + if i as f64 == n { 100.0 } else { 0.0 };
                let pv = cash / k.powf(periods);
                pv_sum += pv;
                weighted += pv * periods / freq;
            }
            if pv_sum == 0.0 {
                return Value::Error(ErrorValue::Num);
            }
            let macaulay = weighted / pv_sum;
            Value::Number(if name == "DURATION" {
                macaulay
            } else {
                macaulay / k
            })
        }
        _ => Value::Error(ErrorValue::Name),
    }
}

pub(crate) fn eval_bond_simple(
    ev: &mut Evaluator<'_>,
    sheet: usize,
    name: &str,
    args: &[Expr],
) -> Value {
    let wants = match name {
        "ACCRINTM" => 4,
        "PRICEDISC" | "YIELDDISC" => 4,
        _ => 5,
    };
    if args.len() < wants || args.len() > wants + 1 {
        return Value::Error(ErrorValue::Value);
    }
    let v = match opt_numbers(ev, sheet, args, wants, [0.0; 6]) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let basis = v[wants] as i64;
    if !(0..=4).contains(&basis) {
        return Value::Error(ErrorValue::Num);
    }
    match name {
        "ACCRINTM" => {
            let (issue, settle, rate, par) = (v[0], v[1], v[2], v[3]);
            if rate <= 0.0 || par <= 0.0 || settle <= issue {
                return Value::Error(ErrorValue::Num);
            }
            Value::Number(par * rate * year_fraction(issue, settle, basis))
        }
        "PRICEDISC" => {
            let (settle, mature, discount, redemption) = (v[0], v[1], v[2], v[3]);
            if discount <= 0.0 || redemption <= 0.0 || mature <= settle {
                return Value::Error(ErrorValue::Num);
            }
            Value::Number(redemption - discount * redemption * year_fraction(settle, mature, basis))
        }
        "YIELDDISC" => {
            let (settle, mature, price, redemption) = (v[0], v[1], v[2], v[3]);
            let frac = year_fraction(settle, mature, basis);
            if price <= 0.0 || redemption <= 0.0 || mature <= settle || frac <= 0.0 {
                return Value::Error(ErrorValue::Num);
            }
            Value::Number((redemption / price - 1.0) / frac)
        }
        "PRICEMAT" | "YIELDMAT" => {
            let (settle, mature, issue, rate, fourth) = (v[0], v[1], v[2], v[3], v[4]);
            if rate < 0.0 || mature <= settle || settle <= issue {
                return Value::Error(ErrorValue::Num);
            }
            let fim = year_fraction(issue, mature, basis);
            let fsm = year_fraction(settle, mature, basis);
            let fis = year_fraction(issue, settle, basis);
            if name == "PRICEMAT" {
                let denom = 1.0 + fsm * fourth;
                if denom == 0.0 {
                    return Value::Error(ErrorValue::Num);
                }
                Value::Number((100.0 + fim * rate * 100.0) / denom - fis * rate * 100.0)
            } else {
                let price = fourth;
                if price <= 0.0 || fsm <= 0.0 {
                    return Value::Error(ErrorValue::Num);
                }
                Value::Number(
                    ((100.0 + fim * rate * 100.0) / (price + fis * rate * 100.0) - 1.0) / fsm,
                )
            }
        }
        _ => Value::Error(ErrorValue::Name),
    }
}

pub(crate) fn eval_workdays_intl(
    ev: &mut Evaluator<'_>,
    sheet: usize,
    args: &[Expr],
    advance: bool,
) -> Value {
    if args.len() < 2 || args.len() > 4 {
        return Value::Error(ErrorValue::Value);
    }
    let (start, second) = match pair_of_numbers(ev, sheet, &args[..2]) {
        Ok([a, b]) => (a.trunc() as i64, b.trunc()),
        Err(e) => return e,
    };

    let mut mask = [false, false, false, false, false, true, true];
    if let Some(arg) = args.get(2) {
        let value = ev.eval_expr(sheet, arg);
        match &value {
            Value::Text(s) if s.len() == 7 && s.bytes().all(|b| b == b'0' || b == b'1') => {
                for (i, b) in s.bytes().enumerate() {
                    mask[i] = b == b'1';
                }
                if mask.iter().all(|d| *d) {
                    return Value::Error(ErrorValue::Value);
                }
            }
            Value::Number(_) | Value::Bool(_) | Value::Empty => {
                let code = value.as_number().unwrap_or(1.0) as i64;
                mask = [false; 7];
                match code {
                    1..=7 => {
                        let first = (code + 3).rem_euclid(7) as usize;
                        mask[first] = true;
                        mask[(first + 1) % 7] = true;
                    }
                    11..=17 => {
                        mask[((code - 11 + 6) % 7) as usize] = true;
                    }
                    _ => return Value::Error(ErrorValue::Num),
                }
            }
            Value::Error(e) => return Value::Error(*e),
            _ => return Value::Error(ErrorValue::Value),
        }
    }

    let holidays: Vec<i64> = match args.get(3) {
        Some(_) => match flatten_numbers(ev, sheet, &args[3..]) {
            Ok(ns) => ns.into_iter().map(|n| n.trunc() as i64).collect(),
            Err(e) => return Value::Error(e),
        },
        None => Vec::new(),
    };
    let is_workday = |serial: i64| {
        let monday_origin = (weekday_of(serial) + 6) % 7;
        !mask[monday_origin as usize] && !holidays.contains(&serial)
    };

    if advance {
        let mut remaining = second as i64;
        if remaining == 0 {
            return Value::Number(start as f64);
        }
        let step = if remaining > 0 { 1 } else { -1 };
        let mut at = start;
        let mut guard = 0;
        while remaining != 0 && guard < 4_000_000 {
            at += step;
            if is_workday(at) {
                remaining -= step;
            }
            guard += 1;
        }
        return Value::Number(at as f64);
    }
    let end = second as i64;
    let (lo, hi) = (start.min(end), start.max(end));
    let count = (lo..=hi).filter(|d| is_workday(*d)).count() as f64;
    Value::Number(if end < start { -count } else { count })
}

pub(crate) fn eval_accrint(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    if args.len() < 6 || args.len() > 8 {
        return Value::Error(ErrorValue::Value);
    }
    let v = match opt_numbers(ev, sheet, args, 6, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0]) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let (issue, first, settle, rate, par, freq) = (v[0], v[1], v[2], v[3], v[4], v[5]);
    let basis = v[6] as i64;
    let from_issue = v[7] != 0.0;
    if rate <= 0.0 || par <= 0.0 || !matches!(freq as i64, 1 | 2 | 4) || !(0..=4).contains(&basis) {
        return Value::Error(ErrorValue::Num);
    }
    let start = if from_issue { issue } else { first.max(issue) };
    if settle <= start {
        return Value::Error(ErrorValue::Num);
    }
    Value::Number(par * rate * year_fraction(start, settle, basis))
}

pub(crate) fn eval_amor(
    ev: &mut Evaluator<'_>,
    sheet: usize,
    args: &[Expr],
    degressive: bool,
) -> Value {
    if args.len() < 6 || args.len() > 7 {
        return Value::Error(ErrorValue::Value);
    }
    let v = match opt_numbers(ev, sheet, args, 6, [0.0; 7]) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let (cost, purchased, first_period, salvage, period, rate) =
        (v[0], v[1], v[2], v[3], v[4], v[5]);
    let basis = v[6] as i64;
    if cost <= 0.0 || rate <= 0.0 || salvage < 0.0 || period < 0.0 || !(0..=4).contains(&basis) {
        return Value::Error(ErrorValue::Num);
    }
    let life = 1.0 / rate;
    let coefficient = if !degressive {
        1.0
    } else {
        match life {
            l if l < 3.0 => 1.0,
            l if l <= 4.0 => 1.5,
            l if l <= 5.0 => 2.0,
            _ => 2.5,
        }
    };
    let effective_rate = rate * coefficient;
    let first_fraction = year_fraction(purchased, first_period, basis);
    let mut book = cost;
    let mut amount = (cost * effective_rate * first_fraction).round();
    if period == 0.0 {
        return Value::Number(amount.min(cost - salvage).max(0.0));
    }
    book -= amount;
    for p in 1..=(period as i64) {
        let remaining_life = life - first_fraction - (p - 1) as f64;
        amount = if !degressive {
            cost * rate
        } else if remaining_life <= 2.0 {
            if remaining_life <= 1.0 {
                book - salvage
            } else {
                (book - salvage) / 2.0
            }
        } else {
            book * effective_rate
        };
        amount = amount.min((book - salvage).max(0.0)).max(0.0);
        if p as f64 == period {
            return Value::Number(amount);
        }
        book -= amount;
    }
    Value::Number(0.0)
}

pub(crate) fn eval_cell_info(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    if args.is_empty() || args.len() > 2 {
        return Value::Error(ErrorValue::Value);
    }
    let kind = match ev.eval_expr(sheet, &args[0]).as_text() {
        Ok(t) => t.trim().to_ascii_lowercase(),
        Err(e) => return Value::Error(e),
    };
    let target = match args.get(1) {
        Some(Expr::Reference(r)) => match r.resolve(ev.origin()) {
            Some(at) => (r.sheet.clone(), at.row, at.col),
            None => return Value::Error(ErrorValue::Ref),
        },
        Some(Expr::Range(a, _)) => match a.resolve(ev.origin()) {
            Some(at) => (a.sheet.clone(), at.row, at.col),
            None => return Value::Error(ErrorValue::Ref),
        },
        Some(_) => return Value::Error(ErrorValue::Value),
        None => match ev.current_cell() {
            Some((_, at)) => (None, at.row, at.col),
            None => return Value::Error(ErrorValue::Value),
        },
    };
    let (sheet_name, row, col) = target;
    let index = match ev.resolve_sheet(&sheet_name, sheet) {
        Some(i) => i,
        None => return Value::Error(ErrorValue::Ref),
    };
    let at = CellRef::new(row, col);
    let wb = ev.workbook();
    let cell = wb.sheets.get(index).and_then(|s| s.cells.get(at));

    match kind.as_str() {
        "address" => Value::Text(format!(
            "${}${}",
            crate::sheets::formula::column_to_letters(col),
            row + 1
        )),
        "col" => Value::Number(col as f64 + 1.0),
        "row" => Value::Number(row as f64 + 1.0),
        "contents" => match cell {
            Some(c) => crate::sheets::eval::value::value_from_cell(&c.value, &wb.strings),
            None => Value::Number(0.0),
        },
        "type" => Value::Text(
            match cell.map(|c| &c.value) {
                None | Some(crate::sheets::model::CellValue::Empty) => "b",
                Some(crate::sheets::model::CellValue::SharedString(_))
                | Some(crate::sheets::model::CellValue::InlineString(_)) => "l",
                _ => "v",
            }
            .to_owned(),
        ),
        "prefix" => {
            let style = cell.and_then(|c| c.style).and_then(|id| wb.styles.get(id));
            Value::Text(
                match style.and_then(|s| s.align) {
                    Some(crate::sheets::model::HAlign::Left) => "'",
                    Some(crate::sheets::model::HAlign::Right) => "\"",
                    Some(crate::sheets::model::HAlign::Center) => "^",
                    Some(crate::sheets::model::HAlign::Fill) => "\\",
                    _ => "",
                }
                .to_owned(),
            )
        }
        "protect" => {
            let locked = cell
                .and_then(|c| c.style)
                .and_then(|id| wb.styles.get(id))
                .and_then(|s| s.locked)
                .unwrap_or(true);
            Value::Number(if locked { 1.0 } else { 0.0 })
        }
        "width" => {
            const DEFAULT_COL: i64 = 8 * 256;
            let width = wb
                .sheets
                .get(index)
                .map(|s| s.columns.size(col, DEFAULT_COL))
                .unwrap_or(DEFAULT_COL);
            Value::Number((width as f64 / 256.0).round())
        }
        "format" => {
            let code = cell
                .and_then(|c| crate::sheets::layout::cell_number_format(wb, c).map(str::to_owned))
                .unwrap_or_default();
            Value::Text(
                if code.is_empty() || code == "General" {
                    "G"
                } else if code.contains('%') {
                    "P0"
                } else if code.contains('$') {
                    "C0"
                } else if code.contains('y') || code.contains('d') {
                    "D1"
                } else if code.contains('h') || code.contains('s') {
                    "D9"
                } else if code.contains("0.00") {
                    "F2"
                } else {
                    "G"
                }
                .to_owned(),
            )
        }
        "color" | "parentheses" => {
            let code = cell
                .and_then(|c| crate::sheets::layout::cell_number_format(wb, c).map(str::to_owned))
                .unwrap_or_default();
            let negative = code.split(';').nth(1).unwrap_or_default();
            let flag = if kind == "color" {
                negative.contains('[')
            } else {
                negative.contains('(')
            };
            Value::Number(if flag { 1.0 } else { 0.0 })
        }
        "filename" => Value::Error(ErrorValue::Na),
        _ => Value::Error(ErrorValue::Value),
    }
}

pub(crate) fn eval_odd_bond(
    ev: &mut Evaluator<'_>,
    sheet: usize,
    name: &str,
    args: &[Expr],
) -> Value {
    let first = name.starts_with("ODDF");
    let wants = if first { 8 } else { 7 };
    if args.len() < wants || args.len() > wants + 1 {
        return Value::Error(ErrorValue::Value);
    }
    let v = match opt_numbers(ev, sheet, args, wants, [0.0; 9]) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let (settle, mature) = (v[0].trunc() as i64, v[1].trunc() as i64);
    let (boundary, rate, third, redemption, freq, basis) = if first {
        (
            v[3].trunc() as i64,
            v[4],
            v[5],
            v[6],
            v[7] as i64,
            v[8] as i64,
        )
    } else {
        (
            v[2].trunc() as i64,
            v[3],
            v[4],
            v[5],
            v[6] as i64,
            v[7] as i64,
        )
    };
    if rate < 0.0 || redemption <= 0.0 || !matches!(freq, 1 | 2 | 4) || !(0..=4).contains(&basis) {
        return Value::Error(ErrorValue::Num);
    }
    let terms = OddBond {
        settle,
        mature,
        boundary,
        rate,
        redemption,
        freq,
        basis,
        first,
    };

    if name.ends_with("PRICE") {
        return match odd_price(&terms, third) {
            Some(p) => Value::Number(p),
            None => Value::Error(ErrorValue::Num),
        };
    }
    let price = third;
    if price <= 0.0 {
        return Value::Error(ErrorValue::Num);
    }
    let f = |y: f64| odd_price(&terms, y).map(|p| p - price);
    let (Some(mut lo_v), Some(mut hi_v)) = (f(-0.99), f(10.0)) else {
        return Value::Error(ErrorValue::Num);
    };
    if lo_v * hi_v > 0.0 {
        return Value::Error(ErrorValue::Num);
    }
    let (mut lo, mut hi) = (-0.99, 10.0);
    for _ in 0..200 {
        let mid = (lo + hi) / 2.0;
        let Some(mid_v) = f(mid) else {
            return Value::Error(ErrorValue::Num);
        };
        if lo_v * mid_v <= 0.0 {
            hi = mid;
            hi_v = mid_v;
        } else {
            lo = mid;
            lo_v = mid_v;
        }
        let _ = hi_v;
    }
    Value::Number((lo + hi) / 2.0)
}

pub(crate) fn eval_mdeterm(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    if args.len() != 1 {
        return Value::Error(ErrorValue::Value);
    }
    let grid = match eval_range_2d(ev, sheet, &args[0]) {
        Ok(g) => g,
        Err(e) => return Value::Error(e),
    };
    let n = grid.rows;
    if n == 0 || n != grid.cols {
        return Value::Error(ErrorValue::Value);
    }
    let mut m = vec![0.0f64; n * n];
    for r in 0..n {
        for c in 0..n {
            match grid.get(r, c).as_number() {
                Ok(v) => m[r * n + c] = v,
                Err(e) => return Value::Error(e),
            }
        }
    }

    let mut det = 1.0f64;
    for col in 0..n {
        let mut pivot = col;
        for r in (col + 1)..n {
            if m[r * n + col].abs() > m[pivot * n + col].abs() {
                pivot = r;
            }
        }
        if m[pivot * n + col] == 0.0 {
            return Value::Number(0.0);
        }
        if pivot != col {
            for c in 0..n {
                m.swap(col * n + c, pivot * n + c);
            }
            det = -det;
        }
        det *= m[col * n + col];
        for r in (col + 1)..n {
            let factor = m[r * n + col] / m[col * n + col];
            for c in col..n {
                m[r * n + c] -= factor * m[col * n + c];
            }
        }
    }
    Value::Number(det)
}

pub(crate) struct OddBond {
    pub(crate) settle: i64,
    pub(crate) mature: i64,
    pub(crate) boundary: i64,
    pub(crate) rate: f64,
    pub(crate) redemption: f64,
    pub(crate) freq: i64,
    pub(crate) basis: i64,
    pub(crate) first: bool,
}

pub(crate) fn odd_price(b: &OddBond, yld: f64) -> Option<f64> {
    let (settle, mature, boundary) = (b.settle, b.mature, b.boundary);
    let (rate, redemption, freq, basis, first) = (b.rate, b.redemption, b.freq, b.basis, b.first);
    let f = freq as f64;
    let coupon = 100.0 * rate / f;
    let k = 1.0 + yld / f;
    let span = |a: i64, b: i64| year_fraction(a as f64, b as f64, basis) * f;

    if first {
        let (_, next) = coupon_period(settle, mature, freq)?;
        let (n, dsc_e, a_e) = bond_terms(settle, mature, freq, basis)?;
        let odd_fraction = span(boundary.min(next), boundary).abs().max(0.0);
        let mut price = redemption / k.powf(n - 1.0 + dsc_e);
        price += coupon * (1.0 + odd_fraction) / k.powf(dsc_e);
        for i in 2..=(n as i64) {
            price += coupon / k.powf(i as f64 - 1.0 + dsc_e);
        }
        Some(price - coupon * a_e)
    } else {
        let dcs = span(boundary, mature).max(0.0);
        let dsc = span(settle, mature).max(0.0);
        let accrued = span(boundary, settle).max(0.0);
        let denominator = 1.0 + (yld / f) * dsc;
        if denominator == 0.0 {
            return None;
        }
        Some((redemption + coupon * dcs) / denominator - coupon * accrued)
    }
}
