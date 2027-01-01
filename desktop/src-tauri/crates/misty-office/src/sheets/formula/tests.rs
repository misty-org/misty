use crate::sheets::formula::ast::{BinaryOp, Expr, UnaryOp};
use crate::sheets::formula::parse::parse;

fn num(n: f64) -> Expr {
    Expr::Number(n)
}

#[test]
fn parses_literals() {
    assert_eq!(parse("42").unwrap(), num(42.0));
    assert_eq!(parse("3.5").unwrap(), num(3.5));
    assert_eq!(parse("TRUE").unwrap(), Expr::Bool(true));
    assert_eq!(parse("false").unwrap(), Expr::Bool(false));
    assert_eq!(parse("\"hi\"").unwrap(), Expr::Text("hi".to_owned()));
    assert_eq!(parse("#REF!").unwrap(), Expr::Error("#REF!".to_owned()));
}

#[test]
fn parses_references_and_ranges() {
    let expr = parse("A1").unwrap();
    assert!(matches!(expr, Expr::Reference(r) if r.col == 0 && r.row == 0));
    let expr = parse("Sheet2!$B$7").unwrap();
    assert!(
        matches!(expr, Expr::Reference(r) if r.sheet.as_deref() == Some("Sheet2") && r.col_absolute)
    );
    let expr = parse("A1:B2").unwrap();
    assert!(matches!(expr, Expr::Range(a, b) if a.col == 0 && b.col == 1 && b.row == 1));
    let expr = parse("'My Sheet'!C3").unwrap();
    assert!(matches!(expr, Expr::Reference(r) if r.sheet.as_deref() == Some("My Sheet")));
}

#[test]
fn respects_precedence() {
    let expr = parse("1+2*3").unwrap();
    let Expr::Binary {
        op: BinaryOp::Add,
        right,
        ..
    } = expr
    else {
        panic!("expected add at the root");
    };
    assert!(matches!(
        *right,
        Expr::Binary {
            op: BinaryOp::Multiply,
            ..
        }
    ));

    let expr = parse("2^3^2").unwrap();
    let Expr::Binary {
        op: BinaryOp::Power,
        left,
        ..
    } = expr
    else {
        panic!("expected power at the root");
    };
    assert!(matches!(
        *left,
        Expr::Binary {
            op: BinaryOp::Power,
            ..
        }
    ));
}

#[test]
fn parses_unary_and_percent() {
    assert!(matches!(
        parse("-A1").unwrap(),
        Expr::Unary {
            op: UnaryOp::Negate,
            ..
        }
    ));
    assert!(matches!(
        parse("10%").unwrap(),
        Expr::Unary {
            op: UnaryOp::Percent,
            ..
        }
    ));
}

#[test]
fn parses_functions() {
    let expr = parse("SUM(A1:B2, 3)").unwrap();
    let Expr::Function { name, args } = expr else {
        panic!("expected function");
    };
    assert_eq!(name, "SUM");
    assert_eq!(args.len(), 2);
    assert!(matches!(args[0], Expr::Range(..)));

    assert!(matches!(parse("if(A1>0,1,-1)").unwrap(), Expr::Function { name, .. } if name == "IF"));
    assert!(
        matches!(parse("NOW()").unwrap(), Expr::Function { name, args } if name == "NOW" && args.is_empty())
    );
}

#[test]
fn roundtrips_through_pretty_printer() {
    for input in [
        "42",
        "3.5",
        "TRUE",
        "\"quote \"\"inside\"\"\"",
        "A1",
        "$B$7",
        "Sheet2!C3",
        "A1:B2",
        "1+2*3",
        "2^3^2",
        "-A1",
        "10%",
        "(1+2)*3",
        "SUM(A1:B2,3)",
        "IF(A1>=0,\"pos\",\"neg\")",
        "A1&\"x\"",
        "MyName+1",
        "2^3^2",
        "(2^3)^2",
        "1-2-3",
        "1-(2-3)",
        "8/4/2",
        "8/(4/2)",
        "-2^2",
        "-(2^2)",
        "1+-2",
        "-A1%",
        "(-A1)%",
        "(1+2)%",
        "1<2=TRUE",
        "\"a\"&\"b\"&\"c\"",
        "1+2&\"x\"",
        "(1+2)*(3-4)",
        "SUM(A1:A3)/COUNT(A1:A3)",
    ] {
        let first = parse(input).unwrap_or_else(|e| panic!("parse {input:?}: {e}"));
        let printed = first.to_string();
        let second =
            parse(&printed).unwrap_or_else(|e| panic!("reparse {printed:?} (from {input:?}): {e}"));
        assert_eq!(
            first, second,
            "round-trip changed AST for {input:?} -> {printed:?}"
        );
    }
}

#[test]
fn rejects_malformed() {
    assert!(parse("1+").is_err());
    assert!(parse("(1+2").is_err());
    assert!(parse("1 2").is_err());
    assert!(parse("\"unterminated").is_err());
}

#[test]
fn structured_references_parse_and_print() {
    for text in [
        "SUM(Sales[Amount])",
        "SUM(Sales[#All])",
        "SUM([Amount])",
        "SUM(Sales[[#Headers],[Amount]])",
        "Sales[@Amount]*2",
        "[@[Unit Price]]*[@Qty]",
        "Sales[[#This Row],[Unit Price]]",
        "SUM(Sales[[#Data],[Unit Price]:[Qty]])",
        "SUM(Sales[@])",
        "SUBTOTAL(109,[Qty])",
    ] {
        let expr = parse(text).unwrap_or_else(|e| panic!("{text}: {e}"));
        assert_eq!(expr.to_string(), text, "round trip of {text}");
    }
}

#[test]
fn an_unterminated_structured_reference_is_an_error() {
    assert!(parse("SUM(Sales[Amount)").is_err());
}

#[test]
fn axis_references_parse_and_print_back_verbatim() {
    for text in [
        "A:A",
        "$A:$C",
        "Sheet1!$1:$2",
        "SUM(A:A)",
        "SUM(Sheet1!$1:$1)",
    ] {
        let expr = parse(text).unwrap_or_else(|e| panic!("{text}: {e}"));
        assert_eq!(expr.to_string(), text, "round trip");
    }
}

#[test]
fn a_bare_column_letter_is_still_a_name() {
    assert!(matches!(parse("A").unwrap(), Expr::Name(n) if n == "A"));
    assert!(matches!(parse("A + 1").unwrap(), Expr::Binary { .. }));
    assert!(matches!(parse("A:A").unwrap(), Expr::Range(..)));
}

#[test]
fn an_unnamed_axis_spans_the_sheet_but_is_marked() {
    let Expr::Range(a, b) = parse("A:A").unwrap() else {
        panic!("expected a range");
    };
    assert!(a.row_implicit && b.row_implicit);
    assert_eq!(
        (a.row, b.row),
        (0, i64::from(crate::sheets::formula::MAX_ROW))
    );
    assert_eq!((a.col, b.col), (0, 0));
}

#[test]
fn reading_an_unnamed_axis_lower_down_leaves_it_alone() {
    use crate::sheets::formula::print::print_at;
    use crate::sheets::formula::stored::Origin;
    assert_eq!(
        print_at(&parse("SUM(A:A)").unwrap(), Origin::at(5, 0)),
        "SUM(A:A)"
    );
    assert_eq!(
        print_at(&parse("SUM(A1:A3)").unwrap(), Origin::at(5, 0)),
        "SUM(A6:A8)"
    );
}

#[test]
fn prints_what_was_typed() {
    for input in [
        "1+2*3",
        "2*3+1",
        "1+2*3-4/5",
        "A1*B1+C1",
        "-A1+B1",
        "A1&B1&C1",
        "A1<B1",
        "SUM(A1:A9)/COUNT(A1:A9)",
        "IF(A1>0,B1*2,C1/2)",
        "(1+2)*3",
        "8/(4/2)",
        "1-(2-3)",
        "2^(3^2)",
        "-(2^2)",
        "(A1+B1)/(C1-D1)",
        "(1+2)%",
        "2^3^2",
        "42",
        "A1",
        "$B$7",
        "Sheet2!C3",
        "SUM(A1:B2,3)",
        "10%",
        "TRUE",
    ] {
        let printed = parse(input)
            .unwrap_or_else(|e| panic!("parse {input:?}: {e}"))
            .to_string();
        assert_eq!(
            printed, input,
            "the editor would show {printed:?} for a cell typed as {input:?}"
        );
    }
}

#[test]
fn redundant_brackets_are_not_preserved() {
    for (typed, shown) in [
        ("(1+2*3)", "1+2*3"),
        ("1+(2*3)", "1+2*3"),
        ("((A1))", "A1"),
        ("(SUM(A1:A3))", "SUM(A1:A3)"),
        ("(2^3)^2", "2^3^2"),
        ("(1-2)-3", "1-2-3"),
    ] {
        assert_eq!(parse(typed).unwrap().to_string(), shown);
    }
}

mod depth_bounds {
    use crate::sheets::formula::FormulaError;
    use crate::sheets::formula::parse::{MAX_CHAIN, MAX_DEPTH};

    use super::*;

    fn nested(open: &str, close: &str, times: usize) -> String {
        format!("{}1{}", open.repeat(times), close.repeat(times))
    }

    #[test]
    fn nesting_is_refused_rather_than_followed_off_the_stack() {
        for src in [
            nested("(", ")", 20_000),
            nested("SUM(", ")", 20_000),
            format!("{}1", "-".repeat(20_000)),
        ] {
            assert!(
                matches!(parse(&src), Err(FormulaError::TooDeep { .. })),
                "should refuse a {}-deep expression",
                src.len()
            );
        }
    }

    #[test]
    fn a_long_operator_chain_is_refused_even_though_parsing_it_never_recurses() {
        let src = format!("1{}", "+1".repeat(200_000));
        assert!(matches!(parse(&src), Err(FormulaError::TooDeep { .. })));
    }

    #[test]
    fn what_is_accepted_can_also_be_printed_and_dropped() {
        for src in [
            nested("(", ")", (MAX_DEPTH - 1) as usize),
            format!("1{}", "+1".repeat((MAX_CHAIN - 1) as usize)),
        ] {
            let expr = parse(&src).expect("inside the bounds");
            let printed = expr.to_string();
            assert!(!printed.is_empty());
            assert!(parse(&printed).is_ok(), "and it round-trips");
            drop(expr);
        }
    }

    #[test]
    fn the_limits_leave_room_for_formulas_people_actually_write() {
        assert!(
            parse(&nested("SUM(", ")", 64)).is_ok(),
            "Excel's own ceiling"
        );
        assert!(parse("SUM(A1:A9)/COUNT(A1:A9)+MAX(B1:B9)").is_ok());
        assert!(
            parse(&format!("1{}", "+1".repeat((MAX_CHAIN - 1) as usize))).is_ok(),
            "and a chain up to the measured limit"
        );
    }

    #[test]
    fn the_chain_limit_is_measured_against_the_smallest_stack_not_the_largest() {
        let survived = std::thread::Builder::new()
            .stack_size(1024 * 1024)
            .spawn(|| {
                let src = format!("1{}", "+1".repeat((MAX_CHAIN - 1) as usize));
                let expr = parse(&src).expect("the accepted maximum");
                let printed = expr.to_string();
                assert!(parse(&printed).is_ok());
                drop(expr);
            })
            .expect("spawn")
            .join();
        assert!(
            survived.is_ok(),
            "the accepted maximum must fit the smallest stack"
        );
    }

    #[test]
    fn the_nesting_limit_is_excels_own() {
        assert_eq!(MAX_DEPTH, 65);
        assert!(
            parse(&nested("SUM(", ")", 64)).is_ok(),
            "exactly Excel's ceiling must parse"
        );
        assert!(matches!(
            parse(&nested("SUM(", ")", 65)),
            Err(FormulaError::TooDeep { .. })
        ));
    }
}

#[test]
fn a_sheet_name_survives_being_printed_and_read_back() {
    for name in [
        "2024",
        "1",
        "2025Q1",
        "A1",
        "XFD1048576",
        "R",
        "C",
        "R1C1",
        "My Sheet",
        "Q1'24",
        "Sheet1",
        "_hidden",
        "Data2024",
    ] {
        let reference = crate::sheets::formula::CellReference {
            sheet: Some(name.to_owned()),
            col: 0,
            row: 0,
            col_absolute: false,
            row_absolute: false,
            row_implicit: false,
            col_implicit: false,
        };
        let printed = format!("{reference}");
        let expression = format!("{printed}*2");
        let parsed = parse(&expression).unwrap_or_else(|e| {
            panic!("sheet {name:?} printed as {printed:?} and would not parse back: {e}")
        });
        let found = format!("{parsed:?}");
        assert!(
            found.contains(name),
            "sheet {name:?} printed as {printed:?} and parsed back as something else: {found}"
        );
    }
}

#[test]
fn an_ordinary_sheet_name_is_still_written_without_quotes() {
    let bare = |name: &str| {
        format!(
            "{}",
            crate::sheets::formula::CellReference {
                sheet: Some(name.to_owned()),
                col: 0,
                row: 0,
                col_absolute: false,
                row_absolute: false,
                row_implicit: false,
                col_implicit: false,
            }
        )
    };
    assert_eq!(bare("Sheet1"), "Sheet1!A1");
    assert_eq!(bare("_x"), "_x!A1");
    assert_eq!(bare("Data2024"), "Data2024!A1");
    assert_eq!(bare("2024"), "'2024'!A1");
    assert_eq!(bare("A1"), "'A1'!A1");
}

#[test]
fn power_is_left_associative_as_in_excel() {
    let e = crate::sheets::formula::parse("2^3^2").unwrap();
    assert_eq!(
        e,
        crate::sheets::formula::parse("(2^3)^2").unwrap(),
        "2^3^2 must parse as (2^3)^2"
    );
    assert_eq!(
        crate::sheets::formula::parse("(2^3)^2")
            .unwrap()
            .to_string(),
        "2^3^2"
    );
    assert_eq!(
        crate::sheets::formula::parse("2^(3^2)")
            .unwrap()
            .to_string(),
        "2^(3^2)"
    );
}

#[test]
fn whole_row_references_parse_and_print_like_whole_columns() {
    for text in [
        "1:1",
        "5:10",
        "$1:$3",
        "1:$3",
        "Sheet1!1:1",
        "Sheet1!$1:$1",
        "'My Sheet'!2:5",
        "SUM(1:1)",
        "SUM(3:3,A:A)",
        "1048576:1048576",
    ] {
        let expr = parse(text).unwrap_or_else(|e| panic!("{text}: {e}"));
        let Expr::Range(a, b) = first_arg(&expr) else {
            panic!("{text}: not a range: {expr:?}");
        };
        assert!(
            a.col_implicit && b.col_implicit,
            "{text}: rows name no column"
        );
        assert_eq!(expr.to_string(), text, "round trip");
    }
    let Expr::Range(a, b) = parse("5:10").unwrap() else {
        unreachable!()
    };
    assert_eq!((a.row, b.row), (4, 9));
    assert_eq!(
        (a.col, b.col),
        (0, i64::from(crate::sheets::formula::MAX_COL))
    );
    assert!(parse("0:1").is_err());
    assert!(parse("1048577:1048577").is_err());
    assert_eq!(parse("1").unwrap(), num(1.0));
    assert!(matches!(parse("1.5").unwrap(), Expr::Number(_)));
    assert!(parse("1.5:2").is_err());
}

#[test]
fn a_range_does_not_mix_a_cell_with_a_whole_row_or_column() {
    for text in ["A1:3", "3:A1", "A:3", "3:A", "A1:B", "B:A1"] {
        assert!(parse(text).is_err(), "{text} parsed: {:?}", parse(text));
    }
}

fn first_arg(expr: &Expr) -> &Expr {
    match expr {
        Expr::Function { args, .. } => first_arg(&args[0]),
        other => other,
    }
}

#[test]
fn array_constants_parse_and_print_as_typed() {
    for text in [
        "{1,2,3}",
        "{1;2}",
        "{1,2;3,4}",
        "{\"a\",TRUE,#N/A,-1.5}",
        "{-1,0.25;1E+20,FALSE}",
        "SUM(COUNTIF(E1:E5,{\"a\",\"b\"}))",
        "CHOOSE({1,2},A1,B1)",
        "{1,2}+{10;20}",
        "{\"say \"\"hi\"\"\"}",
    ] {
        let expr = parse(text).unwrap_or_else(|e| panic!("{text}: {e}"));
        let again = parse(&expr.to_string()).unwrap_or_else(|e| panic!("reparse {text}: {e}"));
        assert_eq!(expr, again, "{text}: round trip");
    }
    for text in ["{1,2,3}", "{1;2}", "{1,2;3,4}", "{\"a\",TRUE,#N/A,-1.5}"] {
        assert_eq!(parse(text).unwrap().to_string(), text);
    }
    assert_eq!(parse("{ 1 , 2 ; 3 , 4 }").unwrap().to_string(), "{1,2;3,4}");
    assert_eq!(parse("{true,false}").unwrap().to_string(), "{TRUE,FALSE}");
}

#[test]
fn array_constants_refuse_what_excel_refuses() {
    for text in [
        "{}", "{A1}", "{A1:B2}", "{1+2}", "{SUM(1)}", "{(1)}", "{10%}", "{1,,2}", "{1,}",
        "{1,2;3}", "{{1}}", "{1", "{--1}", "{-\"a\"}", "{Name}", "1;2", "}",
    ] {
        assert!(parse(text).is_err(), "{text} parsed: {:?}", parse(text));
    }
}

#[test]
fn an_array_constant_is_bounded() {
    let at_cap = format!(
        "{{{}}}",
        vec!["1"; crate::sheets::formula::parse::MAX_ARRAY_CONSTANT].join(",")
    );
    assert!(parse(&at_cap).is_ok());
    let over = format!(
        "{{{}}}",
        vec!["1"; crate::sheets::formula::parse::MAX_ARRAY_CONSTANT + 1].join(",")
    );
    assert!(parse(&over).is_err(), "one past the cap was accepted");
    let rows = format!(
        "{{{}}}",
        vec!["1"; crate::sheets::formula::parse::MAX_ARRAY_CONSTANT + 1].join(";")
    );
    assert!(
        parse(&rows).is_err(),
        "one past the cap, as rows, was accepted"
    );
}

#[test]
fn the_spill_operator_parses_and_prints() {
    for text in [
        "A1#",
        "$B$2#",
        "SUM(A1#)",
        "Sheet2!B3#",
        "'My Sheet'!B3#",
        "Spill#",
        "COUNTIF(A1#,\">2\")+ROWS(A1#)",
        "@A1#",
    ] {
        let expr = parse(text).unwrap_or_else(|e| panic!("{text}: {e}"));
        assert_eq!(expr.to_string(), text, "round trip");
    }
    assert!(matches!(
        parse("A1#").unwrap(),
        Expr::Function { ref name, ref args } if name == "ANCHORARRAY" && matches!(args[..], [Expr::Reference(_)])
    ));
    assert_eq!(parse("ANCHORARRAY(A1)").unwrap(), parse("A1#").unwrap());
    for text in ["A1:B2#", "1#", "SUM(A1)#", "A1 #", "#", "A1##"] {
        assert!(parse(text).is_err(), "{text} parsed: {:?}", parse(text));
    }
}

#[test]
fn error_literals_are_untouched_by_the_spill_operator() {
    for (text, error) in [
        ("#N/A", "#N/A"),
        ("IF(A1,#REF!)", "#REF!"),
        ("A1#+#SPILL!", "#SPILL!"),
        ("{#N/A,#DIV/0!}", "#N/A"),
    ] {
        let printed = parse(text)
            .unwrap_or_else(|e| panic!("{text}: {e}"))
            .to_string();
        assert_eq!(printed, text);
        assert!(printed.contains(error));
    }
}

#[test]
fn the_implicit_intersection_operator_parses_and_prints() {
    for text in [
        "@A1:A5",
        "@A1",
        "@A:A",
        "@SUM(A1:A5)",
        "@A1:A5+1",
        "-@A1:A5",
        "@Sheet2!A1:A5*2",
        "@(A1:A5+1)",
        "@Table1[Amount]",
        "IF(@A1:A5>0,1,0)",
    ] {
        let expr = parse(text).unwrap_or_else(|e| panic!("{text}: {e}"));
        assert_eq!(expr.to_string(), text, "round trip");
    }
    let Expr::Binary { left, .. } = parse("@A1:A5+1").unwrap() else {
        panic!("@ binds tighter than +")
    };
    assert!(matches!(*left, Expr::Function { ref name, .. } if name == "SINGLE"));
    assert_eq!(parse("SINGLE(A1:A5)").unwrap(), parse("@A1:A5").unwrap());
    assert_eq!(
        parse("Sales[@Amount]").unwrap().to_string(),
        "Sales[@Amount]"
    );
    for text in ["@", "@@A1", "A1@", "@+A1"] {
        assert!(parse(text).is_err(), "{text} parsed: {:?}", parse(text));
    }
}

#[test]
fn three_d_references_parse_and_print() {
    for text in [
        "Sheet1:Sheet3!A1",
        "SUM(Sheet1:Sheet3!A1)",
        "SUM(Jan:Dec!B5:B9)",
        "SUM('Jan 2026:Dec 2026'!B5:B9)",
        "AVERAGE(Sheet1:Sheet3!$A$1:$B$2,1)",
        "SUM('Bob''s:Zed'!A1)",
        "SUM(Sheet1:Sheet3!A:A)",
        "SUM(Sheet1:Sheet3!2:2)",
    ] {
        let expr = parse(text).unwrap_or_else(|e| panic!("{text}: {e}"));
        assert_eq!(expr.to_string(), text, "round trip");
    }
    assert_eq!(
        parse("SUM('Jan:Dec 2026'!A1)").unwrap().to_string(),
        "SUM('Jan:Dec 2026'!A1)"
    );
    assert!(format!("{:?}", parse("Sheet1:Sheet3!A1").unwrap()).starts_with("Reference3d"));
    for text in [
        "Sheet1:Sheet3!A1#",
        "Sheet1:Sheet3!A1:Sheet2!B2",
        "Sheet1:!A1",
        ":Sheet3!A1",
    ] {
        assert!(parse(text).is_err(), "{text} parsed: {:?}", parse(text));
    }
}

#[test]
fn three_d_endpoints_follow_renames_and_deletions() {
    use crate::sheets::formula::{rename_sheet_references, shrink_3d_span};
    let mut e = parse("SUM(Jan:Mar!B5)+Jan!A1").unwrap();
    assert!(rename_sheet_references(&mut e, "jan", "January"));
    assert_eq!(e.to_string(), "SUM(January:Mar!B5)+January!A1");

    let order = ["Jan", "Feb", "Mar", "Apr"];
    let shrunk = |text: &str, gone: &str| {
        let mut e = parse(text).unwrap();
        let changed = shrink_3d_span(&mut e, gone, &order);
        (changed, e.to_string())
    };
    assert_eq!(
        shrunk("SUM(Jan:Mar!B5)", "Jan"),
        (true, "SUM(Feb:Mar!B5)".into())
    );
    assert_eq!(
        shrunk("SUM(Jan:Mar!B5)", "Mar"),
        (true, "SUM(Jan:Feb!B5)".into())
    );
    assert_eq!(
        shrunk("SUM(Mar:Jan!B5)", "Mar"),
        (true, "SUM(Feb:Jan!B5)".into())
    );
    assert_eq!(
        shrunk("SUM(Jan:Mar!B5)", "Feb"),
        (false, "SUM(Jan:Mar!B5)".into())
    );
    assert_eq!(
        shrunk("SUM(Jan:Mar!B5)", "Apr"),
        (false, "SUM(Jan:Mar!B5)".into())
    );
    assert_eq!(
        shrunk("SUM(Jan:Feb!B5)", "Jan"),
        (true, "SUM(Feb!B5)".into())
    );
    assert_eq!(parse("Feb:FEB!B5:C6").unwrap(), parse("Feb!B5:C6").unwrap());
    let mut lone = Expr::Reference3d(Box::new(crate::sheets::formula::Reference3d {
        first: "Feb".into(),
        last: "Feb".into(),
        start: crate::sheets::formula::stored::StoredRef::absolute(
            &crate::sheets::formula::parse_a1("B5").unwrap(),
        ),
        end: None,
    }));
    assert!(shrink_3d_span(&mut lone, "Feb", &order));
    assert_eq!(lone, Expr::Error("#REF!".into()));
}

#[test]
fn the_round_trip_holds_where_fuzzing_found_it_did_not() {
    use crate::sheets::formula::print::print_at;
    use crate::sheets::formula::stored::Origin;
    for text in ["P:'o'!A", "A1:'Sheet 2'!B2", "A1:Sheet2!B2"] {
        assert!(parse(text).is_err(), "{text} parsed: {:?}", parse(text));
    }
    assert!(parse("'My Sheet'!A1:'My Sheet'!B2").is_ok());
    let held_in_b1 = |text: &str| {
        crate::sheets::formula::restore_at(
            &parse(text).unwrap(),
            crate::sheets::formula::stored::ABSOLUTE,
            Origin::at(0, 1),
        )
    };
    assert_eq!(parse("(#N/A)/2").unwrap().to_string(), "#N/A/2");
    assert_eq!(parse("#N/A/2").unwrap(), parse("(#N/A)/2").unwrap());
    assert_eq!(parse("#DIV/0!/#N/A").unwrap().to_string(), "#DIV/0!/#N/A");
    assert_eq!(parse("@(@U)").unwrap().to_string(), "@(@U)");
    for text in ["A1#", "SUM(Jan:Mar!A1)"] {
        let printed = print_at(&held_in_b1(text), Origin::at(0, 0));
        assert!(
            parse(&printed).is_ok(),
            "{text} read from A1 printed {printed:?}"
        );
        assert!(printed.contains("#REF!"), "{printed}");
    }
}

#[test]
fn a_number_past_the_largest_double_is_refused() {
    for text in ["1e400", "{1,1e400}", "-1E999"] {
        assert!(parse(text).is_err(), "{text} parsed: {:?}", parse(text));
    }
    assert!(parse("1e308").is_ok());
}

#[test]
fn an_intersection_as_a_callee_round_trips() {
    for text in [
        "+@SINGLE(F0C.)(C.)(.)",
        "SINGLE(A1)(2)",
        "@SINGLE(A1)(2)",
        "@(@A1)",
        "@LAMBDA(x,x)(1)",
    ] {
        let expr = crate::sheets::formula::parse(text).unwrap_or_else(|e| panic!("{text:?}: {e}"));
        let printed = expr.to_string();
        let again = crate::sheets::formula::parse(&printed)
            .unwrap_or_else(|e| panic!("{text:?} printed {printed:?}, which does not parse: {e}"));
        assert_eq!(
            again, expr,
            "{text:?} printed {printed:?}, which reads back differently"
        );
    }
}

#[test]
fn a_percent_of_an_intersection_keeps_its_brackets() {
    for text in [
        "(@A1)%",
        "SU(@(@p2S)%)",
        "HH+(@(L+ +H) %)%",
        "(@A1)%%",
        "@A1%",
        "-(@A1)%",
        "(@A1)%+1",
        "1+@A1",
        "@A1&B1",
    ] {
        let expr = crate::sheets::formula::parse(text).unwrap_or_else(|e| panic!("{text:?}: {e}"));
        let printed = expr.to_string();
        let again = crate::sheets::formula::parse(&printed)
            .unwrap_or_else(|e| panic!("{text:?} printed {printed:?}, which does not parse: {e}"));
        assert_eq!(
            again, expr,
            "{text:?} printed {printed:?}, which reads back differently"
        );
    }
    assert_eq!(
        crate::sheets::formula::parse("(@A1)%").unwrap().to_string(),
        "(@A1)%"
    );
    assert_eq!(
        crate::sheets::formula::parse("@A1%").unwrap().to_string(),
        "@A1%"
    );
    assert_eq!(
        crate::sheets::formula::parse("(@A1)+1")
            .unwrap()
            .to_string(),
        "@A1+1"
    );
}

#[test]
fn a_spill_as_a_callee_round_trips() {
    for text in [
        "S-ANCHORARRAY(AHORARRA)(Y+M)",
        "ANCHORARRAY(A1)(2)",
        "ANCHORARRAY(nm)(1,2)",
        "A1#",
        "SUM(A1#)",
    ] {
        let expr = crate::sheets::formula::parse(text).unwrap_or_else(|e| panic!("{text:?}: {e}"));
        let printed = expr.to_string();
        let again = crate::sheets::formula::parse(&printed)
            .unwrap_or_else(|e| panic!("{text:?} printed {printed:?}, which does not parse: {e}"));
        assert_eq!(
            again, expr,
            "{text:?} printed {printed:?}, which reads back differently"
        );
    }
    assert_eq!(
        crate::sheets::formula::parse("SUM(A1#)")
            .unwrap()
            .to_string(),
        "SUM(A1#)"
    );
}
