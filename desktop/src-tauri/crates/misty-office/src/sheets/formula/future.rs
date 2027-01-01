use crate::sheets::formula::ast::Expr;

const XLFN: &str = "_XLFN.";

const XLWS: &str = "_XLWS.";

pub const FUTURE_FUNCTIONS: &[&str] = &[
    "ACOT",
    "ACOTH",
    "AGGREGATE",
    "ANCHORARRAY",
    "ARABIC",
    "ARRAYTOTEXT",
    "BASE",
    "BETA.DIST",
    "BETA.INV",
    "BINOM.DIST",
    "BINOM.DIST.RANGE",
    "BINOM.INV",
    "BITAND",
    "BITLSHIFT",
    "BITOR",
    "BITRSHIFT",
    "BITXOR",
    "BYCOL",
    "BYROW",
    "CEILING.MATH",
    "CEILING.PRECISE",
    "CHISQ.DIST",
    "CHISQ.DIST.RT",
    "CHISQ.INV",
    "CHISQ.INV.RT",
    "CHISQ.TEST",
    "CHOOSECOLS",
    "CHOOSEROWS",
    "COMBINA",
    "CONCAT",
    "CONFIDENCE.NORM",
    "CONFIDENCE.T",
    "COT",
    "COTH",
    "COVARIANCE.P",
    "COVARIANCE.S",
    "CSC",
    "CSCH",
    "DAYS",
    "DECIMAL",
    "DROP",
    "ENCODEURL",
    "ERF.PRECISE",
    "ERFC.PRECISE",
    "EXPAND",
    "EXPON.DIST",
    "F.DIST",
    "F.DIST.RT",
    "F.INV",
    "F.INV.RT",
    "F.TEST",
    "FILTER",
    "FLOOR.MATH",
    "FLOOR.PRECISE",
    "FORECAST.LINEAR",
    "FORMULATEXT",
    "GAMMA",
    "GAMMA.DIST",
    "GAMMA.INV",
    "GAMMALN.PRECISE",
    "GAUSS",
    "HSTACK",
    "HYPGEOM.DIST",
    "IFNA",
    "IFS",
    "IMCOSH",
    "IMCOT",
    "IMCSC",
    "IMCSCH",
    "IMSEC",
    "IMSECH",
    "IMSINH",
    "IMTAN",
    "ISFORMULA",
    "ISOMITTED",
    "ISOWEEKNUM",
    "LAMBDA",
    "LET",
    "LOGNORM.DIST",
    "LOGNORM.INV",
    "MAKEARRAY",
    "MAP",
    "MAXIFS",
    "MINIFS",
    "MODE.MULT",
    "MODE.SNGL",
    "MUNIT",
    "NEGBINOM.DIST",
    "NORM.DIST",
    "NORM.INV",
    "NORM.S.DIST",
    "NORM.S.INV",
    "NUMBERVALUE",
    "PDURATION",
    "PERCENTILE.EXC",
    "PERCENTILE.INC",
    "PERCENTRANK.EXC",
    "PERCENTRANK.INC",
    "PERMUTATIONA",
    "PHI",
    "POISSON.DIST",
    "QUARTILE.EXC",
    "QUARTILE.INC",
    "RANDARRAY",
    "RANK.AVG",
    "RANK.EQ",
    "REDUCE",
    "RRI",
    "SCAN",
    "SEC",
    "SECH",
    "SEQUENCE",
    "SHEET",
    "SHEETS",
    "SINGLE",
    "SKEW.P",
    "SORT",
    "SORTBY",
    "STDEV.P",
    "STDEV.S",
    "SWITCH",
    "T.DIST",
    "T.DIST.2T",
    "T.DIST.RT",
    "T.INV",
    "T.INV.2T",
    "T.TEST",
    "TAKE",
    "TEXTAFTER",
    "TEXTBEFORE",
    "TEXTJOIN",
    "TEXTSPLIT",
    "TOCOL",
    "TOROW",
    "TRIMRANGE",
    "UNICHAR",
    "UNICODE",
    "UNIQUE",
    "VALUETOTEXT",
    "VAR.P",
    "VAR.S",
    "VSTACK",
    "WEIBULL.DIST",
    "WRAPCOLS",
    "WRAPROWS",
    "XLOOKUP",
    "XMATCH",
    "XOR",
    "Z.TEST",
];

#[must_use]
pub fn is_future_function(name: &str) -> bool {
    FUTURE_FUNCTIONS.binary_search(&name).is_ok()
}

const WORKSHEET_QUALIFIED: &[&str] = &["FILTER", "SORT"];

const ONCE_WRONGLY_PREFIXED: &[&str] = &[
    "ECMA.CEILING",
    "ISO.CEILING",
    "NETWORKDAYS.INTL",
    "WORKDAY.INTL",
];

pub fn qualify_future_functions(expr: &mut Expr) -> bool {
    map_function_names(expr, &mut |name| {
        if !is_future_function(name) {
            None
        } else if WORKSHEET_QUALIFIED.contains(&name) {
            Some(format!("{XLFN}{XLWS}{name}"))
        } else {
            Some(format!("{XLFN}{name}"))
        }
    })
}

pub fn strip_future_prefixes(expr: &mut Expr) -> bool {
    map_function_names(expr, &mut |name| {
        let rest = strip_prefix_ignoring_case(name, XLFN)?;
        let (ws, bare) = match strip_prefix_ignoring_case(rest, XLWS) {
            Some(bare) => (true, bare),
            None => (false, rest),
        };
        if is_future_function(bare) || ONCE_WRONGLY_PREFIXED.contains(&bare) {
            return Some(bare.to_owned());
        }
        let kept = if ws {
            format!("_xlfn._xlws.{bare}")
        } else {
            format!("_xlfn.{bare}")
        };
        (kept != *name).then_some(kept)
    })
}

const XLPM: &str = "_XLPM.";

pub fn qualify_bound_names(expr: &mut Expr) -> bool {
    let mut scope: Vec<String> = Vec::new();
    qualify_in_scope(expr, &mut scope)
}

pub fn strip_bound_name_prefixes(expr: &mut Expr) -> bool {
    map_names(expr, &mut |name| {
        strip_prefix_ignoring_case(name, XLPM).map(str::to_owned)
    })
}

fn strip_prefix_ignoring_case<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    if text.len() >= prefix.len() && text[..prefix.len()].eq_ignore_ascii_case(prefix) {
        return Some(&text[prefix.len()..]);
    }
    None
}

fn qualify_in_scope(expr: &mut Expr, scope: &mut Vec<String>) -> bool {
    match expr {
        Expr::Name(name) => {
            if scope.iter().any(|b| b.eq_ignore_ascii_case(name)) {
                *name = format!("{XLPM}{name}");
                return true;
            }
            false
        }
        Expr::Function { name, args } if is_binder(name, "LAMBDA") && !args.is_empty() => {
            let depth = scope.len();
            let last = args.len() - 1;
            let mut changed = false;
            for param in &mut args[..last] {
                if let Expr::Name(n) = param {
                    scope.push(n.clone());
                    *n = format!("{XLPM}{n}");
                    changed = true;
                }
            }
            changed |= qualify_in_scope(&mut args[last], scope);
            scope.truncate(depth);
            changed
        }
        Expr::Function { name, args } if is_binder(name, "LET") && args.len() >= 3 => {
            let depth = scope.len();
            let last = args.len() - 1;
            let mut changed = false;
            let mut i = 0;
            while i + 1 < last {
                changed |= qualify_in_scope(&mut args[i + 1], scope);
                if let Some(Expr::Name(n)) = args.get_mut(i) {
                    scope.push(n.clone());
                    *n = format!("{XLPM}{n}");
                    changed = true;
                }
                i += 2;
            }
            changed |= qualify_in_scope(&mut args[last], scope);
            scope.truncate(depth);
            changed
        }
        Expr::Function { args, .. } => {
            let mut changed = false;
            for arg in args {
                changed |= qualify_in_scope(arg, scope);
            }
            changed
        }
        Expr::Call { callee, args } => {
            let mut changed = qualify_in_scope(callee, scope);
            for arg in args {
                changed |= qualify_in_scope(arg, scope);
            }
            changed
        }
        Expr::Unary { operand, .. } => qualify_in_scope(operand, scope),
        Expr::Binary { left, right, .. } => {
            let l = qualify_in_scope(left, scope);
            let r = qualify_in_scope(right, scope);
            l || r
        }
        _ => false,
    }
}

fn is_binder(name: &str, want: &str) -> bool {
    name.eq_ignore_ascii_case(want)
        || strip_prefix_ignoring_case(name, XLFN)
            .is_some_and(|rest| rest.eq_ignore_ascii_case(want))
}

fn map_names(expr: &mut Expr, f: &mut impl FnMut(&str) -> Option<String>) -> bool {
    let mut changed = false;
    match expr {
        Expr::Name(name) => {
            if let Some(next) = f(name) {
                *name = next;
                changed = true;
            }
        }
        Expr::Function { args, .. } => {
            for arg in args {
                changed |= map_names(arg, f);
            }
        }
        Expr::Call { callee, args } => {
            changed |= map_names(callee, f);
            for arg in args {
                changed |= map_names(arg, f);
            }
        }
        Expr::Unary { operand, .. } => changed |= map_names(operand, f),
        Expr::Binary { left, right, .. } => {
            changed |= map_names(left, f);
            changed |= map_names(right, f);
        }
        _ => {}
    }
    changed
}

fn map_function_names(expr: &mut Expr, f: &mut impl FnMut(&str) -> Option<String>) -> bool {
    let mut changed = false;
    match expr {
        Expr::Function { name, args } => {
            if let Some(next) = f(name) {
                *name = next;
                changed = true;
            }
            for arg in args {
                changed |= map_function_names(arg, f);
            }
        }
        Expr::Call { callee, args } => {
            changed |= map_function_names(callee, f);
            for arg in args {
                changed |= map_function_names(arg, f);
            }
        }
        Expr::Unary { operand, .. } => changed |= map_function_names(operand, f),
        Expr::Binary { left, right, .. } => {
            changed |= map_function_names(left, f);
            changed |= map_function_names(right, f);
        }
        _ => {}
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sheets::formula::parse;

    fn qualified(src: &str) -> String {
        let mut expr = parse(src).unwrap();
        qualify_future_functions(&mut expr);
        expr.to_string()
    }

    fn stripped(src: &str) -> String {
        let mut expr = parse(src).unwrap();
        strip_future_prefixes(&mut expr);
        expr.to_string()
    }

    #[test]
    fn each_function_is_written_as_excel_writes_it() {
        assert_eq!(
            qualified("FILTER(A1:A3,B1:B3)"),
            "_XLFN._XLWS.FILTER(A1:A3,B1:B3)"
        );
        assert_eq!(qualified("SORT(A1:A3)"), "_XLFN._XLWS.SORT(A1:A3)");
        assert_eq!(
            qualified("SORTBY(A1:A3,B1:B3)"),
            "_XLFN.SORTBY(A1:A3,B1:B3)"
        );
        for bare in [
            "ECMA.CEILING(1.2,1)",
            "ISO.CEILING(1.2,1)",
            "NETWORKDAYS.INTL(A1,B1)",
            "WORKDAY.INTL(A1,3)",
        ] {
            assert_eq!(
                qualified(bare),
                bare,
                "{bare} must be written without a prefix"
            );
        }
    }

    #[test]
    fn a_wrongly_prefixed_file_from_an_older_build_still_reads() {
        assert_eq!(
            stripped("_xlfn.NETWORKDAYS.INTL(A1,B1)"),
            "NETWORKDAYS.INTL(A1,B1)"
        );
        assert_eq!(stripped("_xlfn.ISO.CEILING(1.2,1)"), "ISO.CEILING(1.2,1)");
        assert_eq!(stripped("_xlfn._xlws.SORT(A1:A3)"), "SORT(A1:A3)");
        assert_eq!(stripped("_xlfn.FILTER(A1:A3,B1:B3)"), "FILTER(A1:A3,B1:B3)");
    }

    #[test]
    fn the_table_is_sorted_so_the_lookup_is_correct() {
        let mut sorted = FUTURE_FUNCTIONS.to_vec();
        sorted.sort_unstable();
        assert_eq!(FUTURE_FUNCTIONS, sorted.as_slice());
        assert_eq!(
            sorted.len(),
            {
                sorted.dedup();
                sorted.len()
            },
            "and has no duplicates"
        );
    }

    #[test]
    fn a_future_function_is_written_with_the_prefix() {
        assert_eq!(
            qualified("CONCAT(\"a\",\"b\")"),
            "_XLFN.CONCAT(\"a\",\"b\")"
        );
        assert_eq!(
            qualified("XLOOKUP(1,A1:A3,B1:B3)"),
            "_XLFN.XLOOKUP(1,A1:A3,B1:B3)"
        );
    }

    #[test]
    fn a_function_the_format_already_knew_is_left_alone() {
        assert_eq!(qualified("SUM(A1:A3)"), "SUM(A1:A3)");
        assert_eq!(qualified("IF(A1>0,1,2)"), "IF(A1>0,1,2)");
        assert_eq!(
            qualified("CONCATENATE(\"a\",\"b\")"),
            "CONCATENATE(\"a\",\"b\")"
        );
    }

    #[test]
    fn nesting_is_reached_on_both_sides() {
        assert_eq!(
            qualified("IF(ISFORMULA(A1),CONCAT(\"a\",TEXTJOIN(\",\",TRUE,B1:B3)),SUM(C1:C3))"),
            "IF(_XLFN.ISFORMULA(A1),_XLFN.CONCAT(\"a\",_XLFN.TEXTJOIN(\",\",TRUE,B1:B3)),SUM(C1:C3))"
        );
        assert_eq!(qualified("1+DAYS(A1,B1)*2"), "1+_XLFN.DAYS(A1,B1)*2");
    }

    #[test]
    fn a_first_class_call_is_reached_through_its_callee_and_its_arguments() {
        let out = qualified("LAMBDA(x,x+1)(SEQUENCE(3))");
        assert!(out.starts_with("_XLFN.LAMBDA("), "the callee: {out}");
        assert!(out.contains("_XLFN.SEQUENCE(3)"), "the argument: {out}");
    }

    #[test]
    fn reading_strips_what_writing_added() {
        for src in [
            "CONCAT(\"a\",\"b\")",
            "IF(ISFORMULA(A1),XLOOKUP(1,A1:A3,B1:B3),SUM(C1:C3))",
            "LET(x,1,x+1)",
        ] {
            let mut expr = parse(src).unwrap();
            qualify_future_functions(&mut expr);
            strip_future_prefixes(&mut expr);
            assert_eq!(expr, parse(src).unwrap(), "round trip of {src}");
        }
    }

    #[test]
    fn the_prefixes_are_matched_however_the_file_spells_them() {
        let mut expr = parse("_xlfn.LAMBDA(_xlpm.x,_xlpm.x+1)").unwrap();
        strip_future_prefixes(&mut expr);
        strip_bound_name_prefixes(&mut expr);
        assert_eq!(expr.to_string(), "LAMBDA(x,x+1)");
    }

    #[test]
    fn the_worksheet_prefix_is_stripped_too() {
        assert_eq!(
            stripped("_xlfn._xlws.FILTER(A1:A3,B1:B3)"),
            "FILTER(A1:A3,B1:B3)"
        );
        assert_eq!(stripped("_xlfn.CONCAT(\"a\")"), "CONCAT(\"a\")");
    }

    #[test]
    fn a_prefixed_function_we_do_not_implement_keeps_its_prefix() {
        assert_eq!(
            stripped("_xlfn.NOTAREALFUNCTION(1)"),
            "_xlfn.NOTAREALFUNCTION(1)"
        );
        assert_eq!(
            stripped("_xlfn._xlws.NOTAREALFUNCTION(1)"),
            "_xlfn._xlws.NOTAREALFUNCTION(1)"
        );
        let mut expr = parse("_xlfn.FORECAST.ETS(4.2)").unwrap();
        strip_future_prefixes(&mut expr);
        qualify_future_functions(&mut expr);
        assert_eq!(expr.to_string(), "_xlfn.FORECAST.ETS(4.2)");
    }

    #[test]
    fn the_functions_xl_feat_012_added_are_written_with_the_prefix() {
        for name in [
            "XOR",
            "AGGREGATE",
            "FORMULATEXT",
            "CEILING.MATH",
            "GAMMA",
            "GAUSS",
            "PHI",
            "T.DIST",
            "ACOT",
            "ARABIC",
            "BASE",
            "DECIMAL",
            "MUNIT",
            "IMCOT",
            "IMSECH",
            "ENCODEURL",
            "VSTACK",
            "TAKE",
            "TEXTSPLIT",
            "RANDARRAY",
            "ARRAYTOTEXT",
            "TRIMRANGE",
        ] {
            let mut expr = parse(&format!("{name}(1)")).unwrap();
            assert!(qualify_future_functions(&mut expr), "{name} written bare");
            assert_eq!(expr.to_string(), format!("_XLFN.{name}(1)"));
            assert!(strip_future_prefixes(&mut expr));
            assert_eq!(expr.to_string(), format!("{name}(1)"));
        }
    }

    #[test]
    fn qualifying_twice_does_not_stack_prefixes() {
        let mut expr = parse("CONCAT(\"a\")").unwrap();
        qualify_future_functions(&mut expr);
        qualify_future_functions(&mut expr);
        assert_eq!(expr.to_string(), "_XLFN.CONCAT(\"a\")");
    }

    #[test]
    fn nothing_to_do_is_reported_as_nothing_to_do() {
        let mut expr = parse("SUM(A1:A3)").unwrap();
        assert!(!qualify_future_functions(&mut expr));
        assert!(!strip_future_prefixes(&mut expr));
    }

    fn bound(src: &str) -> String {
        let mut expr = parse(src).unwrap();
        qualify_bound_names(&mut expr);
        expr.to_string()
    }

    #[test]
    fn a_lambda_parameter_is_prefixed_where_it_binds_and_where_it_is_used() {
        assert_eq!(
            bound("LAMBDA(x,x+1)"),
            "LAMBDA(_XLPM.x,_XLPM.x+1)",
            "the parameter and the body reference are the same name"
        );
        assert_eq!(
            bound("LAMBDA(a,b,a*b)"),
            "LAMBDA(_XLPM.a,_XLPM.b,_XLPM.a*_XLPM.b)"
        );
    }

    #[test]
    fn a_defined_name_is_left_alone() {
        assert_eq!(bound("TaxRate*2"), "TaxRate*2");
        assert_eq!(
            bound("LAMBDA(x,x*TaxRate)"),
            "LAMBDA(_XLPM.x,_XLPM.x*TaxRate)",
            "bound and free names side by side"
        );
    }

    #[test]
    fn a_binding_does_not_escape_the_expression_that_made_it() {
        assert_eq!(
            bound("LAMBDA(x,x+1)(1)+x"),
            "LAMBDA(_XLPM.x,_XLPM.x+1)(1)+x"
        );
    }

    #[test]
    fn let_binds_in_order_so_a_value_cannot_see_its_own_name() {
        assert_eq!(
            bound("LET(x,1,y,x+1,y)"),
            "LET(_XLPM.x,1,_XLPM.y,_XLPM.x+1,_XLPM.y)"
        );
        assert_eq!(bound("LET(x,x,x)"), "LET(_XLPM.x,x,_XLPM.x)");
    }

    #[test]
    fn an_inner_binding_shadows_an_outer_one() {
        assert_eq!(
            bound("LET(x,1,LET(x,x+1,x))"),
            "LET(_XLPM.x,1,LET(_XLPM.x,_XLPM.x+1,_XLPM.x))"
        );
    }

    #[test]
    fn the_bound_names_survive_a_round_trip() {
        for src in [
            "LAMBDA(x,x+1)",
            "LET(x,1,y,x+1,y)",
            "LAMBDA(x,x*TaxRate)",
            "MAP(A1:A3,LAMBDA(v,v*2))",
        ] {
            let mut expr = parse(src).unwrap();
            qualify_bound_names(&mut expr);
            qualify_future_functions(&mut expr);
            strip_future_prefixes(&mut expr);
            strip_bound_name_prefixes(&mut expr);
            assert_eq!(expr, parse(src).unwrap(), "round trip of {src}");
        }
    }

    #[test]
    fn the_two_passes_compose_into_what_the_file_carries() {
        let mut expr = parse("LAMBDA(x,x+1)").unwrap();
        qualify_bound_names(&mut expr);
        qualify_future_functions(&mut expr);
        assert_eq!(expr.to_string(), "_XLFN.LAMBDA(_XLPM.x,_XLPM.x+1)");
    }

    #[test]
    fn the_bound_name_pass_tolerates_an_already_qualified_binder() {
        let mut expr = parse("LAMBDA(x,x+1)").unwrap();
        qualify_future_functions(&mut expr);
        qualify_bound_names(&mut expr);
        assert_eq!(expr.to_string(), "_XLFN.LAMBDA(_XLPM.x,_XLPM.x+1)");
    }

    #[test]
    fn reading_strips_the_prefix_wherever_it_appears() {
        let mut expr = parse("_xlfn.LAMBDA(_xlpm.x,_xlpm.x+1)").unwrap();
        strip_future_prefixes(&mut expr);
        strip_bound_name_prefixes(&mut expr);
        assert_eq!(expr.to_string(), "LAMBDA(x,x+1)");
    }
}
