use crate::sheets::formula::parse;
use crate::sheets::formula::stored::Origin;
use crate::sheets::model::{Cell, CellRef, CellValue, Id, Sheet, SheetId, Workbook};

use crate::sheets::eval::{Recalculator, recalculate};

struct Builder {
    wb: Workbook,
    sheet: Sheet,
}

impl Builder {
    fn new() -> Self {
        Self {
            wb: Workbook::new(Id::from_parts(1, 1)),
            sheet: Sheet::new(SheetId(Id::from_parts(2, 1)), "Sheet1"),
        }
    }

    fn number(&mut self, at: (u32, u32), n: f64) -> &mut Self {
        self.sheet
            .cells
            .set(CellRef::new(at.0, at.1), Cell::value(CellValue::Number(n)));
        self
    }

    fn boolean(&mut self, at: (u32, u32), b: bool) -> &mut Self {
        self.sheet
            .cells
            .set(CellRef::new(at.0, at.1), Cell::value(CellValue::Bool(b)));
        self
    }

    fn text(&mut self, at: (u32, u32), s: &str) -> &mut Self {
        let id = self.wb.intern_string(s);
        self.sheet.cells.set(
            CellRef::new(at.0, at.1),
            Cell::value(CellValue::InlineString(id)),
        );
        self
    }

    fn formula(&mut self, at: (u32, u32), text: &str) -> &mut Self {
        let expr = parse(text).unwrap_or_else(|e| panic!("parse {text:?}: {e}"));
        let handle = self.wb.store_formula_at(expr, Origin::at(at.0, at.1));
        let mut cell = Cell::value(CellValue::Empty);
        cell.formula = Some(handle);
        self.sheet.cells.set(CellRef::new(at.0, at.1), cell);
        self
    }

    fn build(mut self) -> Workbook {
        self.wb.sheets.push(self.sheet);
        self.wb
    }
}

fn value_at(wb: &Workbook, row: u32, col: u32) -> CellValue {
    wb.sheets[0]
        .cells
        .get(CellRef::new(row, col))
        .map(|c| c.value.clone())
        .unwrap_or(CellValue::Empty)
}

#[test]
fn arithmetic_and_references() {
    let mut b = Builder::new();
    b.number((0, 0), 10.0)
        .number((1, 0), 5.0)
        .formula((2, 0), "A1+A2")
        .formula((3, 0), "A1*A2")
        .formula((4, 0), "A1/A2")
        .formula((5, 0), "A1-A2*2");
    let mut wb = b.build();
    recalculate(&mut wb);

    assert_eq!(value_at(&wb, 2, 0), CellValue::Number(15.0));
    assert_eq!(value_at(&wb, 3, 0), CellValue::Number(50.0));
    assert_eq!(value_at(&wb, 4, 0), CellValue::Number(2.0));
    assert_eq!(value_at(&wb, 5, 0), CellValue::Number(0.0));
}

#[test]
fn aggregate_functions_over_ranges() {
    let mut b = Builder::new();
    b.number((0, 1), 1.0)
        .number((1, 1), 2.0)
        .number((2, 1), 3.0)
        .formula((3, 1), "SUM(B1:B3)")
        .formula((4, 1), "AVERAGE(B1:B3)")
        .formula((5, 1), "MAX(B1:B3)")
        .formula((6, 1), "MIN(B1:B3)")
        .formula((7, 1), "COUNT(B1:B3)");
    let mut wb = b.build();
    recalculate(&mut wb);

    assert_eq!(value_at(&wb, 3, 1), CellValue::Number(6.0));
    assert_eq!(value_at(&wb, 4, 1), CellValue::Number(2.0));
    assert_eq!(value_at(&wb, 5, 1), CellValue::Number(3.0));
    assert_eq!(value_at(&wb, 6, 1), CellValue::Number(1.0));
    assert_eq!(value_at(&wb, 7, 1), CellValue::Number(3.0));
}

#[test]
fn if_returns_text_branch() {
    let mut b = Builder::new();
    b.number((0, 0), 10.0)
        .formula((0, 1), "IF(A1>0,\"pos\",\"neg\")");
    let mut wb = b.build();
    recalculate(&mut wb);
    let CellValue::InlineString(id) = value_at(&wb, 0, 1) else {
        panic!("expected text result");
    };
    assert_eq!(wb.strings.get(id), Some("pos"));
}

#[test]
fn division_by_zero_is_an_error() {
    use crate::sheets::model::ErrorValue;
    let mut b = Builder::new();
    b.number((0, 0), 10.0).formula((1, 0), "A1/0");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(value_at(&wb, 1, 0), CellValue::Error(ErrorValue::Div0));
}

#[test]
fn transitive_chain_evaluates() {
    let mut b = Builder::new();
    b.number((0, 0), 1.0)
        .formula((1, 0), "A1+1")
        .formula((2, 0), "A2+1")
        .formula((3, 0), "A3*10");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(value_at(&wb, 3, 0), CellValue::Number(30.0));
}

#[test]
fn circular_reference_is_an_error() {
    use crate::sheets::model::ErrorValue;
    let mut b = Builder::new();
    b.formula((0, 0), "A2").formula((1, 0), "A1");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(value_at(&wb, 0, 0), CellValue::Error(ErrorValue::Ref));
}

fn text_at(wb: &Workbook, row: u32, col: u32) -> String {
    match value_at(wb, row, col) {
        CellValue::InlineString(id) | CellValue::SharedString(id) => {
            wb.strings.get(id).unwrap_or_default().to_owned()
        }
        other => panic!("expected text at ({row},{col}), got {other:?}"),
    }
}

fn number_at(wb: &Workbook, row: u32, col: u32) -> f64 {
    match value_at(wb, row, col) {
        CellValue::Number(n) => n,
        other => panic!("expected number at ({row},{col}), got {other:?}"),
    }
}

fn bool_at(wb: &Workbook, row: u32, col: u32) -> bool {
    match value_at(wb, row, col) {
        CellValue::Bool(b) => b,
        other => panic!("expected bool at ({row},{col}), got {other:?}"),
    }
}

#[test]
fn iferror_wraps_div0() {
    use crate::sheets::model::ErrorValue;
    let mut b = Builder::new();
    b.number((0, 0), 10.0)
        .formula((1, 0), "IFERROR(A1/0,-1)")
        .formula((2, 0), "IFERROR(A1/2,-1)");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(value_at(&wb, 1, 0), CellValue::Number(-1.0));
    assert_eq!(value_at(&wb, 2, 0), CellValue::Number(5.0));
    let mut b2 = Builder::new();
    b2.formula((0, 0), "1/0");
    let mut wb2 = b2.build();
    recalculate(&mut wb2);
    assert_eq!(value_at(&wb2, 0, 0), CellValue::Error(ErrorValue::Div0));
}

#[test]
fn logical_and_or_not() {
    let mut b = Builder::new();
    b.number((0, 0), 1.0)
        .number((1, 0), 0.0)
        .formula((0, 1), "AND(A1>0,A2>0)")
        .formula((1, 1), "OR(A1>0,A2>0)")
        .formula((2, 1), "NOT(A2>0)")
        .formula((3, 1), "AND(A1>0,A1<10)");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert!(!bool_at(&wb, 0, 1));
    assert!(bool_at(&wb, 1, 1));
    assert!(bool_at(&wb, 2, 1));
    assert!(bool_at(&wb, 3, 1));
    let mut b2 = Builder::new();
    b2.formula((0, 0), "NOT(\"x\")");
    let mut wb2 = b2.build();
    recalculate(&mut wb2);
    use crate::sheets::model::ErrorValue;
    assert_eq!(value_at(&wb2, 0, 0), CellValue::Error(ErrorValue::Value));
}

#[test]
fn countif_with_comparison() {
    let mut b = Builder::new();
    b.number((0, 0), 1.0)
        .number((1, 0), 5.0)
        .number((2, 0), 8.0)
        .number((3, 0), 5.0)
        .formula((0, 1), "COUNTIF(A1:A4,\">4\")")
        .formula((1, 1), "COUNTIF(A1:A4,5)")
        .formula((2, 1), "COUNTIF(A1:A4,\"<>5\")");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(number_at(&wb, 0, 1), 3.0);
    assert_eq!(number_at(&wb, 1, 1), 2.0);
    assert_eq!(number_at(&wb, 2, 1), 2.0);
}

#[test]
fn non_finite_arithmetic_is_num_error() {
    use crate::sheets::model::ErrorValue;
    let mut b = Builder::new();
    b.formula((0, 0), "1E308*10")
        .formula((1, 0), "10^400")
        .formula((2, 0), "1E308+1E308");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(value_at(&wb, 0, 0), CellValue::Error(ErrorValue::Num));
    assert_eq!(value_at(&wb, 1, 0), CellValue::Error(ErrorValue::Num));
    assert_eq!(value_at(&wb, 2, 0), CellValue::Error(ErrorValue::Num));
}

#[test]
fn countif_sumif_wildcards() {
    let mut b = Builder::new();
    b.text((0, 0), "Apple")
        .text((1, 0), "Apricot")
        .text((2, 0), "Banana")
        .text((3, 0), "apple pie")
        .text((4, 0), "*star")
        .number((0, 1), 1.0)
        .number((1, 1), 2.0)
        .number((2, 1), 4.0)
        .number((3, 1), 8.0)
        .number((4, 1), 16.0)
        .formula((0, 2), "COUNTIF(A1:A5,\"A*\")")
        .formula((1, 2), "COUNTIF(A1:A5,\"*e\")")
        .formula((2, 2), "COUNTIF(A1:A5,\"?pple\")")
        .formula((3, 2), "COUNTIF(A1:A5,\"<>A*\")")
        .formula((4, 2), "COUNTIF(A1:A5,\"~*star\")")
        .formula((5, 2), "SUMIF(A1:A5,\"A*\",B1:B5)");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(number_at(&wb, 0, 2), 3.0);
    assert_eq!(number_at(&wb, 1, 2), 2.0);
    assert_eq!(number_at(&wb, 2, 2), 1.0);
    assert_eq!(number_at(&wb, 3, 2), 2.0);
    assert_eq!(number_at(&wb, 4, 2), 1.0);
    assert_eq!(number_at(&wb, 5, 2), 11.0);
}

#[test]
fn sumif_and_averageif() {
    use crate::sheets::model::ErrorValue;
    let mut b = Builder::new();
    b.number((0, 0), 1.0)
        .number((1, 0), 5.0)
        .number((2, 0), 8.0)
        .number((0, 1), 10.0)
        .number((1, 1), 20.0)
        .number((2, 1), 30.0)
        .formula((0, 2), "SUMIF(A1:A3,\">4\")")
        .formula((1, 2), "SUMIF(A1:A3,\">4\",B1:B3)")
        .formula((2, 2), "AVERAGEIF(A1:A3,\">4\")")
        .formula((3, 2), "AVERAGEIF(A1:A3,\">100\")");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(number_at(&wb, 0, 2), 13.0);
    assert_eq!(number_at(&wb, 1, 2), 50.0);
    assert_eq!(number_at(&wb, 2, 2), 6.5);
    assert_eq!(value_at(&wb, 3, 2), CellValue::Error(ErrorValue::Div0));
}

#[test]
fn counta_counts_nonempty() {
    let mut b = Builder::new();
    b.number((0, 0), 1.0)
        .number((2, 0), 3.0)
        .formula((0, 1), "COUNTA(A1:A3)");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(number_at(&wb, 0, 1), 2.0);
}

#[test]
fn concat_and_len() {
    let mut b = Builder::new();
    b.formula((0, 0), "CONCATENATE(\"foo\",\"bar\")")
        .formula((1, 0), "CONCAT(\"a\",1,\"b\")")
        .formula((2, 0), "LEN(\"hello\")");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(text_at(&wb, 0, 0), "foobar");
    assert_eq!(text_at(&wb, 1, 0), "a1b");
    assert_eq!(number_at(&wb, 2, 0), 5.0);
}

#[test]
fn left_right_mid_bounds() {
    use crate::sheets::model::ErrorValue;
    let mut b = Builder::new();
    b.formula((0, 0), "LEFT(\"hello\",3)")
        .formula((1, 0), "LEFT(\"hi\",10)")
        .formula((2, 0), "RIGHT(\"hello\",2)")
        .formula((3, 0), "MID(\"hello\",2,3)")
        .formula((4, 0), "MID(\"hello\",10,3)")
        .formula((5, 0), "MID(\"hello\",0,3)");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(text_at(&wb, 0, 0), "hel");
    assert_eq!(text_at(&wb, 1, 0), "hi");
    assert_eq!(text_at(&wb, 2, 0), "lo");
    assert_eq!(text_at(&wb, 3, 0), "ell");
    assert_eq!(text_at(&wb, 4, 0), "");
    assert_eq!(value_at(&wb, 5, 0), CellValue::Error(ErrorValue::Value));
}

#[test]
fn upper_lower_trim() {
    let mut b = Builder::new();
    b.formula((0, 0), "UPPER(\"aBc\")")
        .formula((1, 0), "LOWER(\"aBc\")")
        .formula((2, 0), "TRIM(\"  a   b  \")");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(text_at(&wb, 0, 0), "ABC");
    assert_eq!(text_at(&wb, 1, 0), "abc");
    assert_eq!(text_at(&wb, 2, 0), "a b");
}

#[test]
fn math_int_mod_power_sqrt() {
    use crate::sheets::model::ErrorValue;
    let mut b = Builder::new();
    b.formula((0, 0), "INT(3.9)")
        .formula((1, 0), "INT(-1.5)")
        .formula((2, 0), "MOD(7,3)")
        .formula((3, 0), "MOD(-7,3)")
        .formula((4, 0), "POWER(2,10)")
        .formula((5, 0), "SQRT(16)")
        .formula((6, 0), "SQRT(-1)")
        .formula((7, 0), "MOD(5,0)");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(number_at(&wb, 0, 0), 3.0);
    assert_eq!(number_at(&wb, 1, 0), -2.0);
    assert_eq!(number_at(&wb, 2, 0), 1.0);
    assert_eq!(number_at(&wb, 3, 0), 2.0);
    assert_eq!(number_at(&wb, 4, 0), 1024.0);
    assert_eq!(number_at(&wb, 5, 0), 4.0);
    assert_eq!(value_at(&wb, 6, 0), CellValue::Error(ErrorValue::Num));
    assert_eq!(value_at(&wb, 7, 0), CellValue::Error(ErrorValue::Div0));
}

fn lookup_table(b: &mut Builder) {
    b.number((0, 0), 1.0)
        .formula((0, 1), "\"a\"")
        .number((1, 0), 2.0)
        .formula((1, 1), "\"b\"")
        .number((2, 0), 3.0)
        .formula((2, 1), "\"c\"");
}

#[test]
fn vlookup_exact_and_approximate() {
    use crate::sheets::model::ErrorValue;
    let mut b = Builder::new();
    lookup_table(&mut b);
    b.formula((0, 3), "VLOOKUP(2,A1:B3,2,FALSE)")
        .formula((1, 3), "VLOOKUP(2.5,A1:B3,2,TRUE)")
        .formula((2, 3), "VLOOKUP(0,A1:B3,2,FALSE)");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(text_at(&wb, 0, 3), "b");
    assert_eq!(text_at(&wb, 1, 3), "b");
    assert_eq!(value_at(&wb, 2, 3), CellValue::Error(ErrorValue::Na));
}

#[test]
fn hlookup_exact() {
    let mut b = Builder::new();
    b.number((0, 0), 1.0)
        .number((0, 1), 2.0)
        .number((0, 2), 3.0)
        .formula((1, 0), "\"x\"")
        .formula((1, 1), "\"y\"")
        .formula((1, 2), "\"z\"")
        .formula((2, 0), "HLOOKUP(2,A1:C2,2,FALSE)");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(text_at(&wb, 2, 0), "y");
}

#[test]
fn index_row_col_and_out_of_bounds() {
    use crate::sheets::model::ErrorValue;
    let mut b = Builder::new();
    lookup_table(&mut b);
    b.formula((0, 3), "INDEX(A1:B3,2,2)")
        .formula((1, 3), "INDEX(A1:A3,3)")
        .formula((2, 3), "INDEX(A1:B3,9,1)");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(text_at(&wb, 0, 3), "b");
    assert_eq!(number_at(&wb, 1, 3), 3.0);
    assert_eq!(value_at(&wb, 2, 3), CellValue::Error(ErrorValue::Ref));
}

#[test]
fn match_types() {
    use crate::sheets::model::ErrorValue;
    let mut b = Builder::new();
    lookup_table(&mut b);
    b.formula((0, 3), "MATCH(3,A1:A3,0)")
        .formula((1, 3), "MATCH(2.5,A1:A3,1)")
        .formula((2, 3), "MATCH(9,A1:A3,0)");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(number_at(&wb, 0, 3), 3.0);
    assert_eq!(number_at(&wb, 1, 3), 2.0);
    assert_eq!(value_at(&wb, 2, 3), CellValue::Error(ErrorValue::Na));
}

#[test]
fn choose_selects_argument() {
    use crate::sheets::model::ErrorValue;
    let mut b = Builder::new();
    b.formula((0, 0), "CHOOSE(2,\"x\",\"y\",\"z\")")
        .formula((1, 0), "CHOOSE(5,\"x\",\"y\")");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(text_at(&wb, 0, 0), "y");
    assert_eq!(value_at(&wb, 1, 0), CellValue::Error(ErrorValue::Value));
}

#[test]
fn product_and_rounding_directions() {
    let mut b = Builder::new();
    b.number((0, 0), 2.0)
        .number((1, 0), 3.0)
        .number((2, 0), 4.0)
        .formula((0, 1), "PRODUCT(A1:A3)")
        .formula((1, 1), "ROUNDUP(3.14159,2)")
        .formula((2, 1), "ROUNDDOWN(3.19,1)")
        .formula((3, 1), "TRUNC(-3.99)");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(number_at(&wb, 0, 1), 24.0);
    assert_eq!(number_at(&wb, 1, 1), 3.15);
    assert_eq!(number_at(&wb, 2, 1), 3.1);
    assert_eq!(number_at(&wb, 3, 1), -3.0);
}

#[test]
fn ceiling_floor_and_sign() {
    use crate::sheets::model::ErrorValue;
    let mut b = Builder::new();
    b.formula((0, 0), "CEILING(2.1,0.5)")
        .formula((1, 0), "FLOOR(2.6,0.5)")
        .formula((2, 0), "SIGN(-5)")
        .formula((3, 0), "SIGN(0)")
        .formula((4, 0), "CEILING(-2.5,1)");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(number_at(&wb, 0, 0), 2.5);
    assert_eq!(number_at(&wb, 1, 0), 2.5);
    assert_eq!(number_at(&wb, 2, 0), -1.0);
    assert_eq!(number_at(&wb, 3, 0), 0.0);
    assert_eq!(value_at(&wb, 4, 0), CellValue::Error(ErrorValue::Num));
}

#[test]
fn substitute_and_replace() {
    let mut b = Builder::new();
    b.formula((0, 0), "SUBSTITUTE(\"a-b-c\",\"-\",\"+\")")
        .formula((1, 0), "SUBSTITUTE(\"a-b-c\",\"-\",\"+\",2)")
        .formula((2, 0), "REPLACE(\"abcdef\",2,3,\"XY\")");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(text_at(&wb, 0, 0), "a+b+c");
    assert_eq!(text_at(&wb, 1, 0), "a-b+c");
    assert_eq!(text_at(&wb, 2, 0), "aXYef");
}

#[test]
fn find_search_case_and_range() {
    use crate::sheets::model::ErrorValue;
    let mut b = Builder::new();
    b.formula((0, 0), "SEARCH(\"B\",\"aBc\")")
        .formula((1, 0), "FIND(\"b\",\"aBc\")")
        .formula((2, 0), "FIND(\"x\",\"abc\",5)");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(number_at(&wb, 0, 0), 2.0);
    assert_eq!(value_at(&wb, 1, 0), CellValue::Error(ErrorValue::Value));
    assert_eq!(value_at(&wb, 2, 0), CellValue::Error(ErrorValue::Value));
}

#[test]
fn value_proper_rept_exact() {
    use crate::sheets::model::ErrorValue;
    let mut b = Builder::new();
    b.formula((0, 0), "VALUE(\"123.5\")")
        .formula((1, 0), "VALUE(\"abc\")")
        .formula((2, 0), "PROPER(\"hello WORLD\")")
        .formula((3, 0), "REPT(\"ab\",3)")
        .formula((4, 0), "REPT(\"a\",-1)")
        .formula((5, 0), "EXACT(\"abc\",\"abc\")")
        .formula((6, 0), "EXACT(\"abc\",\"Abc\")");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(number_at(&wb, 0, 0), 123.5);
    assert_eq!(value_at(&wb, 1, 0), CellValue::Error(ErrorValue::Value));
    assert_eq!(text_at(&wb, 2, 0), "Hello World");
    assert_eq!(text_at(&wb, 3, 0), "ababab");
    assert_eq!(value_at(&wb, 4, 0), CellValue::Error(ErrorValue::Value));
    assert!(bool_at(&wb, 5, 0));
    assert!(!bool_at(&wb, 6, 0));
}

#[test]
fn date_year_month_day_round_trip() {
    let mut b = Builder::new();
    b.formula((0, 0), "YEAR(DATE(2024,3,15))")
        .formula((1, 0), "MONTH(DATE(2024,3,15))")
        .formula((2, 0), "DAY(DATE(2024,3,15))")
        .formula((3, 0), "YEAR(DATE(2008,14,2))")
        .formula((4, 0), "MONTH(DATE(2008,14,2))");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(number_at(&wb, 0, 0), 2024.0);
    assert_eq!(number_at(&wb, 1, 0), 3.0);
    assert_eq!(number_at(&wb, 2, 0), 15.0);
    assert_eq!(number_at(&wb, 3, 0), 2009.0);
    assert_eq!(number_at(&wb, 4, 0), 2.0);
}

#[test]
fn weekday_edate_eomonth() {
    let mut b = Builder::new();
    b.formula((0, 0), "WEEKDAY(DATE(2024,3,15))")
        .formula((1, 0), "WEEKDAY(DATE(2024,3,15),2)")
        .formula((2, 0), "DAY(EDATE(DATE(2024,1,31),1))")
        .formula((3, 0), "MONTH(EDATE(DATE(2024,1,31),1))")
        .formula((4, 0), "DAY(EOMONTH(DATE(2024,2,10),0))");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(number_at(&wb, 0, 0), 6.0);
    assert_eq!(number_at(&wb, 1, 0), 5.0);
    assert_eq!(number_at(&wb, 2, 0), 29.0);
    assert_eq!(number_at(&wb, 3, 0), 2.0);
    assert_eq!(number_at(&wb, 4, 0), 29.0);
}

#[test]
fn recalc_is_deterministic() {
    let mut b = Builder::new();
    b.number((0, 0), 3.0)
        .formula((1, 0), "SUM(A1:A1)*ROUND(2.5,0)");
    let mut wb = b.build();
    recalculate(&mut wb);
    let first = value_at(&wb, 1, 0);
    recalculate(&mut wb);
    let second = value_at(&wb, 1, 0);
    assert_eq!(first, second);
}

use crate::sheets::eval::recalculate_incremental;

fn assert_same_values(a: &Workbook, b: &Workbook) {
    for s in 0..a.sheets.len().max(b.sheets.len()) {
        let mut seen = std::collections::HashSet::new();
        for wb in [a, b] {
            if let Some(sheet) = wb.sheets.get(s) {
                for (at, _) in sheet.cells.iter() {
                    seen.insert((at.row, at.col));
                }
            }
        }
        for (row, col) in seen {
            let va = value_norm(a, s, row, col);
            let vb = value_norm(b, s, row, col);
            assert_eq!(
                va, vb,
                "cell ({s},{row},{col}) diverged: incr={va:?} full={vb:?}"
            );
        }
    }
}

fn value_norm(wb: &Workbook, sheet: usize, row: u32, col: u32) -> String {
    let v = wb
        .sheets
        .get(sheet)
        .and_then(|s| s.cells.get(CellRef::new(row, col)))
        .map(|c| c.value.clone())
        .unwrap_or(CellValue::Empty);
    match v {
        CellValue::InlineString(id) | CellValue::SharedString(id) => {
            format!("T:{}", wb.strings.get(id).unwrap_or_default())
        }
        other => format!("{other:?}"),
    }
}

fn set_number(wb: &mut Workbook, row: u32, col: u32, n: f64) -> (usize, CellRef) {
    let at = CellRef::new(row, col);
    let mut cell = wb.sheets[0]
        .cells
        .get(at)
        .cloned()
        .unwrap_or(Cell::value(CellValue::Empty));
    cell.value = CellValue::Number(n);
    cell.formula = None;
    wb.sheets[0].cells.set(at, cell);
    (0, at)
}

#[test]
fn incremental_matches_full_recalc() {
    let build = || {
        let mut b = Builder::new();
        b.number((0, 0), 1.0)
            .number((1, 0), 2.0)
            .number((2, 0), 3.0)
            .formula((3, 0), "SUM(A1:A3)")
            .formula((4, 0), "A4*2")
            .formula((5, 0), "A5+A1")
            .number((0, 2), 100.0)
            .formula((1, 2), "C1+1")
            .formula((0, 3), "IF(A2>1,\"big\",\"small\")");
        let mut wb = b.build();
        recalculate(&mut wb);
        wb
    };

    let mut incr = build();
    let changed = set_number(&mut incr, 1, 0, 10.0);
    recalculate_incremental(&mut incr, &[changed]);

    let mut full = build();
    set_number(&mut full, 1, 0, 10.0);
    recalculate(&mut full);

    assert_same_values(&incr, &full);
    assert_eq!(number_at(&incr, 3, 0), 14.0);
    assert_eq!(number_at(&incr, 4, 0), 28.0);
    assert_eq!(number_at(&incr, 5, 0), 29.0);
    assert_eq!(number_at(&incr, 1, 2), 101.0);
}

#[test]
fn incremental_matches_full_under_random_edits() {
    let build = || {
        let mut b = Builder::new();
        b.number((0, 0), 1.0)
            .number((0, 1), 2.0)
            .number((0, 2), 3.0);
        for r in 1..8u32 {
            b.formula((r, 0), &format!("A{r}+B{r}"));
            b.formula((r, 1), &format!("B{r}+C{r}"));
            b.formula((r, 2), &format!("SUM(A{}:C{})", r, r));
        }
        let mut wb = b.build();
        recalculate(&mut wb);
        wb
    };

    let mut incr = build();
    let mut full = build();
    let mut state: u64 = 0x1234_5678;
    let mut next = || {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (state >> 33) as u32
    };
    for _ in 0..40 {
        let col = next() % 3;
        let n = (next() % 20) as f64 - 5.0;
        let changed = set_number(&mut incr, 0, col, n);
        recalculate_incremental(&mut incr, &[changed]);
        set_number(&mut full, 0, col, n);
        recalculate(&mut full);
        assert_same_values(&incr, &full);
    }
}

fn set_formula(wb: &mut Workbook, row: u32, col: u32, formula: &str) -> (usize, CellRef) {
    let at = CellRef::new(row, col);
    let handle = wb.store_formula_at(parse(formula).unwrap(), Origin::at(row, col));
    let mut cell = wb.sheets[0]
        .cells
        .get(at)
        .cloned()
        .unwrap_or(Cell::value(CellValue::Empty));
    cell.formula = Some(handle);
    wb.sheets[0].cells.set(at, cell);
    (0, at)
}

#[test]
fn a_kept_graph_matches_full_recalc_under_random_edits() {
    let build = || {
        let mut b = Builder::new();
        b.number((0, 0), 1.0)
            .number((0, 1), 2.0)
            .number((0, 2), 3.0);
        for r in 1..8u32 {
            b.formula((r, 0), &format!("A{r}+B{r}"));
            b.formula((r, 1), &format!("B{r}+C{r}"));
            b.formula((r, 2), &format!("SUM(A{}:C{})", r, r));
        }
        let mut wb = b.build();
        recalculate(&mut wb);
        wb
    };

    let mut kept = build();
    let mut full = build();
    let mut recalc = Recalculator::new();
    let mut state: u64 = 0x9e37_79b9;
    let mut next = || {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (state >> 33) as u32
    };

    for _ in 0..80 {
        let row = 1 + next() % 7;
        let col = next() % 3;
        let changed = match next() % 3 {
            0 => {
                let src = 1 + next() % 7;
                let f = match next() % 3 {
                    0 => format!("A{src}*2"),
                    1 => format!("SUM(A{src}:C{src})"),
                    _ => format!("B{src}+C{src}+1"),
                };
                let k = set_formula(&mut kept, row, col, &f);
                set_formula(&mut full, row, col, &f);
                k
            }
            _ => {
                let n = f64::from(next() % 20) - 5.0;
                let k = set_number(&mut kept, 0, col, n);
                set_number(&mut full, 0, col, n);
                k
            }
        };
        recalc.recalculate(&mut kept, &[changed]);
        recalculate(&mut full);
        assert_same_values(&kept, &full);
    }
}

#[test]
fn a_recalculator_recovers_after_invalidation() {
    let mut b = Builder::new();
    b.number((0, 0), 2.0);
    b.formula((1, 0), "A1*10");
    let mut wb = b.build();
    recalculate(&mut wb);

    let mut recalc = Recalculator::new();
    let changed = set_number(&mut wb, 0, 0, 3.0);
    recalc.recalculate(&mut wb, &[changed]);
    assert_eq!(
        wb.sheets[0].cells.get(CellRef::new(1, 0)).unwrap().value,
        CellValue::Number(30.0)
    );

    recalc.invalidate();
    let changed = set_number(&mut wb, 0, 0, 4.0);
    recalc.recalculate(&mut wb, &[changed]);
    assert_eq!(
        wb.sheets[0].cells.get(CellRef::new(1, 0)).unwrap().value,
        CellValue::Number(40.0),
        "a rebuilt graph answers as well as the one it replaced"
    );
}

#[test]
fn incremental_tracks_case_insensitive_cross_sheet_ref() {
    use crate::sheets::formula::parse;
    let mut wb = Workbook::new(Id::from_parts(1, 1));
    let mut s1 = Sheet::new(SheetId(Id::from_parts(2, 1)), "Sheet1");
    s1.cells
        .set(CellRef::new(0, 0), Cell::value(CellValue::Number(7.0)));
    let mut s2 = Sheet::new(SheetId(Id::from_parts(2, 2)), "Sheet2");
    let handle = wb.store_formula(parse("sheet1!A1*2").unwrap());
    let mut c = Cell::value(CellValue::Empty);
    c.formula = Some(handle);
    s2.cells.set(CellRef::new(0, 0), c);
    wb.sheets.push(s1);
    wb.sheets.push(s2);
    recalculate(&mut wb);
    assert_eq!(
        wb.sheets[1].cells.get(CellRef::new(0, 0)).unwrap().value,
        CellValue::Number(14.0)
    );

    let at = CellRef::new(0, 0);
    let mut cell = wb.sheets[0].cells.get(at).cloned().unwrap();
    cell.value = CellValue::Number(10.0);
    wb.sheets[0].cells.set(at, cell);
    recalculate_incremental(&mut wb, &[(0, at)]);
    assert_eq!(
        wb.sheets[1].cells.get(CellRef::new(0, 0)).unwrap().value,
        CellValue::Number(20.0),
        "cross-sheet dependent stayed stale — graph missed the case-insensitive ref"
    );
}

#[test]
fn every_cataloged_function_dispatches() {
    use crate::sheets::model::ErrorValue;
    for (name, _) in crate::sheets::eval::FUNCTIONS {
        let mut b = Builder::new();
        b.formula((0, 0), &format!("{name}()"));
        let mut wb = b.build();
        recalculate(&mut wb);
        assert_ne!(
            value_at(&wb, 0, 0),
            CellValue::Error(ErrorValue::Name),
            "catalog function {name} has no dispatch arm"
        );
    }
}

#[test]
fn every_dotted_function_is_written_with_the_xlfn_prefix() {
    const PREDATES_THE_PREFIX: &[&str] = &[
        "ECMA.CEILING",
        "ERROR.TYPE",
        "ISO.CEILING",
        "NETWORKDAYS.INTL",
        "WORKDAY.INTL",
    ];

    let mut unsaveable: Vec<&str> = crate::sheets::eval::FUNCTIONS
        .iter()
        .map(|(n, _)| *n)
        .filter(|n| n.contains('.'))
        .filter(|n| !PREDATES_THE_PREFIX.contains(n))
        .filter(|n| !crate::sheets::formula::is_future_function(n))
        .collect();
    unsaveable.sort_unstable();
    assert!(
        unsaveable.is_empty(),
        "these evaluate but cannot be saved — add them to FUTURE_FUNCTIONS: {unsaveable:?}"
    );
}

#[test]
fn catalog_is_sorted_and_unique() {
    let names: Vec<&str> = crate::sheets::eval::FUNCTIONS
        .iter()
        .map(|(n, _)| *n)
        .collect();
    for w in names.windows(2) {
        assert!(w[0] < w[1], "catalog not sorted/unique at {:?}", w);
    }
}

#[test]
fn m6_2_math_logic_and_aggregates() {
    let mut b = Builder::new();
    for (i, v) in [10.0, 20.0, 30.0, 40.0, 50.0].iter().enumerate() {
        b.number((i as u32, 0), *v);
    }
    b.number((0, 1), 2.0)
        .number((1, 1), 3.0)
        .number((2, 1), 4.0);
    b.formula((0, 3), "SUMIFS(A1:A5,A1:A5,\">25\")");
    b.formula((1, 3), "COUNTIFS(A1:A5,\">25\")");
    b.formula((2, 3), "AVERAGEIFS(A1:A5,A1:A5,\">25\")");
    b.formula((3, 3), "MEDIAN(A1:A5)");
    b.formula((4, 3), "LARGE(A1:A5,2)");
    b.formula((5, 3), "SMALL(A1:A5,2)");
    b.formula((6, 3), "RANK(30,A1:A5)");
    b.formula((7, 3), "STDEVP(A1:A5)");
    b.formula((8, 3), "SUMPRODUCT(A1:A3,B1:B3)");
    b.formula((9, 3), "IFS(A1>100,1,A1>5,2)");
    b.formula((10, 3), "SWITCH(A1,10,100,999)");
    b.formula((11, 3), "IFNA(NA(),7)");
    b.formula((12, 3), "ROWS(A1:A5)");
    b.formula((13, 3), "COLUMNS(A1:B3)");
    let mut wb = b.build();
    recalculate(&mut wb);
    let num = |r| match value_at(&wb, r, 3) {
        CellValue::Number(n) => n,
        v => panic!("row {r}: {v:?}"),
    };
    assert_eq!(num(0), 120.0);
    assert_eq!(num(1), 3.0);
    assert_eq!(num(2), 40.0);
    assert_eq!(num(3), 30.0);
    assert_eq!(num(4), 40.0);
    assert_eq!(num(5), 20.0);
    assert_eq!(num(6), 3.0);
    assert!((num(7) - 200f64.sqrt()).abs() < 1e-9);
    assert_eq!(num(8), 200.0);
    assert_eq!(num(9), 2.0);
    assert_eq!(num(10), 100.0);
    assert_eq!(num(11), 7.0);
    assert_eq!(num(12), 5.0);
    assert_eq!(num(13), 2.0);
}

#[test]
fn m6_2_is_family_and_textjoin() {
    let mut b = Builder::new();
    b.number((0, 0), 5.0);
    b.formula((0, 1), "ISNUMBER(A1)");
    b.formula((1, 1), "ISBLANK(Z9)");
    b.formula((2, 1), "ISEVEN(A1)");
    b.formula((3, 1), "ISODD(A1)");
    b.formula((4, 1), "ISNA(NA())");
    b.formula((5, 1), "ISERROR(1/0)");
    b.formula((6, 1), "ISTEXT(A1)");
    b.formula((0, 2), "TEXTJOIN(\"-\",TRUE,\"a\",\"\",\"b\")");
    let mut wb = b.build();
    recalculate(&mut wb);
    let boo = |r| match value_at(&wb, r, 1) {
        CellValue::Bool(x) => x,
        v => panic!("row {r}: {v:?}"),
    };
    assert!(boo(0) && boo(1) && boo(3) && boo(4) && boo(5));
    assert!(!boo(2) && !boo(6));
    assert_eq!(text_at(&wb, 0, 2), "a-b");
}

#[test]
fn row_and_column_functions() {
    let mut b = Builder::new();
    b.formula((4, 2), "ROW()");
    b.formula((4, 3), "COLUMN()");
    b.formula((0, 0), "ROW(B10)");
    b.formula((1, 0), "COLUMN(B10)");
    b.formula((2, 0), "ROW(D2:D9)");
    b.formula((5, 0), "C5+100");
    let mut wb = b.build();
    recalculate(&mut wb);
    let num = |r, c| match value_at(&wb, r, c) {
        CellValue::Number(n) => n,
        v => panic!("({r},{c}): {v:?}"),
    };
    assert_eq!(num(4, 2), 5.0);
    assert_eq!(num(4, 3), 4.0);
    assert_eq!(num(0, 0), 10.0);
    assert_eq!(num(1, 0), 2.0);
    assert_eq!(num(2, 0), 2.0);
    assert_eq!(num(5, 0), 105.0);
}

#[test]
fn text_function_formats_via_the_display_engine() {
    let mut b = Builder::new();
    b.number((0, 0), 1234.5);
    b.number((1, 0), 0.25);
    b.number((2, 0), -42.0);
    b.formula((0, 1), "TEXT(A1,\"#,##0.00\")");
    b.formula((1, 1), "TEXT(A2,\"0%\")");
    b.formula((2, 1), "TEXT(A3,\"$#,##0.00;[Red]($#,##0.00)\")");
    b.formula((3, 1), "TEXT(5,\"0.000\")");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(text_at(&wb, 0, 1), "1,234.50");
    assert_eq!(text_at(&wb, 1, 1), "25%");
    assert_eq!(text_at(&wb, 2, 1), "($42.00)");
    assert_eq!(text_at(&wb, 3, 1), "5.000");
}

#[test]
fn text_function_lays_out_fractions() {
    let mut b = Builder::new();
    b.formula((0, 0), "TEXT(0.5,\"# ?/?\")");
    b.formula((1, 0), "TEXT(1.75,\"# ?/?\")");
    b.formula((2, 0), "TEXT(1.5,\"?/?\")");
    b.formula((3, 0), "TEXT(0.25,\"# ?/8\")");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(text_at(&wb, 0, 0), "1/2");
    assert_eq!(text_at(&wb, 1, 0), "1 3/4");
    assert_eq!(text_at(&wb, 2, 0), "3/2");
    assert_eq!(text_at(&wb, 3, 0), "2/8");
}

fn eval1(text: &str) -> CellValue {
    let mut b = Builder::new();
    b.formula((0, 0), text);
    let mut wb = b.build();
    recalculate(&mut wb);
    value_at(&wb, 0, 0)
}

fn num(text: &str) -> f64 {
    match eval1(text) {
        CellValue::Number(n) => n,
        other => panic!("{text} gave {other:?}, expected a number"),
    }
}

fn err(text: &str) -> crate::sheets::model::ErrorValue {
    match eval1(text) {
        CellValue::Error(e) => e,
        other => panic!("{text} gave {other:?}, expected an error"),
    }
}

#[test]
fn trigonometry_matches_the_spec() {
    use std::f64::consts::PI;
    assert!((num("SIN(PI()/2)") - 1.0).abs() < 1e-12);
    assert!((num("COS(0)") - 1.0).abs() < 1e-12);
    assert!((num("DEGREES(PI())") - 180.0).abs() < 1e-12);
    assert!((num("RADIANS(180)") - PI).abs() < 1e-12);
    assert!((num("ACOS(1)")).abs() < 1e-12);
    assert!((num("SINH(0)")).abs() < 1e-12);
    assert!((num("SEC(0)") - 1.0).abs() < 1e-12);
    assert!((num("CSC(PI()/2)") - 1.0).abs() < 1e-12);
    assert!((num("COT(PI()/4)") - 1.0).abs() < 1e-9);
}

#[test]
fn atan2_takes_x_before_y() {
    use crate::sheets::model::ErrorValue;
    use std::f64::consts::PI;
    assert!((num("ATAN2(1,0)")).abs() < 1e-12);
    assert!((num("ATAN2(0,1)") - PI / 2.0).abs() < 1e-12);
    assert!((num("ATAN2(1,1)") - PI / 4.0).abs() < 1e-12);
    assert_eq!(err("ATAN2(0,0)"), ErrorValue::Div0);
}

#[test]
fn domain_errors_are_num_not_nan() {
    use crate::sheets::model::ErrorValue;
    for f in [
        "ASIN(2)",
        "ACOS(-2)",
        "LN(-1)",
        "LOG10(0)",
        "ACOSH(0.5)",
        "ATANH(1)",
    ] {
        assert_eq!(err(f), ErrorValue::Num, "{f}");
    }
    assert_eq!(err("CSC(0)"), ErrorValue::Div0);
    assert_eq!(err("COT(0)"), ErrorValue::Div0);
}

#[test]
fn rounding_helpers_round_away_from_zero() {
    assert_eq!(num("EVEN(1.5)"), 2.0);
    assert_eq!(num("EVEN(3)"), 4.0);
    assert_eq!(num("EVEN(-1.5)"), -2.0);
    assert_eq!(num("EVEN(0)"), 0.0, "EVEN(0) is 0, not 2");
    assert_eq!(num("ODD(1.5)"), 3.0);
    assert_eq!(num("ODD(2)"), 3.0);
    assert_eq!(num("ODD(-2)"), -3.0);
    assert_eq!(num("ODD(0)"), 1.0, "ODD(0) is 1, not -1 or 0");
    assert_eq!(num("MROUND(10,3)"), 9.0);
    assert_eq!(num("MROUND(-10,-3)"), -9.0);
    assert_eq!(num("QUOTIENT(9,2)"), 4.0);
    assert_eq!(
        num("QUOTIENT(-9,2)"),
        -4.0,
        "QUOTIENT truncates toward zero"
    );
}

#[test]
fn mround_rejects_mismatched_signs() {
    use crate::sheets::model::ErrorValue;
    assert_eq!(err("MROUND(10,-3)"), ErrorValue::Num);
}

#[test]
fn combinatorics() {
    use crate::sheets::model::ErrorValue;
    assert_eq!(num("FACT(5)"), 120.0);
    assert_eq!(num("FACT(0)"), 1.0);
    assert_eq!(err("FACT(-1)"), ErrorValue::Num);
    assert_eq!(num("FACTDOUBLE(7)"), 105.0);
    assert_eq!(num("FACTDOUBLE(8)"), 384.0);
    assert_eq!(num("COMBIN(8,2)"), 28.0);
    assert_eq!(num("COMBINA(4,3)"), 20.0);
    assert_eq!(num("PERMUT(4,2)"), 12.0);
    assert_eq!(num("PERMUTATIONA(4,2)"), 16.0);
    assert_eq!(err("COMBIN(2,8)"), ErrorValue::Num);
    assert_eq!(num("COMBIN(100,2)"), 4950.0);
}

#[test]
fn factorial_overflow_is_num() {
    use crate::sheets::model::ErrorValue;
    assert!(num("FACT(170)").is_finite());
    assert_eq!(err("FACT(171)"), ErrorValue::Num);
}

#[test]
fn gcd_lcm_multinomial_and_series() {
    assert_eq!(num("GCD(24,36)"), 12.0);
    assert_eq!(num("GCD(5,0)"), 5.0);
    assert_eq!(num("LCM(4,6)"), 12.0);
    assert_eq!(num("LCM(4,0)"), 0.0);
    assert_eq!(num("MULTINOMIAL(2,3,4)"), 1260.0);
    assert_eq!(num("SUMSQ(3,4)"), 25.0);
    assert_eq!(num("SERIESSUM(2,1,1,1)"), 2.0);
    assert_eq!(num("LOG(8,2)"), 3.0);
    assert_eq!(num("LOG(100)"), 2.0);
    assert_eq!(num("SQRTPI(4)"), (4.0 * std::f64::consts::PI).sqrt());
}

#[test]
fn logical_and_information_functions() {
    use crate::sheets::model::ErrorValue;
    assert_eq!(eval1("TRUE()"), CellValue::Bool(true));
    assert_eq!(eval1("FALSE()"), CellValue::Bool(false));
    assert_eq!(err("TRUE(1)"), ErrorValue::Value);
    assert_eq!(err("NA()"), ErrorValue::Na);

    assert_eq!(num("N(7)"), 7.0);
    assert_eq!(num("N(TRUE())"), 1.0);
    assert_eq!(num("N(\"abc\")"), 0.0);
    assert_eq!(err("N(NA())"), ErrorValue::Na);

    assert_eq!(num("TYPE(1)"), 1.0);
    assert_eq!(num("TYPE(\"x\")"), 2.0);
    assert_eq!(num("TYPE(TRUE())"), 4.0);
    assert_eq!(num("TYPE(NA())"), 16.0);

    assert_eq!(num("ERROR.TYPE(NA())"), 7.0);
    assert_eq!(num("ERROR.TYPE(1/0)"), 2.0);
    assert_eq!(err("ERROR.TYPE(5)"), ErrorValue::Na);
}

#[test]
fn isref_reads_the_expression_not_the_value() {
    let mut b = Builder::new();
    b.number((0, 0), 5.0)
        .formula((1, 0), "ISREF(A1)")
        .formula((2, 0), "ISREF(5)");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(value_at(&wb, 1, 0), CellValue::Bool(true));
    assert_eq!(value_at(&wb, 2, 0), CellValue::Bool(false));
}

#[test]
fn isformula_distinguishes_a_formula_from_a_value() {
    use crate::sheets::model::ErrorValue;
    let mut b = Builder::new();
    b.number((0, 0), 5.0)
        .formula((1, 0), "A1*2")
        .formula((2, 0), "ISFORMULA(A2)")
        .formula((3, 0), "ISFORMULA(A1)")
        .formula((4, 0), "ISFORMULA(5)");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(value_at(&wb, 2, 0), CellValue::Bool(true));
    assert_eq!(value_at(&wb, 3, 0), CellValue::Bool(false));
    assert_eq!(value_at(&wb, 4, 0), CellValue::Error(ErrorValue::Value));
}

#[test]
fn sheet_and_sheets_count_from_one() {
    let mut b = Builder::new();
    b.formula((0, 0), "SHEET()").formula((1, 0), "SHEETS()");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(value_at(&wb, 0, 0), CellValue::Number(1.0));
    assert_eq!(value_at(&wb, 1, 0), CellValue::Number(1.0));
}

fn table_workbook() -> Workbook {
    use crate::sheets::model::{CellRange, Table, TableColumn};
    let mut b = Builder::new();
    b.text((0, 0), "Region")
        .text((0, 1), "Amount")
        .text((1, 0), "North")
        .number((1, 1), 100.0)
        .text((2, 0), "South")
        .number((2, 1), 200.0)
        .text((3, 0), "Total")
        .formula((3, 1), "SUM(Sales[Amount])")
        .formula((5, 0), "SUM(Sales[Amount])")
        .formula((6, 0), "SUM(Sales[#All])")
        .formula((7, 0), "SUM(Missing[Amount])");
    let mut wb = b.build();
    wb.sheets[0].tables.push(Table {
        id: 1,
        name: "Sales".to_owned(),
        display_name: "Sales".to_owned(),
        range: CellRange {
            start: CellRef::new(0, 0),
            end: CellRef::new(3, 1),
        },
        header_row_count: 1,
        totals_row_count: 1,
        columns: vec![
            TableColumn {
                id: 1,
                name: "Region".to_owned(),
                totals_row_function: None,
                totals_row_label: None,
                calculated_column_formula: None,
                totals_row_formula: None,
            },
            TableColumn {
                id: 2,
                name: "Amount".to_owned(),
                totals_row_function: Some("sum".to_owned()),
                totals_row_label: None,
                calculated_column_formula: None,
                totals_row_formula: None,
            },
        ],
        auto_filter: None,
        style: Default::default(),
        attrs: Default::default(),
    });
    wb
}

#[test]
fn structured_references_resolve_to_the_data_body() {
    let mut wb = table_workbook();
    recalculate(&mut wb);
    assert_eq!(value_at(&wb, 5, 0), CellValue::Number(300.0));
    assert_eq!(value_at(&wb, 6, 0), CellValue::Number(600.0));
}

#[test]
fn a_structured_reference_lifts_like_the_range_it_names() {
    let mut wb = table_workbook();
    for (row, text) in [
        (10, "ROUND(Sales[Amount]/3,0)"),
        (13, "Sales[Amount]*2"),
        (16, "SUM(ROUND(Sales[Amount]/3,1))"),
        (17, "IFERROR(Sales[Amount]/0,-1)"),
    ] {
        let expr = parse(text).unwrap();
        let handle = wb.store_formula_at(expr, Origin::at(row, 5));
        let mut cell = Cell::value(CellValue::Empty);
        cell.formula = Some(handle);
        wb.sheets[0].cells.set(CellRef::new(row, 5), cell);
    }
    recalculate(&mut wb);
    assert_eq!(value_at(&wb, 10, 5), CellValue::Number(33.0));
    assert_eq!(value_at(&wb, 11, 5), CellValue::Number(67.0));
    assert_eq!(value_at(&wb, 13, 5), CellValue::Number(200.0));
    assert_eq!(value_at(&wb, 14, 5), CellValue::Number(400.0));
    assert_eq!(value_at(&wb, 16, 5), CellValue::Number(100.0));
    assert_eq!(value_at(&wb, 17, 5), CellValue::Number(-1.0));
    assert_eq!(value_at(&wb, 18, 5), CellValue::Number(-1.0));
}

#[test]
fn a_reference_to_a_missing_table_is_ref_not_zero() {
    use crate::sheets::model::ErrorValue;
    let mut wb = table_workbook();
    recalculate(&mut wb);
    assert_eq!(value_at(&wb, 7, 0), CellValue::Error(ErrorValue::Ref));
}

#[test]
fn a_totals_row_formula_does_not_include_itself() {
    let mut wb = table_workbook();
    recalculate(&mut wb);
    assert_eq!(value_at(&wb, 3, 1), CellValue::Number(300.0));
}

fn this_row_workbook(outside: &[(u32, &str)]) -> Workbook {
    use crate::sheets::model::{CellRange, Table, TableColumn};
    let mut b = Builder::new();
    b.text((0, 0), "Region")
        .text((0, 1), "Unit Price")
        .text((0, 2), "Qty")
        .text((0, 3), "Line")
        .text((1, 0), "North")
        .number((1, 1), 10.0)
        .number((1, 2), 2.0)
        .formula((1, 3), "[@[Unit Price]]*[@Qty]")
        .text((2, 0), "South")
        .number((2, 1), 20.0)
        .number((2, 2), 3.0)
        .formula((2, 3), "Sales[@[Unit Price]]*Sales[@Qty]")
        .text((3, 0), "East")
        .number((3, 1), 30.0)
        .number((3, 2), 4.0)
        .formula(
            (3, 3),
            "Sales[[#This Row],[Unit Price]]*[[#This Row],[Qty]]",
        )
        .text((4, 0), "Total")
        .formula((4, 1), "SUBTOTAL(109,[Unit Price])")
        .formula((4, 2), "SUBTOTAL(109,Sales[Qty])")
        .formula((4, 3), "SUBTOTAL(109,[Line])");
    for (row, text) in outside {
        b.formula((*row, 5), text);
    }
    let mut wb = b.build();
    let column = |id: u32, name: &str| TableColumn {
        id,
        name: name.to_owned(),
        totals_row_function: None,
        totals_row_label: None,
        calculated_column_formula: None,
        totals_row_formula: None,
    };
    wb.sheets[0].tables.push(Table {
        id: 1,
        name: "Sales".to_owned(),
        display_name: "Sales".to_owned(),
        range: CellRange {
            start: CellRef::new(0, 0),
            end: CellRef::new(4, 3),
        },
        header_row_count: 1,
        totals_row_count: 1,
        columns: vec![
            column(1, "Region"),
            column(2, "Unit Price"),
            column(3, "Qty"),
            column(4, "Line"),
        ],
        auto_filter: None,
        style: Default::default(),
        attrs: Default::default(),
    });
    recalculate(&mut wb);
    wb
}

#[test]
fn this_row_references_read_the_formulas_own_row() {
    let wb = this_row_workbook(&[]);
    assert_eq!(value_at(&wb, 1, 3), CellValue::Number(20.0));
    assert_eq!(value_at(&wb, 2, 3), CellValue::Number(60.0));
    assert_eq!(value_at(&wb, 3, 3), CellValue::Number(120.0));
    assert_eq!(value_at(&wb, 4, 1), CellValue::Number(60.0));
    assert_eq!(value_at(&wb, 4, 2), CellValue::Number(9.0));
    assert_eq!(value_at(&wb, 4, 3), CellValue::Number(200.0));
}

#[test]
fn this_row_from_outside_the_table_intersects_by_row() {
    use crate::sheets::model::ErrorValue;
    let wb = this_row_workbook(&[
        (0, "Sales[@Qty]*10"),
        (1, "Sales[@Qty]*10"),
        (2, "SUM(Sales[#This Row])"),
        (3, "SUM(Sales[@])"),
        (4, "Sales[@Qty]"),
        (6, "Sales[@Qty]"),
        (7, "SUM(Sales[@[Unit Price]:[Qty]])"),
    ]);
    assert_eq!(value_at(&wb, 0, 5), CellValue::Error(ErrorValue::Value));
    assert_eq!(value_at(&wb, 1, 5), CellValue::Number(20.0));
    assert_eq!(value_at(&wb, 2, 5), CellValue::Number(83.0));
    assert_eq!(value_at(&wb, 3, 5), CellValue::Number(154.0));
    assert_eq!(value_at(&wb, 4, 5), CellValue::Error(ErrorValue::Value));
    assert_eq!(value_at(&wb, 6, 5), CellValue::Error(ErrorValue::Value));
    assert_eq!(value_at(&wb, 7, 5), CellValue::Error(ErrorValue::Value));
}

#[test]
fn special_item_specifiers_select_the_right_rows_and_columns() {
    use crate::sheets::model::ErrorValue;
    let wb = this_row_workbook(&[
        (6, "SUM(Sales[[#Data],[Qty]])"),
        (7, "SUM(Sales[[#Totals],[Qty]])"),
        (8, "SUM(Sales[[#All],[Qty]])"),
        (9, "COUNTA(Sales[[#Headers],[Unit Price]:[Line]])"),
        (10, "SUM(Sales[[Unit Price]:[Qty]])"),
        (11, "SUM(Sales[[#Data],[Unit Price]:[Qty]])"),
        (12, "SUM(Sales[#Totals])"),
        (13, "SUM(Sales[[#Headers],[#Data],[Qty]])"),
        (14, "SUM(Sales[[#Data],[#Totals],[Qty]])"),
        (15, "SUM(Sales[Unit Price])"),
        (16, "SUM(Sales[[Unit Price]])"),
        (17, "SUM(Sales[Nope])"),
        (18, "SUM(Sales[[#Data],[Nope]])"),
        (19, "COUNTA(Sales[#Headers])"),
        (20, "SUM(Sales[ [#Data] , [Qty] ])"),
    ]);
    assert_eq!(value_at(&wb, 6, 5), CellValue::Number(9.0));
    assert_eq!(value_at(&wb, 7, 5), CellValue::Number(9.0));
    assert_eq!(value_at(&wb, 8, 5), CellValue::Number(18.0));
    assert_eq!(value_at(&wb, 9, 5), CellValue::Number(3.0));
    assert_eq!(value_at(&wb, 10, 5), CellValue::Number(69.0));
    assert_eq!(value_at(&wb, 11, 5), CellValue::Number(69.0));
    assert_eq!(value_at(&wb, 12, 5), CellValue::Number(269.0));
    assert_eq!(value_at(&wb, 13, 5), CellValue::Number(9.0));
    assert_eq!(value_at(&wb, 14, 5), CellValue::Number(18.0));
    assert_eq!(value_at(&wb, 15, 5), CellValue::Number(60.0));
    assert_eq!(value_at(&wb, 16, 5), CellValue::Number(60.0));
    assert_eq!(value_at(&wb, 17, 5), CellValue::Error(ErrorValue::Ref));
    assert_eq!(value_at(&wb, 18, 5), CellValue::Error(ErrorValue::Ref));
    assert_eq!(value_at(&wb, 19, 5), CellValue::Number(4.0));
    assert_eq!(value_at(&wb, 20, 5), CellValue::Number(9.0));
}

#[test]
fn time_components_round_before_splitting() {
    let serial = (13.0 * 3600.0 + 45.0 * 60.0 + 30.0) / 86_400.0;
    let mut b = Builder::new();
    b.number((0, 0), serial)
        .formula((1, 0), "HOUR(A1)")
        .formula((2, 0), "MINUTE(A1)")
        .formula((3, 0), "SECOND(A1)");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(value_at(&wb, 1, 0), CellValue::Number(13.0));
    assert_eq!(value_at(&wb, 2, 0), CellValue::Number(45.0));
    assert_eq!(value_at(&wb, 3, 0), CellValue::Number(30.0));
}

#[test]
fn time_components_roll_over() {
    assert!((num("TIME(25,0,0)") - 1.0 / 24.0).abs() < 1e-12);
    assert!((num("TIME(0,90,0)") - 1.5 / 24.0).abs() < 1e-12);
}

#[test]
fn days360_follows_the_us_convention() {
    let start = num("DATE(2024,1,31)");
    let end = num("DATE(2024,3,31)");
    let mut b = Builder::new();
    b.number((0, 0), start)
        .number((1, 0), end)
        .formula((2, 0), "DAYS360(A1,A2)")
        .formula((3, 0), "DAYS360(A1,A2,TRUE())")
        .formula((4, 0), "DAYS(A2,A1)");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(value_at(&wb, 2, 0), CellValue::Number(60.0));
    assert_eq!(value_at(&wb, 3, 0), CellValue::Number(60.0));
    assert_eq!(value_at(&wb, 4, 0), CellValue::Number(60.0));
}

#[test]
fn datedif_units_and_reversed_dates() {
    use crate::sheets::model::ErrorValue;
    let mut b = Builder::new();
    b.formula((0, 0), "DATE(2020,3,15)")
        .formula((1, 0), "DATE(2024,7,20)")
        .formula((2, 0), "DATEDIF(A1,A2,\"Y\")")
        .formula((3, 0), "DATEDIF(A1,A2,\"M\")")
        .formula((4, 0), "DATEDIF(A1,A2,\"YM\")")
        .formula((5, 0), "DATEDIF(A2,A1,\"D\")");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(value_at(&wb, 2, 0), CellValue::Number(4.0));
    assert_eq!(value_at(&wb, 3, 0), CellValue::Number(52.0));
    assert_eq!(value_at(&wb, 4, 0), CellValue::Number(4.0));
    assert_eq!(value_at(&wb, 5, 0), CellValue::Error(ErrorValue::Num));
}

#[test]
fn iso_week_belongs_to_the_year_of_its_thursday() {
    let mut b = Builder::new();
    b.formula((0, 0), "DATE(2021,1,1)")
        .formula((1, 0), "ISOWEEKNUM(A1)")
        .formula((2, 0), "WEEKNUM(A1)")
        .formula((3, 0), "DATE(2024,1,1)")
        .formula((4, 0), "ISOWEEKNUM(A4)");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(value_at(&wb, 1, 0), CellValue::Number(53.0));
    assert_eq!(value_at(&wb, 2, 0), CellValue::Number(1.0));
    assert_eq!(value_at(&wb, 4, 0), CellValue::Number(1.0));
}

#[test]
fn networkdays_and_workday_skip_weekends() {
    let mut b = Builder::new();
    b.formula((0, 0), "DATE(2024,3,4)")
        .formula((1, 0), "DATE(2024,3,15)")
        .formula((2, 0), "NETWORKDAYS(A1,A2)")
        .formula((3, 0), "NETWORKDAYS(A2,A1)")
        .formula((4, 0), "WORKDAY(A1,5)-A1");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(value_at(&wb, 2, 0), CellValue::Number(10.0));
    assert_eq!(value_at(&wb, 3, 0), CellValue::Number(-10.0));
    assert_eq!(value_at(&wb, 4, 0), CellValue::Number(7.0));
}

#[test]
fn indirect_reads_the_cell_a_string_names() {
    use crate::sheets::model::ErrorValue;
    let mut b = Builder::new();
    b.number((0, 0), 42.0)
        .text((1, 0), "A1")
        .formula((2, 0), "INDIRECT(\"A1\")")
        .formula((3, 0), "INDIRECT(A2)")
        .formula((4, 0), "INDIRECT(\"not a ref\")");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(value_at(&wb, 2, 0), CellValue::Number(42.0));
    assert_eq!(value_at(&wb, 3, 0), CellValue::Number(42.0));
    assert_eq!(value_at(&wb, 4, 0), CellValue::Error(ErrorValue::Ref));
}

#[test]
fn indirect_does_not_go_stale_when_its_target_changes() {
    let mut b = Builder::new();
    b.number((0, 0), 1.0).formula((1, 0), "INDIRECT(\"A1\")");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(value_at(&wb, 1, 0), CellValue::Number(1.0));

    wb.sheets[0]
        .cells
        .set(CellRef::new(0, 0), Cell::value(CellValue::Number(99.0)));
    recalculate(&mut wb);
    assert_eq!(value_at(&wb, 1, 0), CellValue::Number(99.0));
}

#[test]
fn offset_shifts_and_reports_ref_off_grid() {
    use crate::sheets::model::ErrorValue;
    let mut b = Builder::new();
    b.number((0, 0), 1.0)
        .number((2, 1), 7.0)
        .formula((5, 0), "OFFSET(A1,2,1)")
        .formula((6, 0), "OFFSET(A1,-1,0)")
        .formula((7, 0), "OFFSET(A1,0,0,2,2)");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(value_at(&wb, 5, 0), CellValue::Number(7.0));
    assert_eq!(value_at(&wb, 6, 0), CellValue::Error(ErrorValue::Ref));
    assert_eq!(value_at(&wb, 7, 0), CellValue::Error(ErrorValue::Value));
}

#[test]
fn address_builds_reference_text_not_a_reference() {
    let mut b = Builder::new();
    b.formula((0, 0), "ADDRESS(2,3)")
        .formula((1, 0), "ADDRESS(2,3,4)")
        .number((1, 2), 5.0)
        .formula((2, 0), "INDIRECT(ADDRESS(2,3))");
    let mut wb = b.build();
    recalculate(&mut wb);
    let text = |row: u32| match value_at(&wb, row, 0) {
        CellValue::SharedString(id) | CellValue::InlineString(id) => {
            wb.strings.get(id).unwrap().to_owned()
        }
        other => panic!("expected text, got {other:?}"),
    };
    assert_eq!(text(0), "$C$2");
    assert_eq!(text(1), "C2");
    assert_eq!(value_at(&wb, 2, 0), CellValue::Number(5.0));
}

#[test]
fn char_and_code_differ_from_their_unicode_twins_by_range() {
    use crate::sheets::model::ErrorValue;
    let text = |t: &str| -> String {
        let mut b = Builder::new();
        b.formula((0, 0), t);
        let mut wb = b.build();
        recalculate(&mut wb);
        match value_at(&wb, 0, 0) {
            CellValue::SharedString(id) | CellValue::InlineString(id) => {
                wb.strings.get(id).unwrap().to_owned()
            }
            other => panic!("{t} gave {other:?}"),
        }
    };
    assert_eq!(text("CHAR(65)"), "A");
    assert_eq!(text("UNICHAR(955)"), "λ");
    assert_eq!(err("CHAR(955)"), ErrorValue::Value);
    assert_eq!(num("CODE(\"A\")"), 65.0);
    assert_eq!(num("UNICODE(\"λ\")"), 955.0);
    assert_eq!(err("UNICODE(\"\")"), ErrorValue::Value);
    assert_eq!(err("CODE(\"λ\")"), ErrorValue::Value);
}

#[test]
fn fixed_and_dollar_group_and_round() {
    let text = |t: &str| -> String {
        let mut b = Builder::new();
        b.formula((0, 0), t);
        let mut wb = b.build();
        recalculate(&mut wb);
        match value_at(&wb, 0, 0) {
            CellValue::SharedString(id) | CellValue::InlineString(id) => {
                wb.strings.get(id).unwrap().to_owned()
            }
            other => panic!("{t} gave {other:?}"),
        }
    };
    assert_eq!(text("FIXED(1234.567)"), "1,234.57");
    assert_eq!(text("FIXED(1234.567,1)"), "1,234.6");
    assert_eq!(text("FIXED(1234.567,1,TRUE())"), "1234.6");
    assert_eq!(text("FIXED(1234.5,-2)"), "1,200");
    assert_eq!(text("DOLLAR(1234.5)"), "$1,234.50");
    assert_eq!(text("DOLLAR(-1234.5)"), "($1,234.50)");
}

#[test]
fn numbervalue_takes_its_separators_rather_than_guessing() {
    use crate::sheets::model::ErrorValue;
    assert_eq!(num("NUMBERVALUE(\"1.234,56\",\",\",\".\")"), 1234.56);
    assert_eq!(num("NUMBERVALUE(\"1,234.56\")"), 1234.56);
    assert_eq!(num("NUMBERVALUE(\"50%\")"), 0.5);
    assert_eq!(err("NUMBERVALUE(\"abc\")"), ErrorValue::Value);
}

#[test]
fn t_passes_text_through_and_does_not_convert() {
    let mut b = Builder::new();
    b.text((0, 0), "hello")
        .number((1, 0), 42.0)
        .formula((2, 0), "T(A1)")
        .formula((3, 0), "T(A2)");
    let mut wb = b.build();
    recalculate(&mut wb);
    match value_at(&wb, 2, 0) {
        CellValue::SharedString(id) | CellValue::InlineString(id) => {
            assert_eq!(wb.strings.get(id).unwrap(), "hello");
        }
        other => panic!("expected text, got {other:?}"),
    }
    match value_at(&wb, 3, 0) {
        CellValue::SharedString(id) | CellValue::InlineString(id) => {
            assert_eq!(wb.strings.get(id).unwrap(), "");
        }
        other => panic!("expected empty text, got {other:?}"),
    }
}

fn sample_workbook() -> Builder {
    let xs = [2.0, 4.0, 4.0, 4.0, 5.0, 5.0, 7.0, 9.0, 10.0];
    let ys = [1.0, 3.0, 2.0, 5.0, 4.0, 6.0, 6.0, 9.0, 8.0];
    let mut b = Builder::new();
    for (i, (x, y)) in xs.iter().zip(ys).enumerate() {
        b.number((i as u32, 0), *x).number((i as u32, 1), y);
    }
    b
}

#[test]
fn variance_divisor_separates_var_from_varp() {
    let mut b = sample_workbook();
    b.formula((0, 3), "VAR(A1:A9)")
        .formula((1, 3), "VARP(A1:A9)")
        .formula((2, 3), "DEVSQ(A1:A9)");
    let mut wb = b.build();
    recalculate(&mut wb);
    let n = |r: u32| match value_at(&wb, r, 3) {
        CellValue::Number(v) => v,
        other => panic!("{other:?}"),
    };
    assert!((n(2) - 54.222_222_222_222_23).abs() < 1e-9);
    assert!(
        (n(0) - 54.222_222_222_222_23 / 8.0).abs() < 1e-9,
        "VAR uses n-1"
    );
    assert!(
        (n(1) - 54.222_222_222_222_23 / 9.0).abs() < 1e-9,
        "VARP uses n"
    );
}

#[test]
fn descriptive_statistics() {
    let mut b = sample_workbook();
    b.formula((0, 3), "AVEDEV(A1:A9)")
        .formula((1, 3), "GEOMEAN(A1:A9)")
        .formula((2, 3), "HARMEAN(A1:A9)")
        .formula((3, 3), "MODE(A1:A9)")
        .formula((4, 3), "MEDIAN(A1:A9)")
        .formula((5, 3), "PERCENTILE(A1:A9,0.5)")
        .formula((6, 3), "QUARTILE(A1:A9,2)")
        .formula((7, 3), "TRIMMEAN(A1:A9,0.4)");
    let mut wb = b.build();
    recalculate(&mut wb);
    let n = |r: u32| match value_at(&wb, r, 3) {
        CellValue::Number(v) => v,
        other => panic!("row {r}: {other:?}"),
    };
    assert!((n(0) - 2.074_074_074_074_074).abs() < 1e-9, "AVEDEV");
    assert!((n(1) - 5.017_633_630_614_796).abs() < 1e-9, "GEOMEAN");
    assert!((n(2) - 4.491_089_108_910_891).abs() < 1e-9, "HARMEAN");
    assert_eq!(n(3), 4.0, "MODE is the most frequent value");
    assert_eq!(n(4), 5.0);
    assert_eq!(n(5), 5.0);
    assert_eq!(n(6), 5.0);
    assert!(n(7).is_finite());
}

#[test]
fn mode_of_all_distinct_values_is_an_error() {
    use crate::sheets::model::ErrorValue;
    let mut b = Builder::new();
    b.number((0, 0), 1.0)
        .number((1, 0), 2.0)
        .number((2, 0), 3.0)
        .formula((3, 0), "MODE(A1:A3)");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert!(matches!(
        value_at(&wb, 3, 0),
        CellValue::Error(ErrorValue::Num | ErrorValue::Na)
    ));
}

#[test]
fn regression_takes_y_before_x() {
    let mut b = sample_workbook();
    for i in 0..9u32 {
        b.number((i, 4), i as f64)
            .number((i, 5), 2.0 * i as f64 + 1.0);
    }
    b.formula((0, 3), "SLOPE(F1:F9,E1:E9)")
        .formula((1, 3), "INTERCEPT(F1:F9,E1:E9)")
        .formula((2, 3), "RSQ(F1:F9,E1:E9)")
        .formula((3, 3), "FORECAST(10,F1:F9,E1:E9)")
        .formula((4, 3), "CORREL(A1:A9,B1:B9)");
    let mut wb = b.build();
    recalculate(&mut wb);
    let n = |r: u32| match value_at(&wb, r, 3) {
        CellValue::Number(v) => v,
        other => panic!("row {r}: {other:?}"),
    };
    assert!((n(0) - 2.0).abs() < 1e-9, "slope");
    assert!((n(1) - 1.0).abs() < 1e-9, "intercept");
    assert!((n(2) - 1.0).abs() < 1e-9, "a perfect fit is r^2 = 1");
    assert!((n(3) - 21.0).abs() < 1e-9, "forecast at x = 10");
    assert!(n(4) > 0.9 && n(4) < 1.0);
}

#[test]
fn mismatched_paired_ranges_are_na_not_truncated() {
    use crate::sheets::model::ErrorValue;
    let mut b = Builder::new();
    b.number((0, 0), 1.0)
        .number((1, 0), 2.0)
        .number((2, 0), 3.0)
        .number((0, 1), 1.0)
        .number((1, 1), 2.0)
        .formula((4, 0), "CORREL(A1:A3,B1:B2)");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(value_at(&wb, 4, 0), CellValue::Error(ErrorValue::Na));
}

#[test]
fn normal_distribution_and_its_inverse_agree() {
    let mut b = Builder::new();
    b.formula((0, 0), "NORMSDIST(1.96)")
        .formula((1, 0), "NORMSINV(0.975)")
        .formula((2, 0), "NORMDIST(0,0,1,TRUE())")
        .formula((3, 0), "NORMINV(NORMSDIST(1.2345),0,1)")
        .formula((4, 0), "GAMMALN(5)");
    let mut wb = b.build();
    recalculate(&mut wb);
    let n = |r: u32| match value_at(&wb, r, 0) {
        CellValue::Number(v) => v,
        other => panic!("row {r}: {other:?}"),
    };
    assert!((n(0) - 0.975_002_104_851_78).abs() < 1e-6);
    assert!((n(1) - 1.96).abs() < 1e-4);
    assert!((n(2) - 0.5).abs() < 1e-12);
    assert!(
        (n(3) - 1.2345).abs() < 1e-6,
        "round trip through the inverse"
    );
    assert!((n(4) - 24.0f64.ln()).abs() < 1e-9);
}

#[test]
fn discrete_distributions_sum_in_log_space() {
    let mut b = Builder::new();
    b.formula((0, 0), "POISSON(2,3,FALSE())")
        .formula((1, 0), "POISSON(200,300,TRUE())")
        .formula((2, 0), "BINOMDIST(3,10,0.5,FALSE())")
        .formula((3, 0), "BINOMDIST(500,1000,0.5,TRUE())")
        .formula((4, 0), "EXPONDIST(1,1,TRUE())");
    let mut wb = b.build();
    recalculate(&mut wb);
    let n = |r: u32| match value_at(&wb, r, 0) {
        CellValue::Number(v) => v,
        other => panic!("row {r}: {other:?}"),
    };
    assert!((n(0) - (9.0 * (-3.0f64).exp() / 2.0)).abs() < 1e-12);
    assert!(n(1) > 0.0 && n(1) < 1.0, "large Poisson stays finite");
    assert!((n(2) - 120.0 * 0.5f64.powi(10)).abs() < 1e-12);
    assert!((n(3) - 0.5).abs() < 0.02, "large binomial stays finite");
    assert!((n(4) - (1.0 - (-1.0f64).exp())).abs() < 1e-12);
}

#[test]
fn the_a_variants_count_text_as_zero() {
    let mut b = Builder::new();
    b.number((0, 0), 10.0)
        .text((1, 0), "n/a")
        .number((2, 0), 20.0)
        .formula((0, 2), "AVERAGE(A1:A3)")
        .formula((1, 2), "AVERAGEA(A1:A3)")
        .formula((2, 2), "MAXA(A1:A3)")
        .formula((3, 2), "MINA(A1:A3)");
    let mut wb = b.build();
    recalculate(&mut wb);
    let n = |r: u32| match value_at(&wb, r, 2) {
        CellValue::Number(v) => v,
        other => panic!("row {r}: {other:?}"),
    };
    assert_eq!(n(0), 15.0);
    assert!((n(1) - 10.0).abs() < 1e-12);
    assert_eq!(n(2), 20.0);
    assert_eq!(n(3), 0.0, "MINA sees the text as zero");
}

#[test]
fn remaining_distributions() {
    let mut b = Builder::new();
    b.formula((0, 0), "WEIBULL(2,1,1,TRUE())")
        .formula((1, 0), "LOGNORMDIST(1,0,1)")
        .formula((2, 0), "LOGINV(0.5,0,1)")
        .formula((3, 0), "HYPGEOMDIST(1,4,8,20)")
        .formula((4, 0), "NEGBINOMDIST(10,5,0.25)")
        .formula((5, 0), "CRITBINOM(6,0.5,0.75)")
        .formula((6, 0), "CONFIDENCE(0.05,2.5,50)");
    let mut wb = b.build();
    recalculate(&mut wb);
    let n = |r: u32| match value_at(&wb, r, 0) {
        CellValue::Number(v) => v,
        other => panic!("row {r}: {other:?}"),
    };
    assert!((n(0) - (1.0 - (-2.0f64).exp())).abs() < 1e-12);
    assert!((n(1) - 0.5).abs() < 1e-12);
    assert!((n(2) - 1.0).abs() < 1e-9);
    assert!(n(3) > 0.0 && n(3) < 1.0);
    assert!(n(4) > 0.0 && n(4) < 1.0);
    assert!(n(5) >= 0.0 && n(5) <= 6.0);
    assert!((n(6) - 1.959_963_984_540_054 * 2.5 / 50.0f64.sqrt()).abs() < 1e-6);
}

#[test]
fn base_conversion_uses_twos_complement_for_negatives() {
    let text = |t: &str| -> String {
        let mut b = Builder::new();
        b.formula((0, 0), t);
        let mut wb = b.build();
        recalculate(&mut wb);
        match value_at(&wb, 0, 0) {
            CellValue::SharedString(id) | CellValue::InlineString(id) => {
                wb.strings.get(id).unwrap().to_owned()
            }
            other => panic!("{t} gave {other:?}"),
        }
    };
    assert_eq!(text("DEC2BIN(9)"), "1001");
    assert_eq!(text("DEC2BIN(9,8)"), "00001001");
    assert_eq!(text("DEC2HEX(255)"), "FF");
    assert_eq!(text("DEC2OCT(8)"), "10");
    assert_eq!(num("BIN2DEC(\"1111111111\")"), -1.0);
    assert_eq!(text("DEC2BIN(-1)"), "1111111111");
    assert_eq!(num("HEX2DEC(\"FFFFFFFFFF\")"), -1.0);
    assert_eq!(num("OCT2DEC(\"7777777777\")"), -1.0);
    assert_eq!(text("BIN2HEX(\"1111111111\")"), "FFFFFFFFFF");
    assert_eq!(num("BIN2DEC(\"1001\")"), 9.0);
}

#[test]
fn places_cannot_truncate_a_value() {
    use crate::sheets::model::ErrorValue;
    assert_eq!(err("DEC2BIN(255,4)"), ErrorValue::Num);
    assert_eq!(err("DEC2BIN(1024)"), ErrorValue::Num);
}

#[test]
fn bit_operations_and_step_functions() {
    use crate::sheets::model::ErrorValue;
    assert_eq!(num("BITAND(12,10)"), 8.0);
    assert_eq!(num("BITOR(12,10)"), 14.0);
    assert_eq!(num("BITXOR(12,10)"), 6.0);
    assert_eq!(num("BITLSHIFT(3,2)"), 12.0);
    assert_eq!(num("BITRSHIFT(12,2)"), 3.0);
    assert_eq!(num("BITLSHIFT(12,-2)"), 3.0);
    assert_eq!(err("BITAND(-1,1)"), ErrorValue::Num);
    assert_eq!(num("DELTA(5,5)"), 1.0);
    assert_eq!(num("DELTA(5,4)"), 0.0);
    assert_eq!(num("GESTEP(5,4)"), 1.0);
    assert_eq!(num("GESTEP(3,4)"), 0.0);
}

#[test]
fn erf_and_erfc_are_complementary() {
    for x in ["0.5", "1", "2"] {
        let sum = num(&format!("ERF({x})")) + num(&format!("ERFC({x})"));
        assert!((sum - 1.0).abs() < 1e-9, "ERF+ERFC at {x}");
    }
    assert!((num("ERF(0,1)") - num("ERF(1)")).abs() < 1e-12);
}

#[test]
fn the_annuity_family_is_one_equation_rearranged() {
    let mut b = Builder::new();
    b.formula((0, 0), "PMT(0.06/12,360,200000)")
        .formula((1, 0), "PV(0.06/12,360,A1)")
        .formula((2, 0), "FV(0.06/12,360,A1,200000)")
        .formula((3, 0), "NPER(0.06/12,A1,200000)");
    let mut wb = b.build();
    recalculate(&mut wb);
    let n = |r: u32| match value_at(&wb, r, 0) {
        CellValue::Number(v) => v,
        other => panic!("row {r}: {other:?}"),
    };
    assert!(n(0) < 0.0, "PMT is a cash outflow");
    assert!((n(0) + 1_199.101_050_305_53).abs() < 1e-6);
    assert!((n(1) - 200_000.0).abs() < 1e-6);
    assert!(n(2).abs() < 1e-6);
    assert!((n(3) - 360.0).abs() < 1e-6);
}

#[test]
fn a_zero_rate_annuity_is_a_limit_not_an_error() {
    assert!((num("PMT(0,10,1000)") + 100.0).abs() < 1e-9);
    assert!((num("FV(0,10,-100)") - 1000.0).abs() < 1e-9);
    assert!((num("NPER(0,-100,1000)") - 10.0).abs() < 1e-9);
}

#[test]
fn ipmt_and_ppmt_split_the_payment() {
    let mut b = Builder::new();
    b.formula((0, 0), "PMT(0.05,10,10000)")
        .formula((1, 0), "IPMT(0.05,1,10,10000)")
        .formula((2, 0), "PPMT(0.05,1,10,10000)");
    let mut wb = b.build();
    recalculate(&mut wb);
    let n = |r: u32| match value_at(&wb, r, 0) {
        CellValue::Number(v) => v,
        other => panic!("row {r}: {other:?}"),
    };
    assert!((n(1) + 500.0).abs() < 1e-9);
    assert!((n(1) + n(2) - n(0)).abs() < 1e-9);
}

#[test]
fn irr_and_npv_are_inverse() {
    let mut b = Builder::new();
    for (i, v) in [-1000.0, 300.0, 400.0, 500.0].iter().enumerate() {
        b.number((i as u32, 0), *v);
    }
    b.formula((0, 2), "IRR(A1:A4)")
        .formula((1, 2), "A1+NPV(C1,A2:A4)");
    let mut wb = b.build();
    recalculate(&mut wb);
    let n = |r: u32| match value_at(&wb, r, 2) {
        CellValue::Number(v) => v,
        other => panic!("row {r}: {other:?}"),
    };
    assert!(n(0) > 0.0 && n(0) < 1.0);
    assert!(n(1).abs() < 1e-6, "NPV at the IRR is zero");
}

#[test]
fn depreciation_methods_all_exhaust_the_depreciable_base() {
    let mut b = Builder::new();
    b.formula((0, 0), "SLN(10000,1000,5)")
        .formula((1, 0), "SYD(10000,1000,5,1)")
        .formula((2, 0), "DDB(10000,1000,5,1)")
        .formula((3, 0), "SYD(10000,1000,5,1)+SYD(10000,1000,5,2)+SYD(10000,1000,5,3)+SYD(10000,1000,5,4)+SYD(10000,1000,5,5)");
    let mut wb = b.build();
    recalculate(&mut wb);
    let n = |r: u32| match value_at(&wb, r, 0) {
        CellValue::Number(v) => v,
        other => panic!("row {r}: {other:?}"),
    };
    assert!((n(0) - 1800.0).abs() < 1e-9);
    assert!((n(1) - 3000.0).abs() < 1e-9);
    assert!((n(2) - 4000.0).abs() < 1e-9);
    assert!((n(3) - 9000.0).abs() < 1e-9);
}

#[test]
fn effect_and_nominal_are_inverses() {
    assert!((num("NOMINAL(EFFECT(0.08,12),12)") - 0.08).abs() < 1e-12);
    assert!((num("EFFECT(0.08,12)") - 0.083).abs() < 0.001);
    assert!((num("RRI(10,1000,2000)") - 2f64.powf(0.1) + 1.0).abs() < 1e-12);
}

#[test]
fn dollarde_reads_the_fraction_in_its_own_base() {
    assert!((num("DOLLARDE(1.02,16)") - 1.125).abs() < 1e-12);
    assert!((num("DOLLARFR(1.125,16)") - 1.02).abs() < 1e-12);
}

#[test]
fn complex_numbers_are_text_and_keep_their_suffix() {
    let text = |t: &str| -> String {
        let mut b = Builder::new();
        b.formula((0, 0), t);
        let mut wb = b.build();
        recalculate(&mut wb);
        match value_at(&wb, 0, 0) {
            CellValue::SharedString(id) | CellValue::InlineString(id) => {
                wb.strings.get(id).unwrap().to_owned()
            }
            other => panic!("{t} gave {other:?}"),
        }
    };
    assert_eq!(text("COMPLEX(3,4)"), "3+4i");
    assert_eq!(text("COMPLEX(3,-4)"), "3-4i");
    assert_eq!(text("COMPLEX(0,1)"), "i", "a unit coefficient is a bare i");
    assert_eq!(text("COMPLEX(5,0)"), "5", "no imaginary part, no suffix");
    assert_eq!(text("COMPLEX(1,2,\"j\")"), "1+2j");
    assert_eq!(text("IMSUM(COMPLEX(1,2,\"j\"),COMPLEX(3,4,\"j\"))"), "4+6j");
    assert_eq!(text("IMCONJUGATE(\"3+4i\")"), "3-4i");
    assert_eq!(text("IMPRODUCT(\"3+4i\",\"1+2i\")"), "-5+10i");
    assert_eq!(text("IMSUB(\"5+6i\",\"2+2i\")"), "3+4i");
}

#[test]
fn complex_parsing_handles_bare_and_exponent_forms() {
    assert_eq!(num("IMAGINARY(\"3+i\")"), 1.0);
    assert_eq!(num("IMAGINARY(\"3-i\")"), -1.0);
    assert_eq!(num("IMREAL(\"3+i\")"), 3.0);
    assert!((num("IMREAL(\"1e-3+2i\")") - 0.001).abs() < 1e-12);
    assert_eq!(num("IMAGINARY(\"1e-3+2i\")"), 2.0);
    assert_eq!(num("IMREAL(\"7\")"), 7.0);
    assert_eq!(num("IMAGINARY(\"i\")"), 1.0);
}

#[test]
fn complex_identities_hold() {
    assert!((num("IMABS(\"3+4i\")") - 5.0).abs() < 1e-12);
    let mut b = Builder::new();
    b.formula((0, 0), "IMREAL(IMEXP(COMPLEX(0,PI())))")
        .formula((1, 0), "IMREAL(IMPOWER(IMSQRT(\"3+4i\"),2))")
        .formula((2, 0), "IMAGINARY(IMPOWER(IMSQRT(\"3+4i\"),2))")
        .formula(
            (3, 0),
            "IMREAL(IMDIV(IMPRODUCT(\"3+4i\",\"1+2i\"),\"1+2i\"))",
        );
    let mut wb = b.build();
    recalculate(&mut wb);
    let n = |r: u32| match value_at(&wb, r, 0) {
        CellValue::Number(v) => v,
        other => panic!("row {r}: {other:?}"),
    };
    assert!((n(0) + 1.0).abs() < 1e-12, "e^(i*pi) = -1");
    assert!((n(1) - 3.0).abs() < 1e-9, "sqrt(z)^2 real part");
    assert!((n(2) - 4.0).abs() < 1e-9, "sqrt(z)^2 imaginary part");
    assert!((n(3) - 3.0).abs() < 1e-9, "(z*w)/w = z");
}

#[test]
fn distributions_and_their_inverses_round_trip() {
    let mut b = Builder::new();
    b.formula((0, 0), "CHIINV(CHIDIST(3.5,4),4)")
        .formula((1, 0), "TINV(TDIST(2.1,10,2),10)")
        .formula((2, 0), "FINV(FDIST(2.5,3,8),3,8)")
        .formula((3, 0), "GAMMAINV(GAMMADIST(4,2,3,TRUE()),2,3)")
        .formula((4, 0), "BETAINV(BETADIST(0.3,2,5),2,5)")
        .formula((5, 0), "CHIDIST(2,2)")
        .formula((6, 0), "TDIST(1.96,100000,2)")
        .formula((7, 0), "BETADIST(0.5,1,1)");
    let mut wb = b.build();
    recalculate(&mut wb);
    let n = |r: u32| match value_at(&wb, r, 0) {
        CellValue::Number(v) => v,
        other => panic!("row {r}: {other:?}"),
    };
    assert!((n(0) - 3.5).abs() < 1e-6, "CHIINV(CHIDIST(x)) = x");
    assert!((n(1) - 2.1).abs() < 1e-6, "TINV(TDIST(x)) = x");
    assert!((n(2) - 2.5).abs() < 1e-6, "FINV(FDIST(x)) = x");
    assert!((n(3) - 4.0).abs() < 1e-6, "GAMMAINV(GAMMADIST(x)) = x");
    assert!((n(4) - 0.3).abs() < 1e-6, "BETAINV(BETADIST(x)) = x");
    assert!((n(5) - (-1.0f64).exp()).abs() < 1e-9);
    assert!((n(6) - 0.05).abs() < 1e-3);
    assert!((n(7) - 0.5).abs() < 1e-12);
}

#[test]
fn chidist_and_fdist_are_upper_tail() {
    let mut b = Builder::new();
    b.formula((0, 0), "CHIDIST(0,4)")
        .formula((1, 0), "FDIST(0,3,8)");
    let mut wb = b.build();
    recalculate(&mut wb);
    let n = |r: u32| match value_at(&wb, r, 0) {
        CellValue::Number(v) => v,
        other => panic!("{other:?}"),
    };
    assert!((n(0) - 1.0).abs() < 1e-12, "the whole mass is above zero");
    assert!((n(1) - 1.0).abs() < 1e-12);
}

#[test]
fn subtotal_100_series_skips_hidden_rows() {
    let mut b = Builder::new();
    for (i, v) in [10.0, 20.0, 30.0, 40.0].iter().enumerate() {
        b.number((i as u32, 0), *v);
    }
    b.formula((5, 0), "SUBTOTAL(9,A1:A4)")
        .formula((6, 0), "SUBTOTAL(109,A1:A4)")
        .formula((7, 0), "SUBTOTAL(1,A1:A4)")
        .formula((8, 0), "SUBTOTAL(4,A1:A4)");
    let mut wb = b.build();
    wb.sheets[0].hidden_rows.insert(1);
    recalculate(&mut wb);
    let n = |r: u32| match value_at(&wb, r, 0) {
        CellValue::Number(v) => v,
        other => panic!("row {r}: {other:?}"),
    };
    assert_eq!(n(5), 100.0, "9 includes hidden rows");
    assert_eq!(n(6), 80.0, "109 excludes them");
    assert_eq!(n(7), 25.0, "average over all four");
    assert_eq!(n(8), 40.0, "max");
}

#[test]
fn statistical_tests() {
    let mut b = Builder::new();
    for (i, v) in [3.0, 4.0, 5.0, 6.0, 7.0].iter().enumerate() {
        b.number((i as u32, 0), *v);
    }
    for (i, v) in [5.0, 7.0, 6.0, 9.0, 8.0].iter().enumerate() {
        b.number((i as u32, 1), *v);
    }
    b.formula((0, 3), "TTEST(A1:A5,B1:B5,2,2)")
        .formula((1, 3), "TTEST(A1:A5,B1:B5,2,1)")
        .formula((2, 3), "FTEST(A1:A5,B1:B5)")
        .formula((3, 3), "ZTEST(A1:A5,5)")
        .formula((4, 3), "CHITEST(A1:A5,B1:B5)");
    let mut wb = b.build();
    recalculate(&mut wb);
    let n = |r: u32| match value_at(&wb, r, 3) {
        CellValue::Number(v) => v,
        other => panic!("row {r}: {other:?}"),
    };
    for r in 0..5 {
        assert!((0.0..=1.0).contains(&n(r)), "row {r} is a probability");
    }
    assert!((n(2) - 1.0).abs() < 1e-9);
    assert!((n(3) - 0.5).abs() < 1e-9);
}

#[test]
fn roman_and_ceiling_variants() {
    use crate::sheets::model::ErrorValue;
    let text = |t: &str| -> String {
        let mut b = Builder::new();
        b.formula((0, 0), t);
        let mut wb = b.build();
        recalculate(&mut wb);
        match value_at(&wb, 0, 0) {
            CellValue::SharedString(id) | CellValue::InlineString(id) => {
                wb.strings.get(id).unwrap().to_owned()
            }
            other => panic!("{t} gave {other:?}"),
        }
    };
    assert_eq!(text("ROMAN(1994)"), "MCMXCIV");
    assert_eq!(text("ROMAN(4)"), "IV");
    assert_eq!(text("ROMAN(3999)"), "MMMCMXCIX");
    assert_eq!(err("ROMAN(4000)"), ErrorValue::Value);
    assert_eq!(err("ROMAN(1994,1)"), ErrorValue::Value);
    assert_eq!(num("ISO.CEILING(4.2,1)"), 5.0);
    assert_eq!(num("ECMA.CEILING(4.2,1)"), 5.0);
    assert_eq!(num("ISO.CEILING(-4.2,1)"), -4.0);
    assert_eq!(num("ECMA.CEILING(-4.2,1)"), -5.0);
}

#[test]
fn cumulative_payments_sum_to_the_loan() {
    let mut b = Builder::new();
    b.formula((0, 0), "CUMPRINC(0.05,10,10000,1,10,0)")
        .formula((1, 0), "CUMIPMT(0.05,10,10000,1,10,0)")
        .formula((2, 0), "PMT(0.05,10,10000)*10");
    let mut wb = b.build();
    recalculate(&mut wb);
    let n = |r: u32| match value_at(&wb, r, 0) {
        CellValue::Number(v) => v,
        other => panic!("row {r}: {other:?}"),
    };
    assert!(
        (n(0) + 10_000.0).abs() < 1e-6,
        "principal repaid is the loan"
    );
    assert!(
        (n(0) + n(1) - n(2)).abs() < 1e-6,
        "principal + interest = payments"
    );
}

#[test]
fn treasury_bill_functions_invert() {
    let mut b = Builder::new();
    b.formula((0, 0), "DATE(2024,1,1)")
        .formula((1, 0), "DATE(2024,7,1)")
        .formula((2, 0), "TBILLPRICE(A1,A2,0.05)")
        .formula((3, 0), "TBILLYIELD(A1,A2,A3)");
    let mut wb = b.build();
    recalculate(&mut wb);
    let n = |r: u32| match value_at(&wb, r, 0) {
        CellValue::Number(v) => v,
        other => panic!("row {r}: {other:?}"),
    };
    assert!(n(2) > 90.0 && n(2) < 100.0, "a bill trades below par");
    assert!(n(3) > 0.05 && n(3) < 0.06);
}

#[test]
fn whole_column_and_whole_row_references_evaluate() {
    let mut b = Builder::new();
    b.number((0, 0), 1.0)
        .number((1, 0), 2.0)
        .number((2, 0), 3.0)
        .number((0, 1), 10.0)
        .formula((0, 3), "SUM(A:A)")
        .formula((1, 3), "COUNT(A:A)")
        .formula((2, 3), "SUM($1:$1)");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(value_at(&wb, 0, 3), CellValue::Number(6.0));
    assert_eq!(value_at(&wb, 1, 3), CellValue::Number(3.0));
    assert!(
        matches!(value_at(&wb, 2, 3), CellValue::Number(n) if n >= 11.0),
        "row range saw A1 and B1: {:?}",
        value_at(&wb, 2, 3)
    );
}

#[test]
fn unanchored_whole_row_references_evaluate() {
    let mut b = Builder::new();
    b.number((0, 0), 1.0)
        .number((0, 1), 10.0)
        .number((1, 2), 100.0)
        .number((2, 5), 1000.0)
        .formula((5, 0), "SUM(1:1)")
        .formula((6, 0), "SUM(1:3)")
        .formula((7, 0), "SUM(Sheet1!2:2)")
        .formula((8, 0), "COUNT(2:3)");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(value_at(&wb, 5, 0), CellValue::Number(11.0));
    assert_eq!(value_at(&wb, 6, 0), CellValue::Number(1111.0));
    assert_eq!(value_at(&wb, 7, 0), CellValue::Number(100.0));
    assert_eq!(value_at(&wb, 8, 0), CellValue::Number(2.0));
}

#[test]
fn an_open_range_costs_the_data_not_the_sheet() {
    let mut b = Builder::new();
    b.number((0, 0), 1.0);
    for i in 0..200u32 {
        b.formula((i, 4), "SUM(A:A)");
    }
    let mut wb = b.build();
    let start = std::time::Instant::now();
    recalculate(&mut wb);
    let elapsed = start.elapsed();
    assert_eq!(value_at(&wb, 0, 4), CellValue::Number(1.0));
    assert!(
        elapsed.as_secs() < 5,
        "200 open-range formulas took {elapsed:?} — the clamp is not being applied"
    );
}

#[test]
fn an_open_range_recalculates_when_the_column_grows() {
    let mut b = Builder::new();
    b.number((0, 0), 1.0).formula((0, 3), "SUM(A:A)");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(value_at(&wb, 0, 3), CellValue::Number(1.0));

    wb.sheets[0]
        .cells
        .set(CellRef::new(50, 0), Cell::value(CellValue::Number(41.0)));
    recalculate(&mut wb);
    assert_eq!(
        value_at(&wb, 0, 3),
        CellValue::Number(42.0),
        "a cell added below the old extent must still be counted"
    );
}

#[test]
fn database_functions_aggregate_matching_rows() {
    let mut b = Builder::new();
    b.text((0, 0), "Region")
        .text((0, 1), "Rep")
        .text((0, 2), "Sales");
    b.text((1, 0), "West")
        .text((1, 1), "Ann")
        .number((1, 2), 100.0);
    b.text((2, 0), "East")
        .text((2, 1), "Bob")
        .number((2, 2), 200.0);
    b.text((3, 0), "West")
        .text((3, 1), "Cid")
        .number((3, 2), 300.0);
    b.text((4, 0), "North")
        .text((4, 1), "Ann")
        .number((4, 2), 50.0);
    b.text((0, 4), "Region").text((0, 5), "Sales");
    b.text((1, 4), "West").text((1, 5), ">150");
    b.text((2, 4), "North").text((2, 5), "");

    b.formula((0, 7), "DSUM(A1:C5,\"Sales\",E1:F3)");
    b.formula((1, 7), "DCOUNT(A1:C5,\"Sales\",E1:F3)");
    b.formula((2, 7), "DMAX(A1:C5,3,E1:F3)");
    b.formula((3, 7), "DMIN(A1:C5,\"Sales\",E1:F3)");
    b.formula((4, 7), "DAVERAGE(A1:C5,\"Sales\",E1:F3)");
    let mut wb = b.build();
    recalculate(&mut wb);

    assert_eq!(value_at(&wb, 0, 7), CellValue::Number(350.0));
    assert_eq!(value_at(&wb, 1, 7), CellValue::Number(2.0));
    assert_eq!(value_at(&wb, 2, 7), CellValue::Number(300.0));
    assert_eq!(value_at(&wb, 3, 7), CellValue::Number(50.0));
    assert_eq!(value_at(&wb, 4, 7), CellValue::Number(175.0));
}

#[test]
fn dget_refuses_to_guess() {
    let mut b = Builder::new();
    b.text((0, 0), "Rep").text((0, 1), "Sales");
    b.text((1, 0), "Ann").number((1, 1), 100.0);
    b.text((2, 0), "Bob").number((2, 1), 200.0);
    b.text((3, 0), "Ann").number((3, 1), 300.0);
    b.text((0, 3), "Rep");
    b.text((1, 3), "Bob");
    b.text((0, 5), "Rep");
    b.text((1, 5), "Ann");
    b.text((0, 7), "Rep");
    b.text((1, 7), "Zoe");

    b.formula((0, 9), "DGET(A1:B4,\"Sales\",D1:D2)");
    b.formula((1, 9), "DGET(A1:B4,\"Sales\",F1:F2)");
    b.formula((2, 9), "DGET(A1:B4,\"Sales\",H1:H2)");
    let mut wb = b.build();
    recalculate(&mut wb);

    assert_eq!(value_at(&wb, 0, 9), CellValue::Number(200.0));
    assert_eq!(
        value_at(&wb, 1, 9),
        CellValue::Error(crate::sheets::model::ErrorValue::Num)
    );
    assert_eq!(
        value_at(&wb, 2, 9),
        CellValue::Error(crate::sheets::model::ErrorValue::Value)
    );
}

#[test]
fn dcount_and_dcounta_differ_on_text() {
    let mut b = Builder::new();
    b.text((0, 0), "Rep").text((0, 1), "Sales");
    b.text((1, 0), "Ann").number((1, 1), 100.0);
    b.text((2, 0), "Ann").text((2, 1), "pending");
    b.text((0, 3), "Rep");
    b.text((1, 3), "Ann");
    b.formula((0, 5), "DCOUNT(A1:B3,\"Sales\",D1:D2)");
    b.formula((1, 5), "DCOUNTA(A1:B3,\"Sales\",D1:D2)");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(value_at(&wb, 0, 5), CellValue::Number(1.0));
    assert_eq!(value_at(&wb, 1, 5), CellValue::Number(2.0));
}

#[test]
fn coupon_dates_count_back_from_maturity() {
    let mut b = Builder::new();
    b.formula((0, 0), "COUPPCD(DATE(2024,3,15),DATE(2026,11,30),2)");
    b.formula((1, 0), "COUPNCD(DATE(2024,3,15),DATE(2026,11,30),2)");
    b.formula((2, 0), "COUPNUM(DATE(2024,3,15),DATE(2026,11,30),2)");
    b.formula((3, 0), "COUPPCD(DATE(2024,4,15),DATE(2025,1,31),2)");
    b.formula((4, 0), "COUPNCD(DATE(2024,4,15),DATE(2025,1,31),2)");
    let mut wb = b.build();
    recalculate(&mut wb);

    let ymd = |wb: &Workbook, r: u32| {
        let CellValue::Number(n) = value_at(wb, r, 0) else {
            panic!("expected a serial at row {r}: {:?}", value_at(wb, r, 0));
        };
        n as i64
    };
    let date =
        |y: i64, m: i64, d: i64| crate::sheets::eval::functions::ymd_to_serial_for_test(y, m, d);
    assert_eq!(ymd(&wb, 0), date(2023, 11, 30));
    assert_eq!(ymd(&wb, 1), date(2024, 5, 30));
    assert_eq!(value_at(&wb, 2, 0), CellValue::Number(6.0));
    assert_eq!(ymd(&wb, 3), date(2024, 1, 31));
    assert_eq!(ymd(&wb, 4), date(2024, 7, 31));
}

#[test]
fn coupon_day_counts_sum_to_the_period() {
    let mut b = Builder::new();
    for (i, basis) in [0, 1, 2, 3, 4].iter().enumerate() {
        let r = i as u32;
        b.formula(
            (r, 0),
            &format!("COUPDAYBS(DATE(2024,3,15),DATE(2026,11,30),2,{basis})"),
        );
        b.formula(
            (r, 1),
            &format!("COUPDAYSNC(DATE(2024,3,15),DATE(2026,11,30),2,{basis})"),
        );
        b.formula(
            (r, 2),
            &format!("COUPDAYS(DATE(2024,3,15),DATE(2026,11,30),2,{basis})"),
        );
    }
    let mut wb = b.build();
    recalculate(&mut wb);
    for (i, basis) in [0, 1, 2, 3, 4].iter().enumerate() {
        let r = i as u32;
        let num = |c: u32| match value_at(&wb, r, c) {
            CellValue::Number(n) => n,
            other => panic!("basis {basis}: {other:?}"),
        };
        if matches!(basis, 0 | 1 | 4) {
            assert!(
                (num(0) + num(1) - num(2)).abs() < 1e-9,
                "basis {basis}: {} + {} != {}",
                num(0),
                num(1),
                num(2)
            );
        }
        assert!(num(0) > 0.0 && num(1) > 0.0, "basis {basis} has real parts");
    }
}

#[test]
fn price_and_yield_invert_each_other() {
    let mut b = Builder::new();
    b.formula(
        (0, 0),
        "PRICE(DATE(2024,2,15),DATE(2034,11,15),0.0575,0.065,100,2,0)",
    );
    b.formula(
        (1, 0),
        "YIELD(DATE(2024,2,15),DATE(2034,11,15),0.0575,A1,100,2,0)",
    );
    b.formula(
        (2, 0),
        "PRICE(DATE(2024,1,1),DATE(2030,1,1),0.05,0.05,100,2,0)",
    );
    let mut wb = b.build();
    recalculate(&mut wb);

    let n = |r: u32| match value_at(&wb, r, 0) {
        CellValue::Number(v) => v,
        other => panic!("row {r}: {other:?}"),
    };
    assert!(n(0) > 80.0 && n(0) < 100.0, "price {}", n(0));
    assert!((n(1) - 0.065).abs() < 1e-6, "yield round trip: {}", n(1));
    assert!(
        (n(2) - 100.0).abs() < 1e-6,
        "coupon == yield prices at par: {}",
        n(2)
    );
}

#[test]
fn modified_duration_is_macaulay_over_one_plus_periodic_yield() {
    let mut b = Builder::new();
    b.formula(
        (0, 0),
        "DURATION(DATE(2024,1,1),DATE(2030,1,1),0.06,0.08,2,0)",
    );
    b.formula(
        (1, 0),
        "MDURATION(DATE(2024,1,1),DATE(2030,1,1),0.06,0.08,2,0)",
    );
    let mut wb = b.build();
    recalculate(&mut wb);
    let (CellValue::Number(d), CellValue::Number(m)) = (value_at(&wb, 0, 0), value_at(&wb, 1, 0))
    else {
        panic!("expected numbers");
    };
    assert!(d > 4.0 && d < 6.0, "duration {d}");
    assert!((m - d / 1.04).abs() < 1e-9, "modified {m} vs {d}/1.04");
}

#[test]
fn maturity_instruments_accrue_from_issue() {
    let mut b = Builder::new();
    b.formula(
        (0, 0),
        "ACCRINTM(DATE(2024,1,1),DATE(2024,7,1),0.06,1000,0)",
    );
    b.formula(
        (1, 0),
        "PRICEDISC(DATE(2024,1,1),DATE(2025,1,1),0.05,100,0)",
    );
    b.formula((2, 0), "YIELDDISC(DATE(2024,1,1),DATE(2025,1,1),95,100,0)");
    b.formula(
        (3, 0),
        "PRICEMAT(DATE(2024,4,1),DATE(2025,1,1),DATE(2024,1,1),0.06,0.05,0)",
    );
    b.formula(
        (4, 0),
        "YIELDMAT(DATE(2024,4,1),DATE(2025,1,1),DATE(2024,1,1),0.06,A4,0)",
    );
    let mut wb = b.build();
    recalculate(&mut wb);
    let n = |r: u32| match value_at(&wb, r, 0) {
        CellValue::Number(v) => v,
        other => panic!("row {r}: {other:?}"),
    };
    assert!((n(0) - 30.0).abs() < 1e-9, "accrued {}", n(0));
    assert!((n(1) - 95.0).abs() < 1e-9, "price {}", n(1));
    assert!((n(2) - (100.0 / 95.0 - 1.0)).abs() < 1e-9, "yield {}", n(2));
    assert!((n(4) - 0.05).abs() < 1e-9, "yieldmat round trip: {}", n(4));
}

#[test]
fn volatile_functions_read_the_supplied_clock_and_seed() {
    let mut b = Builder::new();
    b.formula((0, 0), "TODAY()");
    b.formula((1, 0), "NOW()");
    b.formula((2, 0), "RAND()");
    b.formula((3, 0), "RAND()");
    b.formula((4, 0), "RANDBETWEEN(1,6)");
    let mut wb = b.build();
    wb.volatile_now = 45429.75;
    wb.volatile_seed = 12345;
    recalculate(&mut wb);

    let n = |wb: &Workbook, r: u32| match value_at(wb, r, 0) {
        CellValue::Number(v) => v,
        other => panic!("row {r}: {other:?}"),
    };
    assert_eq!(n(&wb, 0), 45429.0);
    assert!((n(&wb, 1) - 45429.75).abs() < 1e-9);
    assert_ne!(n(&wb, 2), n(&wb, 3));
    for r in [2, 3] {
        assert!(
            (0.0..1.0).contains(&n(&wb, r)),
            "RAND in range: {}",
            n(&wb, r)
        );
    }
    let die = n(&wb, 4);
    assert!(
        (1.0..=6.0).contains(&die) && die.fract() == 0.0,
        "die {die}"
    );

    let first = (n(&wb, 2), n(&wb, 3), die);
    recalculate(&mut wb);
    assert_eq!((n(&wb, 2), n(&wb, 3), n(&wb, 4)), first);

    wb.volatile_seed = 999;
    recalculate(&mut wb);
    assert_ne!(n(&wb, 2), first.0);
}

#[test]
fn datevalue_reads_text_as_typed_entry_does() {
    let mut b = Builder::new();
    b.formula((0, 0), "DATEVALUE(\"2024-05-17\")");
    b.formula((1, 0), "DATEVALUE(\"17-May-2024\")");
    b.formula((2, 0), "DATEVALUE(\"May 17, 2024\")");
    b.formula((3, 0), "DATEVALUE(\"03/04/2024\")");
    b.formula((4, 0), "DATEVALUE(\"2024-02-31\")");
    b.formula((5, 0), "TIMEVALUE(\"6:30 PM\")");
    b.formula((6, 0), "TIMEVALUE(\"12:00 AM\")");
    b.formula((7, 0), "TIMEVALUE(\"12:00 PM\")");
    let mut wb = b.build();
    recalculate(&mut wb);

    let same = value_at(&wb, 0, 0);
    assert_eq!(value_at(&wb, 1, 0), same, "ISO and D-MMM-YYYY agree");
    assert_eq!(value_at(&wb, 2, 0), same, "and MMM D, YYYY");
    assert_eq!(
        value_at(&wb, 3, 0),
        CellValue::Number(45355.0),
        "03/04/2024 is 4 March 2024, as typed entry reads it"
    );
    assert_eq!(
        value_at(&wb, 4, 0),
        CellValue::Error(crate::sheets::model::ErrorValue::Value),
        "31 February does not exist"
    );
    let t = |r: u32| match value_at(&wb, r, 0) {
        CellValue::Number(v) => v,
        other => panic!("{other:?}"),
    };
    assert!((t(5) - 18.5 / 24.0).abs() < 1e-9);
    assert_eq!(t(6), 0.0, "12 AM is midnight");
    assert!((t(7) - 0.5).abs() < 1e-9, "12 PM is noon");
}

#[test]
fn intl_weekend_mask_is_monday_origin() {
    let mut b = Builder::new();
    b.formula((0, 0), "NETWORKDAYS.INTL(DATE(2024,5,13),DATE(2024,5,19))");
    b.formula(
        (1, 0),
        "NETWORKDAYS.INTL(DATE(2024,5,13),DATE(2024,5,19),\"0000001\")",
    );
    b.formula(
        (2, 0),
        "NETWORKDAYS.INTL(DATE(2024,5,13),DATE(2024,5,19),11)",
    );
    b.formula(
        (3, 0),
        "NETWORKDAYS.INTL(DATE(2024,5,13),DATE(2024,5,19),7)",
    );
    b.formula((4, 0), "WORKDAY.INTL(DATE(2024,5,17),1,\"0000011\")");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(
        value_at(&wb, 0, 0),
        CellValue::Number(5.0),
        "default Sat+Sun"
    );
    assert_eq!(value_at(&wb, 1, 0), CellValue::Number(6.0));
    assert_eq!(
        value_at(&wb, 2, 0),
        CellValue::Number(6.0),
        "preset 11 == mask"
    );
    assert_eq!(value_at(&wb, 3, 0), CellValue::Number(5.0));
    let CellValue::Number(next) = value_at(&wb, 4, 0) else {
        panic!("expected a serial");
    };
    assert_eq!(
        next as i64,
        crate::sheets::eval::functions::ymd_to_serial_for_test(2024, 5, 20)
    );
}

#[test]
fn byte_text_functions_count_double_width_characters_as_two() {
    let mut b = Builder::new();
    b.text((0, 0), "日本語abc");
    b.formula((0, 1), "LEN(A1)");
    b.formula((1, 1), "LENB(A1)");
    b.formula((2, 1), "LEFTB(A1,4)");
    b.formula((3, 1), "RIGHTB(A1,3)");
    b.formula((4, 1), "MIDB(A1,3,4)");
    b.formula((5, 1), "FINDB(\"abc\",A1)");
    b.formula((6, 1), "REPLACEB(A1,1,6,\"X\")");
    b.formula((7, 1), "LEFTB(A1,3)");
    let mut wb = b.build();
    recalculate(&mut wb);

    let t = |r: u32| match value_at(&wb, r, 1) {
        CellValue::InlineString(id) | CellValue::SharedString(id) => {
            wb.strings.get(id).unwrap_or_default().to_owned()
        }
        CellValue::Number(n) => n.to_string(),
        other => panic!("row {r}: {other:?}"),
    };
    assert_eq!(t(0), "6", "LEN counts characters");
    assert_eq!(t(1), "9", "LENB counts bytes");
    assert_eq!(t(2), "日本", "two wide characters is four bytes");
    assert_eq!(t(3), "abc");
    assert_eq!(t(4), "本語", "from byte 3, four bytes");
    assert_eq!(t(5), "7", "the ASCII run starts at byte 7");
    assert_eq!(t(6), "Xabc", "six bytes replaced is three wide characters");
    assert_eq!(t(7), "日 ", "the half character becomes a space");
}

#[test]
fn byte_and_character_text_functions_agree_on_ascii() {
    let mut b = Builder::new();
    b.text((0, 0), "Hello, world");
    for (i, (a, bb)) in [
        ("LEN(A1)", "LENB(A1)"),
        ("LEFT(A1,5)", "LEFTB(A1,5)"),
        ("RIGHT(A1,5)", "RIGHTB(A1,5)"),
        ("MID(A1,4,3)", "MIDB(A1,4,3)"),
        ("FIND(\"world\",A1)", "FINDB(\"world\",A1)"),
        ("SEARCH(\"WORLD\",A1)", "SEARCHB(\"WORLD\",A1)"),
        ("REPLACE(A1,1,5,\"Bye\")", "REPLACEB(A1,1,5,\"Bye\")"),
    ]
    .iter()
    .enumerate()
    {
        b.formula((i as u32, 1), a);
        b.formula((i as u32, 2), bb);
    }
    let mut wb = b.build();
    recalculate(&mut wb);
    for r in 0..7u32 {
        assert_eq!(
            value_at(&wb, r, 1),
            value_at(&wb, r, 2),
            "row {r}: the byte variant must match its character twin on ASCII"
        );
    }
}

#[test]
fn width_conversion_is_reversible_and_leaves_the_rest_alone() {
    let mut b = Builder::new();
    b.text((0, 0), "AB1");
    b.text((1, 0), "ＡＢ１");
    b.text((2, 0), "日本語");
    b.formula((0, 1), "JIS(A1)");
    b.formula((1, 1), "ASC(A2)");
    b.formula((2, 1), "ASC(JIS(A1))");
    b.formula((3, 1), "ASC(A3)");
    let mut wb = b.build();
    recalculate(&mut wb);
    let t = |r: u32| match value_at(&wb, r, 1) {
        CellValue::InlineString(id) | CellValue::SharedString(id) => {
            wb.strings.get(id).unwrap_or_default().to_owned()
        }
        other => panic!("row {r}: {other:?}"),
    };
    assert_eq!(t(0), "ＡＢ１");
    assert_eq!(t(1), "AB1");
    assert_eq!(t(2), "AB1", "the pair round-trips");
    assert_eq!(t(3), "日本語", "no half-width form, so untouched");
}

#[test]
fn bessel_functions_match_reference_values() {
    let mut b = Builder::new();
    let cases = [
        ("BESSELJ(1.5,0)", 0.511_827_671_735_918),
        ("BESSELJ(1.5,1)", 0.557_936_507_910_100),
        ("BESSELJ(2.5,2)", 0.446_059_058_437_444),
        ("BESSELI(1.5,0)", 1.646_723_189_772_88),
        ("BESSELI(1.5,1)", 0.981_666_428_925_837),
        ("BESSELY(1.5,0)", 0.382_448_923_797_759),
        ("BESSELY(1.5,1)", -0.412_308_626_973_911),
        ("BESSELK(1.5,0)", 0.213_805_562_643_749),
        ("BESSELK(1.5,1)", 0.277_387_800_456_844),
    ];
    for (i, (formula, _)) in cases.iter().enumerate() {
        b.formula((i as u32, 0), formula);
    }
    b.formula((20, 0), "BESSELY(0,0)");
    b.formula((21, 0), "BESSELK(0,0)");
    b.formula((22, 0), "BESSELJ(-1,0)");
    let mut wb = b.build();
    recalculate(&mut wb);

    for (i, (formula, want)) in cases.iter().enumerate() {
        let got = match value_at(&wb, i as u32, 0) {
            CellValue::Number(n) => n,
            other => panic!("{formula}: {other:?}"),
        };
        assert!(
            (got - want).abs() < 1e-9,
            "{formula}: got {got}, want {want}"
        );
    }
    for r in [20, 21, 22] {
        assert_eq!(
            value_at(&wb, r, 0),
            CellValue::Error(crate::sheets::model::ErrorValue::Num),
            "row {r} is outside the domain"
        );
    }
}

#[test]
fn bahttext_handles_the_thai_irregular_forms() {
    let mut b = Builder::new();
    b.formula((0, 0), "BAHTTEXT(1)");
    b.formula((1, 0), "BAHTTEXT(10)");
    b.formula((2, 0), "BAHTTEXT(11)");
    b.formula((3, 0), "BAHTTEXT(21)");
    b.formula((4, 0), "BAHTTEXT(0)");
    b.formula((5, 0), "BAHTTEXT(1.25)");
    let mut wb = b.build();
    recalculate(&mut wb);
    let t = |r: u32| match value_at(&wb, r, 0) {
        CellValue::InlineString(id) | CellValue::SharedString(id) => {
            wb.strings.get(id).unwrap_or_default().to_owned()
        }
        other => panic!("row {r}: {other:?}"),
    };
    assert_eq!(t(0), "หนึ่งบาทถ้วน");
    assert_eq!(t(1), "สิบบาทถ้วน", "ten is สิบ, not หนึ่งสิบ");
    assert_eq!(t(2), "สิบเอ็ดบาทถ้วน", "eleven ends in เอ็ด");
    assert_eq!(t(3), "ยี่สิบเอ็ดบาทถ้วน", "twenty is ยี่สิบ");
    assert_eq!(t(4), "ศูนย์บาทถ้วน");
    assert_eq!(t(5), "หนึ่งบาทยี่สิบห้าสตางค์", "satang replace ถ้วน");
}

#[test]
fn every_dispatched_function_is_in_the_catalog() {
    const SOURCES: &[&str] = &[
        include_str!("functions/mod.rs"),
        include_str!("functions/aggregate.rs"),
        include_str!("functions/arrays.rs"),
        include_str!("functions/datetime.rs"),
        include_str!("functions/engineering.rs"),
        include_str!("functions/financial.rs"),
        include_str!("functions/info.rs"),
        include_str!("functions/lift.rs"),
        include_str!("functions/lookup.rs"),
        include_str!("functions/math.rs"),
        include_str!("functions/matrix.rs"),
        include_str!("functions/special.rs"),
        include_str!("functions/stats.rs"),
        include_str!("functions/text.rs"),
    ];
    let declared = SOURCES[0]
        .lines()
        .filter(|l| l.starts_with("mod ") && l.ends_with(';'))
        .count();
    assert_eq!(
        SOURCES.len(),
        declared + 1,
        "a function module was added without being scanned here, so everything \
         it dispatches would be invisible to this test"
    );
    let src: String = SOURCES.join("\n");
    let catalog: std::collections::HashSet<&str> = crate::sheets::eval::FUNCTIONS
        .iter()
        .map(|(n, _)| *n)
        .collect();

    let mut missing: Vec<String> = Vec::new();
    for line in src.lines() {
        let Some(arrow) = line.find("=>") else {
            continue;
        };
        let head = &line[..arrow];
        if !head.trim_start().starts_with('"') {
            continue;
        }
        for part in head.split('|') {
            let part = part.trim();
            let Some(name) = part.strip_prefix('"').and_then(|p| p.strip_suffix('"')) else {
                continue;
            };
            if name.len() < 2
                || !name
                    .chars()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '.')
            {
                continue;
            }
            if !catalog.contains(name) && !missing.iter().any(|m| m == name) {
                missing.push(name.to_owned());
            }
        }
    }
    missing.retain(|n| !matches!(n.as_str(), "MD" | "YD" | "YM"));
    assert!(
        missing.is_empty(),
        "dispatched but not in the catalog: {missing:?}"
    );
}

#[test]
fn vdb_switches_to_straight_line_unless_told_not_to() {
    let mut b = Builder::new();
    b.formula((0, 0), "VDB(10000,1000,5,0,5)");
    b.formula((1, 0), "VDB(10000,0,10,7,8)");
    b.formula((4, 0), "VDB(10000,0,10,7,8,2,TRUE)");
    b.formula((2, 0), "VDB(10000,1000,5,0,1)");
    b.formula((3, 0), "VDB(10000,1000,5,0,0.5)");
    let mut wb = b.build();
    recalculate(&mut wb);
    let n = |r: u32| match value_at(&wb, r, 0) {
        CellValue::Number(v) => v,
        other => panic!("row {r}: {other:?}"),
    };
    assert!(
        (n(0) - 9000.0).abs() < 1e-6,
        "full life reaches salvage: {}",
        n(0)
    );
    assert!(
        n(1) > n(4),
        "switching writes off more in a late period: {} vs {}",
        n(1),
        n(4)
    );
    assert!((n(2) - 4000.0).abs() < 1e-6, "first period: {}", n(2));
    assert!((n(3) - 2000.0).abs() < 1e-6, "half of it: {}", n(3));
}

#[test]
fn accrint_calc_method_moves_the_accrual_start() {
    let mut b = Builder::new();
    b.formula(
        (0, 0),
        "ACCRINT(DATE(2024,1,1),DATE(2024,7,1),DATE(2024,10,1),0.06,1000,2,0,TRUE)",
    );
    b.formula(
        (1, 0),
        "ACCRINT(DATE(2024,1,1),DATE(2024,7,1),DATE(2024,10,1),0.06,1000,2,0,FALSE)",
    );
    let mut wb = b.build();
    recalculate(&mut wb);
    let n = |r: u32| match value_at(&wb, r, 0) {
        CellValue::Number(v) => v,
        other => panic!("row {r}: {other:?}"),
    };
    assert!((n(0) - 45.0).abs() < 1e-9, "from issue: {}", n(0));
    assert!((n(1) - 15.0).abs() < 1e-9, "from first interest: {}", n(1));
}

#[test]
fn french_depreciation_prorates_the_first_period() {
    let mut b = Builder::new();
    b.formula(
        (0, 0),
        "AMORLINC(2400,DATE(2024,8,19),DATE(2024,12,31),300,0,0.15,1)",
    );
    b.formula(
        (1, 0),
        "AMORLINC(2400,DATE(2024,8,19),DATE(2024,12,31),300,1,0.15,1)",
    );
    b.formula(
        (2, 0),
        "AMORDEGRC(2400,DATE(2024,8,19),DATE(2024,12,31),300,0,0.15,1)",
    );
    let mut wb = b.build();
    recalculate(&mut wb);
    let n = |r: u32| match value_at(&wb, r, 0) {
        CellValue::Number(v) => v,
        other => panic!("row {r}: {other:?}"),
    };
    assert!(
        n(0) > 0.0 && n(0) < 360.0,
        "first period is partial: {}",
        n(0)
    );
    assert!(
        (n(1) - 360.0).abs() < 1.0,
        "a full period follows: {}",
        n(1)
    );
    assert!(
        n(2) > n(0),
        "degressive exceeds linear: {} vs {}",
        n(2),
        n(0)
    );
}

#[test]
fn cell_reports_on_the_reference_not_the_value() {
    let mut b = Builder::new();
    b.number((4, 2), 42.0);
    b.text((5, 2), "hello");
    b.formula((0, 0), "CELL(\"address\",C5)");
    b.formula((1, 0), "CELL(\"row\",C5)");
    b.formula((2, 0), "CELL(\"col\",C5)");
    b.formula((3, 0), "CELL(\"type\",C5)");
    b.formula((4, 0), "CELL(\"type\",C6)");
    b.formula((5, 0), "CELL(\"type\",C9)");
    b.formula((6, 0), "CELL(\"contents\",C5)");
    b.formula((7, 0), "CELL(\"protect\",C5)");
    b.formula((8, 0), "CELL(\"filename\",C5)");
    let mut wb = b.build();
    recalculate(&mut wb);

    let t = |r: u32| match value_at(&wb, r, 0) {
        CellValue::InlineString(id) | CellValue::SharedString(id) => {
            wb.strings.get(id).unwrap_or_default().to_owned()
        }
        CellValue::Number(n) => n.to_string(),
        other => format!("{other:?}"),
    };
    assert_eq!(t(0), "$C$5");
    assert_eq!(t(1), "5");
    assert_eq!(t(2), "3");
    assert_eq!(t(3), "v", "a number is a value");
    assert_eq!(t(4), "l", "text is a label");
    assert_eq!(t(5), "b", "an empty cell is blank");
    assert_eq!(t(6), "42");
    assert_eq!(t(7), "1");
    assert_eq!(
        value_at(&wb, 8, 0),
        CellValue::Error(crate::sheets::model::ErrorValue::Na)
    );
}

#[test]
fn info_declines_what_it_cannot_know() {
    let mut b = Builder::new();
    b.formula((0, 0), "INFO(\"recalc\")");
    b.formula((1, 0), "INFO(\"directory\")");
    b.formula((2, 0), "INFO(\"numfile\")");
    b.formula((3, 0), "INFO(\"nonsense\")");
    let mut wb = b.build();
    recalculate(&mut wb);
    let (CellValue::InlineString(id) | CellValue::SharedString(id)) = value_at(&wb, 0, 0) else {
        panic!("expected text");
    };
    assert_eq!(wb.strings.get(id).unwrap_or_default(), "Automatic");
    for r in [1, 2] {
        assert_eq!(
            value_at(&wb, r, 0),
            CellValue::Error(crate::sheets::model::ErrorValue::Na),
            "row {r} is unknowable here, not guessable"
        );
    }
    assert_eq!(
        value_at(&wb, 3, 0),
        CellValue::Error(crate::sheets::model::ErrorValue::Value),
        "an unrecognised type is a mistake, not an unknown"
    );
}

#[test]
fn convert_crosses_units_within_a_category_only() {
    let mut b = Builder::new();
    b.formula((0, 0), "CONVERT(1,\"lbm\",\"kg\")");
    b.formula((1, 0), "CONVERT(1,\"mi\",\"m\")");
    b.formula((2, 0), "CONVERT(1,\"day\",\"hr\")");
    b.formula((3, 0), "CONVERT(1,\"gal\",\"l\")");
    b.formula((4, 0), "CONVERT(1024,\"byte\",\"bit\")");
    b.formula((5, 0), "CONVERT(1,\"km\",\"m\")");
    b.formula((6, 0), "CONVERT(1,\"m\",\"cm\")");
    b.formula((7, 0), "CONVERT(1,\"kg\",\"m\")");
    b.formula((8, 0), "CONVERT(1,\"kg\",\"nonsense\")");
    let mut wb = b.build();
    recalculate(&mut wb);
    let n = |r: u32| match value_at(&wb, r, 0) {
        CellValue::Number(v) => v,
        other => panic!("row {r}: {other:?}"),
    };
    assert!((n(0) - 0.45359237).abs() < 1e-12);
    assert!((n(1) - 1609.344).abs() < 1e-9);
    assert!((n(2) - 24.0).abs() < 1e-12);
    assert!((n(3) - 3.785411784).abs() < 1e-12);
    assert!((n(4) - 8192.0).abs() < 1e-9);
    assert!((n(5) - 1000.0).abs() < 1e-9, "kilo prefix: {}", n(5));
    assert!(
        (n(6) - 100.0).abs() < 1e-9,
        "m is metres, not milli: {}",
        n(6)
    );
    for r in [7, 8] {
        assert_eq!(
            value_at(&wb, r, 0),
            CellValue::Error(crate::sheets::model::ErrorValue::Na),
            "row {r}"
        );
    }
}

#[test]
fn convert_handles_temperature_offsets() {
    let mut b = Builder::new();
    b.formula((0, 0), "CONVERT(0,\"C\",\"F\")");
    b.formula((1, 0), "CONVERT(100,\"C\",\"F\")");
    b.formula((2, 0), "CONVERT(-40,\"C\",\"F\")");
    b.formula((3, 0), "CONVERT(0,\"C\",\"K\")");
    b.formula((4, 0), "CONVERT(212,\"F\",\"C\")");
    b.formula((5, 0), "CONVERT(0,\"C\",\"m\")");
    let mut wb = b.build();
    recalculate(&mut wb);
    let n = |r: u32| match value_at(&wb, r, 0) {
        CellValue::Number(v) => v,
        other => panic!("row {r}: {other:?}"),
    };
    assert!((n(0) - 32.0).abs() < 1e-9, "freezing: {}", n(0));
    assert!((n(1) - 212.0).abs() < 1e-9, "boiling: {}", n(1));
    assert!(
        (n(2) + 40.0).abs() < 1e-9,
        "the scales cross at -40: {}",
        n(2)
    );
    assert!((n(3) - 273.15).abs() < 1e-9);
    assert!((n(4) - 100.0).abs() < 1e-9);
    assert_eq!(
        value_at(&wb, 5, 0),
        CellValue::Error(crate::sheets::model::ErrorValue::Na)
    );
}

#[test]
fn an_odd_period_that_is_regular_prices_like_an_ordinary_bond() {
    let mut b = Builder::new();
    b.formula(
        (0, 0),
        "ODDLPRICE(DATE(2024,8,15),DATE(2025,2,15),DATE(2024,8,15),0.06,0.06,100,2,0)",
    );
    let mut wb = b.build();
    recalculate(&mut wb);
    let CellValue::Number(p) = value_at(&wb, 0, 0) else {
        panic!("expected a price: {:?}", value_at(&wb, 0, 0));
    };
    assert!(
        (p - 100.0).abs() < 1e-6,
        "coupon equal to yield prices at par: {p}"
    );
}

#[test]
fn odd_bond_yields_invert_their_prices() {
    let mut b = Builder::new();
    b.formula(
        (0, 0),
        "ODDLPRICE(DATE(2024,8,15),DATE(2025,2,15),DATE(2024,5,15),0.06,0.075,100,2,0)",
    );
    b.formula(
        (1, 0),
        "ODDLYIELD(DATE(2024,8,15),DATE(2025,2,15),DATE(2024,5,15),0.06,A1,100,2,0)",
    );
    b.formula(
        (2, 0),
        "ODDFPRICE(DATE(2024,3,1),DATE(2029,1,1),DATE(2024,1,1),DATE(2024,7,1),0.06,0.07,100,2,0)",
    );
    b.formula(
        (3, 0),
        "ODDFYIELD(DATE(2024,3,1),DATE(2029,1,1),DATE(2024,1,1),DATE(2024,7,1),0.06,A3,100,2,0)",
    );
    let mut wb = b.build();
    recalculate(&mut wb);
    let n = |r: u32| match value_at(&wb, r, 0) {
        CellValue::Number(v) => v,
        other => panic!("row {r}: {other:?}"),
    };
    assert!(n(0) > 50.0 && n(0) < 150.0, "a plausible price: {}", n(0));
    assert!((n(1) - 0.075).abs() < 1e-6, "ODDLYIELD inverts: {}", n(1));
    assert!(n(2) > 50.0 && n(2) < 150.0, "a plausible price: {}", n(2));
    assert!((n(3) - 0.07).abs() < 1e-6, "ODDFYIELD inverts: {}", n(3));
}

#[test]
fn mdeterm_computes_determinants_and_detects_singularity() {
    let mut b = Builder::new();
    b.number((0, 0), 2.0)
        .number((0, 1), -1.0)
        .number((0, 2), 0.0);
    b.number((1, 0), -1.0)
        .number((1, 1), 2.0)
        .number((1, 2), -1.0);
    b.number((2, 0), 0.0)
        .number((2, 1), -1.0)
        .number((2, 2), 2.0);
    b.number((4, 0), 1.0).number((4, 1), 2.0);
    b.number((5, 0), 2.0).number((5, 1), 4.0);
    b.number((7, 0), 0.0).number((7, 1), 1.0);
    b.number((8, 0), 1.0).number((8, 1), 0.0);

    b.formula((0, 4), "MDETERM(A1:C3)");
    b.formula((1, 4), "MDETERM(A5:B6)");
    b.formula((2, 4), "MDETERM(A8:B9)");
    b.formula((3, 4), "MDETERM(A1:B3)");
    let mut wb = b.build();
    recalculate(&mut wb);
    let n = |r: u32| match value_at(&wb, r, 4) {
        CellValue::Number(v) => v,
        other => panic!("row {r}: {other:?}"),
    };
    assert!((n(0) - 4.0).abs() < 1e-9, "3x3 determinant: {}", n(0));
    assert!(n(1).abs() < 1e-9, "a singular matrix is zero: {}", n(1));
    assert!(
        (n(2) + 1.0).abs() < 1e-9,
        "the row swap flips the sign: {}",
        n(2)
    );
    assert_eq!(
        value_at(&wb, 3, 4),
        CellValue::Error(crate::sheets::model::ErrorValue::Value),
        "a non-square array has no determinant"
    );
}

#[test]
fn an_array_result_spills_into_its_neighbours() {
    use crate::sheets::model::CellFlags;
    let mut b = Builder::new();
    b.number((0, 0), 1.0).number((0, 1), 2.0);
    b.number((1, 0), 3.0).number((1, 1), 4.0);
    b.formula((0, 4), "TRANSPOSE(A1:B2)");
    let mut wb = b.build();
    recalculate(&mut wb);

    assert_eq!(value_at(&wb, 0, 4), CellValue::Number(1.0));
    assert_eq!(value_at(&wb, 0, 5), CellValue::Number(3.0));
    assert_eq!(value_at(&wb, 1, 4), CellValue::Number(2.0));
    assert_eq!(value_at(&wb, 1, 5), CellValue::Number(4.0));

    let flags = |r: u32, c: u32| {
        wb.sheets[0]
            .cells
            .get(CellRef::new(r, c))
            .map(|cell| cell.flags)
            .unwrap_or_default()
    };
    assert!(flags(0, 4).contains(CellFlags::SPILL_ANCHOR), "the anchor");
    assert!(flags(0, 5).contains(CellFlags::SPILL_CHILD), "a child");
    assert!(
        !flags(0, 5).contains(CellFlags::SPILL_ANCHOR),
        "a child is not an anchor"
    );
}

#[test]
fn a_blocked_spill_is_an_error_and_writes_nothing() {
    let mut b = Builder::new();
    b.number((0, 0), 1.0).number((0, 1), 2.0);
    b.number((1, 0), 3.0).number((1, 1), 4.0);
    b.formula((0, 4), "TRANSPOSE(A1:B2)");
    b.text((1, 5), "mine");
    let mut wb = b.build();
    recalculate(&mut wb);

    assert_eq!(
        value_at(&wb, 0, 4),
        CellValue::Error(crate::sheets::model::ErrorValue::Spill)
    );
    let (CellValue::InlineString(id) | CellValue::SharedString(id)) = value_at(&wb, 1, 5) else {
        panic!("the blocking value must survive");
    };
    assert_eq!(wb.strings.get(id).unwrap_or_default(), "mine");
}

#[test]
fn a_shrinking_spill_releases_the_cells_it_vacates() {
    let mut b = Builder::new();
    for r in 0..3u32 {
        b.number((r, 0), (r + 1) as f64);
    }
    b.formula((0, 4), "TRANSPOSE(A1:A3)");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(value_at(&wb, 0, 6), CellValue::Number(3.0));

    let expr = parse("TRANSPOSE(A1:A2)").unwrap();
    let handle = wb.store_formula_at(expr, Origin::at(0, 4));
    let mut cell = wb.sheets[0].cells.get(CellRef::new(0, 4)).unwrap().clone();
    cell.formula = Some(handle);
    wb.sheets[0].cells.set(CellRef::new(0, 4), cell);
    recalculate(&mut wb);

    assert_eq!(value_at(&wb, 0, 5), CellValue::Number(2.0));
    assert_eq!(
        value_at(&wb, 0, 6),
        CellValue::Empty,
        "the vacated cell must not keep its old value"
    );
}

#[test]
fn matrix_functions_satisfy_their_identities() {
    let mut b = Builder::new();
    b.number((0, 0), 4.0).number((0, 1), 7.0);
    b.number((1, 0), 2.0).number((1, 1), 6.0);
    b.formula((0, 4), "MINVERSE(A1:B2)");
    b.formula((4, 4), "MMULT(A1:B2,E1:F2)");
    b.number((0, 8), 1.0)
        .number((1, 8), 5.0)
        .number((2, 8), 9.0);
    b.number((0, 9), 3.0).number((1, 9), 6.0);
    b.formula((0, 10), "FREQUENCY(I1:I3,J1:J2)");
    let mut wb = b.build();
    recalculate(&mut wb);

    let n = |r: u32, c: u32| match value_at(&wb, r, c) {
        CellValue::Number(v) => v,
        other => panic!("({r},{c}): {other:?}"),
    };
    assert!((n(4, 4) - 1.0).abs() < 1e-9, "{}", n(4, 4));
    assert!(n(4, 5).abs() < 1e-9);
    assert!(n(5, 4).abs() < 1e-9);
    assert!((n(5, 5) - 1.0).abs() < 1e-9);
    assert_eq!((n(0, 10), n(1, 10), n(2, 10)), (1.0, 1.0, 1.0));
}

#[test]
fn linest_recovers_an_exact_line() {
    let mut b = Builder::new();
    for i in 0..5u32 {
        b.number((i, 0), (i + 1) as f64);
        b.number((i, 1), 3.0 * (i + 1) as f64 + 2.0);
    }
    b.formula((0, 3), "LINEST(B1:B5,A1:A5)");
    b.formula((0, 6), "TREND(B1:B5,A1:A5,A1:A5)");
    let mut wb = b.build();
    recalculate(&mut wb);

    let n = |r: u32, c: u32| match value_at(&wb, r, c) {
        CellValue::Number(v) => v,
        other => panic!("({r},{c}): {other:?}"),
    };
    assert!((n(0, 3) - 3.0).abs() < 1e-9, "slope {}", n(0, 3));
    assert!((n(0, 4) - 2.0).abs() < 1e-9, "intercept {}", n(0, 4));
    for i in 0..5u32 {
        let want = 3.0 * (i + 1) as f64 + 2.0;
        assert!(
            (n(i, 6) - want).abs() < 1e-9,
            "TREND at {i}: {} want {want}",
            n(i, 6)
        );
    }
}

#[test]
fn logest_recovers_an_exact_exponential() {
    let mut b = Builder::new();
    for i in 0..4u32 {
        let x = (i + 1) as f64;
        b.number((i, 0), x);
        b.number((i, 1), 2.0 * 3.0f64.powf(x));
    }
    b.formula((0, 3), "LOGEST(B1:B4,A1:A4)");
    b.formula((0, 6), "GROWTH(B1:B4,A1:A4,A1:A4)");
    b.number((0, 9), 1.0).number((1, 9), 0.0);
    b.number((0, 10), 1.0).number((1, 10), 2.0);
    b.formula((5, 3), "LOGEST(J1:J2,K1:K2)");
    let mut wb = b.build();
    recalculate(&mut wb);

    let n = |r: u32, c: u32| match value_at(&wb, r, c) {
        CellValue::Number(v) => v,
        other => panic!("({r},{c}): {other:?}"),
    };
    assert!((n(0, 3) - 3.0).abs() < 1e-9, "base {}", n(0, 3));
    assert!((n(0, 4) - 2.0).abs() < 1e-9, "coefficient {}", n(0, 4));
    for i in 0..4u32 {
        let want = 2.0 * 3.0f64.powf((i + 1) as f64);
        assert!((n(i, 6) - want).abs() < 1e-6, "GROWTH at {i}: {}", n(i, 6));
    }
    assert_eq!(
        value_at(&wb, 5, 3),
        CellValue::Error(crate::sheets::model::ErrorValue::Num),
        "a non-positive y has no logarithm"
    );
}

#[test]
fn linest_statistics_block_and_forced_intercept() {
    let mut b = Builder::new();
    for i in 0..5u32 {
        let x = (i + 1) as f64;
        b.number((i, 0), x);
        b.number((i, 1), 3.0 * x + 2.0);
    }
    b.formula((0, 3), "LINEST(B1:B5,A1:A5,TRUE,TRUE)");
    b.formula((10, 3), "LINEST(B1:B5,A1:A5,FALSE)");
    let mut wb = b.build();
    recalculate(&mut wb);

    let n = |r: u32, c: u32| match value_at(&wb, r, c) {
        CellValue::Number(v) => v,
        other => panic!("({r},{c}): {other:?}"),
    };
    assert!((n(0, 3) - 3.0).abs() < 1e-9);
    assert!(
        (n(2, 3) - 1.0).abs() < 1e-9,
        "R² of an exact fit: {}",
        n(2, 3)
    );
    assert!(n(2, 4).abs() < 1e-9, "no residual error: {}", n(2, 4));
    assert!((n(3, 4) - 3.0).abs() < 1e-9, "df {}", n(3, 4));
    assert!(n(10, 4).abs() < 1e-12, "forced intercept {}", n(10, 4));
    assert!(n(10, 3) > 3.0, "and the slope absorbs it: {}", n(10, 3));
}

#[test]
fn xlookup_searches_both_directions_and_returns_rows() {
    let mut b = Builder::new();
    for (i, (name, qty, price)) in [("Ann", 3.0, 1.5), ("Bob", 5.0, 2.5), ("Cid", 7.0, 3.5)]
        .iter()
        .enumerate()
    {
        let r = i as u32;
        b.text((r, 1), name)
            .number((r, 2), *qty)
            .number((r, 3), *price);
    }
    b.formula((0, 6), "XLOOKUP(\"Bob\",B1:B3,C1:C3)");
    b.formula((2, 6), "XLOOKUP(\"Cid\",B1:B3,C1:D3)");
    b.formula((5, 6), "XLOOKUP(\"Zoe\",B1:B3,C1:C3,\"none\")");
    b.formula((6, 6), "XLOOKUP(\"Zoe\",B1:B3,C1:C3)");
    b.formula((7, 6), "XMATCH(\"Cid\",B1:B3)");
    let mut wb = b.build();
    recalculate(&mut wb);

    assert_eq!(value_at(&wb, 0, 6), CellValue::Number(5.0));
    assert_eq!(value_at(&wb, 2, 6), CellValue::Number(7.0));
    assert_eq!(
        value_at(&wb, 2, 7),
        CellValue::Number(3.5),
        "spilled second column"
    );
    let (CellValue::InlineString(id) | CellValue::SharedString(id)) = value_at(&wb, 5, 6) else {
        panic!("expected the if_not_found text");
    };
    assert_eq!(wb.strings.get(id).unwrap_or_default(), "none");
    assert_eq!(
        value_at(&wb, 6, 6),
        CellValue::Error(crate::sheets::model::ErrorValue::Na),
        "no if_not_found means #N/A"
    );
    assert_eq!(value_at(&wb, 7, 6), CellValue::Number(3.0));
}

#[test]
fn xlookup_approximate_modes_take_the_nearest() {
    let mut b = Builder::new();
    for (i, v) in [10.0, 20.0, 30.0, 40.0].iter().enumerate() {
        b.number((i as u32, 0), *v);
    }
    b.formula((0, 2), "XLOOKUP(25,A1:A4,A1:A4,,-1)");
    b.formula((1, 2), "XLOOKUP(25,A1:A4,A1:A4,,1)");
    b.formula((2, 2), "XLOOKUP(30,A1:A4,A1:A4,,-1)");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(value_at(&wb, 0, 2), CellValue::Number(20.0));
    assert_eq!(value_at(&wb, 1, 2), CellValue::Number(30.0));
    assert_eq!(value_at(&wb, 2, 2), CellValue::Number(30.0));
}

#[test]
fn the_dynamic_array_core_filters_sorts_and_generates() {
    let mut b = Builder::new();
    for (i, (name, qty)) in [("Ann", 3.0), ("Bob", 9.0), ("Cid", 5.0), ("Ann", 3.0)]
        .iter()
        .enumerate()
    {
        b.text((i as u32, 0), name).number((i as u32, 1), *qty);
    }
    b.formula((0, 3), "FILTER(A1:B4,B1:B4>4)");
    b.formula((0, 6), "UNIQUE(A1:A4)");
    b.formula((0, 8), "SORT(B1:B4,1,-1)");
    b.formula((0, 10), "SEQUENCE(3,2,10,5)");
    b.formula((10, 3), "FILTER(A1:B4,B1:B4>100)");
    let mut wb = b.build();
    recalculate(&mut wb);

    assert_eq!(value_at(&wb, 0, 4), CellValue::Number(9.0), "Bob's qty");
    assert_eq!(value_at(&wb, 1, 4), CellValue::Number(5.0), "Cid's qty");
    let text = |r: u32, c: u32| match value_at(&wb, r, c) {
        CellValue::InlineString(id) | CellValue::SharedString(id) => {
            wb.strings.get(id).unwrap_or_default().to_owned()
        }
        other => panic!("({r},{c}): {other:?}"),
    };
    assert_eq!(
        (text(0, 6), text(1, 6), text(2, 6)),
        ("Ann".into(), "Bob".into(), "Cid".into())
    );
    assert_eq!(value_at(&wb, 0, 8), CellValue::Number(9.0));
    assert_eq!(value_at(&wb, 3, 8), CellValue::Number(3.0));
    assert_eq!(value_at(&wb, 0, 10), CellValue::Number(10.0));
    assert_eq!(value_at(&wb, 0, 11), CellValue::Number(15.0));
    assert_eq!(value_at(&wb, 2, 11), CellValue::Number(35.0));
    assert_eq!(
        value_at(&wb, 10, 3),
        CellValue::Error(crate::sheets::model::ErrorValue::Calc)
    );
}

#[test]
fn maxifs_and_minifs_of_no_matches_are_zero() {
    let mut b = Builder::new();
    for (i, (region, v)) in [("W", 10.0), ("E", 20.0), ("W", 30.0)].iter().enumerate() {
        b.text((i as u32, 0), region).number((i as u32, 1), *v);
    }
    b.formula((0, 3), "MAXIFS(B1:B3,A1:A3,\"W\")");
    b.formula((1, 3), "MINIFS(B1:B3,A1:A3,\"W\")");
    b.formula((2, 3), "MAXIFS(B1:B3,A1:A3,\"Z\")");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(value_at(&wb, 0, 3), CellValue::Number(30.0));
    assert_eq!(value_at(&wb, 1, 3), CellValue::Number(10.0));
    assert_eq!(value_at(&wb, 2, 3), CellValue::Number(0.0));
}

#[test]
fn let_binds_in_order_and_shadows() {
    let mut b = Builder::new();
    b.number((0, 0), 10.0);
    b.formula((0, 2), "LET(x,A1,y,x*2,x+y)");
    b.formula((1, 2), "LET(x,1,LET(x,x+1,x))");
    b.formula((2, 2), "LET(Rng,7,Rng)");
    b.formula((3, 2), "LET(x,1)");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(value_at(&wb, 0, 2), CellValue::Number(30.0));
    assert_eq!(value_at(&wb, 1, 2), CellValue::Number(2.0));
    assert_eq!(value_at(&wb, 2, 2), CellValue::Number(7.0));
    assert_eq!(
        value_at(&wb, 3, 2),
        CellValue::Error(crate::sheets::model::ErrorValue::Value)
    );
}

#[test]
fn lambda_applies_inline_and_by_name() {
    use crate::sheets::formula::parse;
    let mut b = Builder::new();
    b.formula((0, 0), "LAMBDA(x,x*2)(21)");
    b.formula((1, 0), "DOUBLE(5)");
    b.formula((2, 0), "FACT2(5)");
    b.formula((3, 0), "DOUBLE(1,2)");
    b.formula((4, 0), "LAMBDA(x,x)");
    b.formula((5, 0), "LAMBDA(x,LAMBDA(y,x+y))(3)(4)");
    let mut wb = b.build();
    for (name, text) in [
        ("DOUBLE", "LAMBDA(n,n*2)"),
        ("FACT2", "LAMBDA(n,IF(n<=1,1,n*FACT2(n-1)))"),
    ] {
        wb.defined_names.push(crate::sheets::model::DefinedName {
            name: name.to_owned(),
            sheet: None,
            formula: parse(text).unwrap(),
            comment: None,
            attributes: Default::default(),
        });
    }
    recalculate(&mut wb);

    assert_eq!(value_at(&wb, 0, 0), CellValue::Number(42.0));
    assert_eq!(value_at(&wb, 1, 0), CellValue::Number(10.0));
    assert_eq!(value_at(&wb, 2, 0), CellValue::Number(120.0));
    assert_eq!(
        value_at(&wb, 3, 0),
        CellValue::Error(crate::sheets::model::ErrorValue::Value)
    );
    assert_eq!(
        value_at(&wb, 4, 0),
        CellValue::Error(crate::sheets::model::ErrorValue::Calc)
    );
    assert_eq!(value_at(&wb, 5, 0), CellValue::Number(7.0));
}

#[test]
fn runaway_recursion_is_an_error_not_a_crash() {
    use crate::sheets::formula::parse;
    let mut b = Builder::new();
    b.formula((0, 0), "FOREVER(1)");
    let mut wb = b.build();
    wb.defined_names.push(crate::sheets::model::DefinedName {
        name: "FOREVER".to_owned(),
        sheet: None,
        formula: parse("LAMBDA(n,FOREVER(n+1))").unwrap(),
        comment: None,
        attributes: Default::default(),
    });
    recalculate(&mut wb);
    assert_eq!(
        value_at(&wb, 0, 0),
        CellValue::Error(crate::sheets::model::ErrorValue::Num)
    );
}

#[test]
fn a_lambda_cannot_take_over_a_builtin_name() {
    use crate::sheets::formula::parse;
    let mut b = Builder::new();
    b.number((0, 0), 2.0).number((1, 0), 3.0);
    b.formula((0, 2), "SUM(A1:A2)");
    let mut wb = b.build();
    wb.defined_names.push(crate::sheets::model::DefinedName {
        name: "SUM".to_owned(),
        sheet: None,
        formula: parse("LAMBDA(x,999)").unwrap(),
        comment: None,
        attributes: Default::default(),
    });
    recalculate(&mut wb);
    assert_eq!(value_at(&wb, 0, 2), CellValue::Number(5.0));
}

#[test]
fn lambda_helpers_map_reduce_and_scan() {
    let mut b = Builder::new();
    for i in 0..4u32 {
        b.number((i, 0), (i + 1) as f64);
    }
    b.formula((0, 2), "MAP(A1:A4,LAMBDA(v,v*10))");
    b.formula((0, 4), "REDUCE(0,A1:A4,LAMBDA(acc,v,acc+v))");
    b.formula((0, 6), "SCAN(0,A1:A4,LAMBDA(acc,v,acc+v))");
    b.formula((0, 8), "MAKEARRAY(2,2,LAMBDA(r,c,r*10+c))");
    let mut wb = b.build();
    recalculate(&mut wb);
    let n = |r: u32, c: u32| match value_at(&wb, r, c) {
        CellValue::Number(v) => v,
        other => panic!("({r},{c}): {other:?}"),
    };
    assert_eq!((n(0, 2), n(3, 2)), (10.0, 40.0));
    assert_eq!(n(0, 4), 10.0, "REDUCE gives the final accumulator");
    assert_eq!(
        (n(0, 6), n(1, 6), n(3, 6)),
        (1.0, 3.0, 10.0),
        "SCAN gives each"
    );
    assert_eq!(
        (n(0, 8), n(0, 9), n(1, 8), n(1, 9)),
        (11.0, 12.0, 21.0, 22.0)
    );
}

#[test]
fn byrow_and_bycol_pass_slices() {
    let mut b = Builder::new();
    b.number((0, 0), 1.0).number((0, 1), 2.0);
    b.number((1, 0), 3.0).number((1, 1), 4.0);
    b.formula((0, 3), "BYROW(A1:B2,LAMBDA(r,SUM(r)))");
    b.formula((4, 3), "BYCOL(A1:B2,LAMBDA(c,SUM(c)))");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(value_at(&wb, 0, 3), CellValue::Number(3.0));
    assert_eq!(value_at(&wb, 1, 3), CellValue::Number(7.0));
    assert_eq!(value_at(&wb, 4, 3), CellValue::Number(4.0));
    assert_eq!(value_at(&wb, 4, 4), CellValue::Number(6.0));
}

#[test]
fn a_spill_is_not_blocked_by_its_own_previous_output() {
    let mut b = Builder::new();
    for i in 0..4u32 {
        b.number((i, 0), (i + 1) as f64);
    }
    b.formula((0, 2), "TRANSPOSE(A1:A4)");
    let mut wb = b.build();
    recalculate(&mut wb);
    assert_eq!(value_at(&wb, 0, 5), CellValue::Number(4.0));

    wb.sheets[0]
        .cells
        .set(CellRef::new(20, 20), Cell::value(CellValue::Number(1.0)));
    recalculate_incremental(&mut wb, &[(0, CellRef::new(20, 20))]);
    assert_eq!(
        value_at(&wb, 0, 2),
        CellValue::Number(1.0),
        "the anchor must not have turned itself into #SPILL!"
    );
    assert_eq!(value_at(&wb, 0, 5), CellValue::Number(4.0));

    wb.sheets[0]
        .cells
        .set(CellRef::new(0, 4), Cell::value(CellValue::Number(99.0)));
    recalculate(&mut wb);
    assert_eq!(
        value_at(&wb, 0, 2),
        CellValue::Error(crate::sheets::model::ErrorValue::Spill)
    );
    assert_eq!(value_at(&wb, 0, 4), CellValue::Number(99.0), "untouched");
}

mod iterative {
    use crate::sheets::formula::parse;
    use crate::sheets::model::{Cell, CellRef, CellValue, Id, Sheet, SheetId, Workbook};

    use crate::sheets::eval::recalculate;

    fn self_incrementing(settings: &[(&str, &str)]) -> Workbook {
        let mut wb = Workbook::new(Id::from_parts(1, 1));
        for (k, v) in settings {
            wb.settings.calc.insert((*k).to_owned(), (*v).to_owned());
        }
        let handle = wb.store_formula(parse("A1+1").unwrap());
        let mut sheet = Sheet::new(SheetId(Id::from_parts(2, 1)), "S");
        sheet.cells.set(
            CellRef::new(0, 0),
            Cell {
                formula: Some(handle),
                ..Cell::default()
            },
        );
        wb.sheets.push(sheet);
        wb
    }

    fn value(wb: &Workbook) -> CellValue {
        wb.sheets[0]
            .cells
            .get(CellRef::new(0, 0))
            .unwrap()
            .value
            .clone()
    }

    #[test]
    fn without_iteration_a_loop_is_still_an_error() {
        let mut wb = self_incrementing(&[]);
        recalculate(&mut wb);
        assert_eq!(
            value(&wb),
            CellValue::Error(crate::sheets::model::ErrorValue::Ref)
        );
    }

    #[test]
    fn with_iteration_the_loop_runs_the_number_of_passes_asked_for() {
        let mut wb = self_incrementing(&[("iterate", "1"), ("iterateCount", "5")]);
        recalculate(&mut wb);
        assert_eq!(value(&wb), CellValue::Number(5.0));
    }

    #[test]
    fn a_converging_loop_stops_early_rather_than_running_the_full_count() {
        let mut wb = Workbook::new(Id::from_parts(1, 1));
        wb.settings.calc.insert("iterate".into(), "1".into());
        wb.settings.calc.insert("iterateCount".into(), "100".into());
        wb.settings.calc.insert("iterateDelta".into(), "0.5".into());
        let handle = wb.store_formula(parse("(A1+10)/2").unwrap());
        let mut sheet = Sheet::new(SheetId(Id::from_parts(2, 1)), "S");
        sheet.cells.set(
            CellRef::new(0, 0),
            Cell {
                formula: Some(handle),
                ..Cell::default()
            },
        );
        wb.sheets.push(sheet);
        recalculate(&mut wb);

        let CellValue::Number(n) = value(&wb) else {
            panic!("expected a number, got {:?}", value(&wb));
        };
        assert!(n > 9.0 && n < 10.0, "stopped short of the cap at {n}");
    }

    #[test]
    fn a_zero_iteration_count_does_not_hang() {
        let mut wb = self_incrementing(&[("iterate", "1"), ("iterateCount", "0")]);
        recalculate(&mut wb);
        assert!(matches!(value(&wb), CellValue::Number(_)));
    }

    #[test]
    fn the_settings_are_read_from_the_file_and_default_to_excels() {
        use crate::sheets::model::WorkbookSettings;

        let mut settings = WorkbookSettings::default();
        assert!(!settings.iteration().enabled, "off unless the file says so");

        settings.calc.insert("iterate".into(), "1".into());
        let it = settings.iteration();
        assert!(it.enabled);
        assert_eq!(it.max_count, 100, "Excel's default");
        assert!((it.max_change - 0.001).abs() < f64::EPSILON);

        settings.calc.insert("iterateCount".into(), "lots".into());
        assert_eq!(settings.iteration().max_count, 100);
    }

    #[test]
    fn iteration_does_not_disturb_a_workbook_that_has_no_loop() {
        let mut wb = Workbook::new(Id::from_parts(1, 1));
        wb.settings.calc.insert("iterate".into(), "1".into());
        let mut sheet = Sheet::new(SheetId(Id::from_parts(2, 1)), "S");
        sheet
            .cells
            .set(CellRef::new(0, 0), Cell::value(CellValue::Number(4.0)));
        let handle = wb.store_formula_at(
            parse("A1*2").unwrap(),
            crate::sheets::formula::stored::Origin::at(1, 0),
        );
        sheet.cells.set(
            CellRef::new(1, 0),
            Cell {
                formula: Some(handle),
                ..Cell::default()
            },
        );
        wb.sheets.push(sheet);
        recalculate(&mut wb);
        assert_eq!(
            wb.sheets[0].cells.get(CellRef::new(1, 0)).unwrap().value,
            CellValue::Number(8.0)
        );
    }
}

#[test]
fn incremental_assigns_volatile_draws_in_the_same_order_as_a_full_recalc() {
    let build = || {
        let mut b = Builder::new();
        b.number((0, 0), 1.0);
        for row in 0..30u32 {
            b.formula((row, 1), "RAND()");
        }
        let mut wb = b.build();
        wb.volatile_seed = 12345;
        recalculate(&mut wb);
        wb
    };

    let mut incr = build();
    let changed = set_number(&mut incr, 0, 0, 2.0);
    recalculate_incremental(&mut incr, &[changed]);

    let mut full = build();
    set_number(&mut full, 0, 0, 2.0);
    recalculate(&mut full);

    let draws = |wb: &Workbook| -> Vec<CellValue> { (0..30).map(|r| value_at(wb, r, 1)).collect() };
    assert_eq!(
        draws(&incr),
        draws(&full),
        "the incremental path assigned the volatile draws to different cells \
         than a full recalculation did"
    );
}

#[test]
fn aggregates_ignore_logicals_held_in_a_range_but_not_ones_written_as_arguments() {
    let mut b = Builder::new();
    b.boolean((0, 0), true)
        .number((1, 0), 10.0)
        .formula((0, 2), "SUM(A1:A2)")
        .formula((1, 2), "AVERAGE(A1:A2)")
        .formula((2, 2), "COUNT(A1:A2)")
        .formula((3, 2), "MIN(A1:A2)")
        .formula((4, 2), "MAX(A1:A2)")
        .formula((5, 2), "SUM(TRUE,1)")
        .formula((6, 2), "COUNT(TRUE,1)")
        .formula((7, 2), "AVERAGEA(A1:A2)");
    let mut wb = b.build();
    recalculate(&mut wb);

    assert_eq!(
        value_at(&wb, 0, 2),
        CellValue::Number(10.0),
        "SUM ignores TRUE in a range"
    );
    assert_eq!(
        value_at(&wb, 1, 2),
        CellValue::Number(10.0),
        "AVERAGE must not count TRUE in either the total or the divisor"
    );
    assert_eq!(
        value_at(&wb, 2, 2),
        CellValue::Number(1.0),
        "COUNT counts numbers only"
    );
    assert_eq!(
        value_at(&wb, 3, 2),
        CellValue::Number(10.0),
        "MIN skips the TRUE"
    );
    assert_eq!(
        value_at(&wb, 4, 2),
        CellValue::Number(10.0),
        "MAX skips the TRUE"
    );
    assert_eq!(
        value_at(&wb, 5, 2),
        CellValue::Number(2.0),
        "SUM(TRUE,1) is still 2"
    );
    assert_eq!(
        value_at(&wb, 6, 2),
        CellValue::Number(2.0),
        "COUNT(TRUE,1) is still 2"
    );
    assert_eq!(
        value_at(&wb, 7, 2),
        CellValue::Number(5.5),
        "AVERAGEA is the function that does count a logical in a reference"
    );
}

#[test]
fn comparison_follows_excel_type_ordering() {
    let mut b = Builder::new();
    b.number((0, 0), 1.0)
        .text((1, 0), "Yes")
        .boolean((2, 0), true)
        .formula((0, 2), "IF(\"1\"=1,1,0)")
        .formula((1, 2), "IF(TRUE=1,1,0)")
        .formula((2, 2), "IF(1<\"a\",1,0)")
        .formula((3, 2), "IF(\"a\"<TRUE,1,0)")
        .formula((4, 2), "IF(A2=\"YES\",1,0)")
        .formula((5, 2), "IF(\"apple\"<\"Banana\",1,0)")
        .formula((6, 2), "IF(A4=0,1,0)")
        .formula((7, 2), "IF(A4=\"\",1,0)")
        .formula((8, 2), "IF(FALSE()<TRUE(),1,0)")
        .formula((9, 2), "ISERROR(1=(1/0))");
    let mut wb = b.build();
    recalculate(&mut wb);

    let cases = [
        (0, "\"1\"=1 must be FALSE — text is not a number", 0.0),
        (1, "TRUE=1 must be FALSE — a logical is not a number", 0.0),
        (2, "every number sorts before every text", 1.0),
        (3, "every text sorts before every logical", 1.0),
        (4, "text comparison is case-insensitive", 1.0),
        (5, "and ordered case-insensitively, not by code point", 1.0),
        (6, "an empty cell equals 0 beside a number", 1.0),
        (7, "and equals \"\" beside text", 1.0),
        (8, "FALSE sorts before TRUE", 1.0),
    ];
    for (row, why, expect) in cases {
        assert_eq!(value_at(&wb, row, 2), CellValue::Number(expect), "{why}");
    }
    assert_eq!(
        value_at(&wb, 9, 2),
        CellValue::Bool(true),
        "an error on either side of a comparison is the result"
    );
}

#[test]
fn countif_and_a_comparison_agree() {
    let mut b = Builder::new();
    b.text((0, 0), "yes")
        .text((1, 0), "YES")
        .text((2, 0), "Yes")
        .text((3, 0), "no")
        .formula((0, 2), "COUNTIF(A1:A4,\"yes\")")
        .formula(
            (1, 2),
            "IF(A1=\"yes\",1,0)+IF(A2=\"yes\",1,0)+IF(A3=\"yes\",1,0)+IF(A4=\"yes\",1,0)",
        );
    let mut wb = b.build();
    recalculate(&mut wb);

    assert_eq!(
        value_at(&wb, 0, 2),
        value_at(&wb, 1, 2),
        "COUNTIF and an `=` comparison disagree about the same four cells"
    );
    assert_eq!(
        value_at(&wb, 0, 2),
        CellValue::Number(3.0),
        "and both find three"
    );
}

#[test]
fn the_1900_leap_year_bug_is_reproduced_as_excel_has_it() {
    let mut b = Builder::new();
    b.formula((0, 0), "DATE(1900,1,1)")
        .formula((1, 0), "DATE(1900,2,28)")
        .formula((2, 0), "DATE(1900,2,29)")
        .formula((3, 0), "DATE(1900,3,1)")
        .formula((4, 0), "DAY(59)")
        .formula((5, 0), "DAY(60)")
        .formula((6, 0), "DAY(61)")
        .formula((7, 0), "MONTH(60)")
        .formula((8, 0), "DATE(2020,1,1)")
        .formula((9, 0), "DATE(2024,2,29)")
        .formula((10, 0), "DAY(DATE(1900,1,15))")
        .formula((11, 0), "YEAR(DATE(1900,2,28))");
    let mut wb = b.build();
    recalculate(&mut wb);

    for (row, expect, why) in [
        (0u32, 1.0, "1900-01-01 is serial 1, not 2"),
        (1, 59.0, "1900-02-28 is serial 59"),
        (2, 60.0, "the phantom 1900-02-29 is serial 60"),
        (3, 61.0, "1900-03-01 is serial 61, where both systems agree"),
        (4, 28.0, "serial 59 is the 28th"),
        (5, 29.0, "serial 60 is the phantom 29th"),
        (6, 1.0, "serial 61 is the 1st"),
        (7, 2.0, "and the phantom day is in February"),
        (8, 43831.0, "an ordinary modern date is untouched"),
        (9, 45351.0, "and so is a real leap day"),
        (10, 15.0, "DATE and DAY are inverses below the boundary"),
        (11, 1900.0, "and DATE and YEAR are too"),
    ] {
        assert_eq!(value_at(&wb, row, 0), CellValue::Number(expect), "{why}");
    }
}

mod cancellation {
    use super::*;
    use crate::sheets::eval::{Recalculated, recalculate_cancellable};
    use crate::sheets::model::Never;
    use std::cell::Cell as StdCell;

    const FORMULAS: u32 = 9000;

    fn many_formulas() -> Workbook {
        let mut builder = Builder::new();
        builder.number((0, 0), 2.0);
        for r in 1..=FORMULAS {
            builder.formula((r, 0), "A1*2");
        }
        builder.build()
    }

    fn value_at(wb: &Workbook, row: u32) -> CellValue {
        wb.sheets[0]
            .cells
            .get(CellRef::new(row, 0))
            .map(|c| c.value.clone())
            .unwrap_or(CellValue::Empty)
    }

    #[test]
    fn a_recalculation_stops_when_asked() {
        let mut wb = many_formulas();
        let stop = || true;

        assert_eq!(
            recalculate_cancellable(&mut wb, &stop),
            Recalculated::Cancelled
        );
    }

    #[test]
    fn a_recalculation_stops_after_it_has_begun() {
        let mut wb = many_formulas();
        let asks = StdCell::new(0);
        let stop_on_the_second_ask = || {
            asks.set(asks.get() + 1);
            asks.get() >= 2
        };

        assert_eq!(
            recalculate_cancellable(&mut wb, &stop_on_the_second_ask),
            Recalculated::Cancelled
        );
        assert!(
            asks.get() >= 2,
            "asked {} time(s); a check at the top of the loop cannot stop a running job",
            asks.get()
        );
    }

    #[test]
    fn a_cancelled_recalculation_says_so_rather_than_looking_complete() {
        let mut wb = many_formulas();
        let stop = || true;
        assert_eq!(
            recalculate_cancellable(&mut wb, &stop),
            Recalculated::Cancelled,
            "a cancelled recalc that reported success is one a host would save"
        );

        assert_eq!(
            recalculate_cancellable(&mut wb, &Never),
            Recalculated::Fully
        );
        assert_eq!(value_at(&wb, 1), CellValue::Number(4.0));
        assert_eq!(value_at(&wb, FORMULAS), CellValue::Number(4.0));
    }

    #[test]
    fn the_iterative_phase_stops_too() {
        let mut wb = Workbook::new(Id::from_parts(1, 1));
        for (k, v) in [
            ("iterate", "1"),
            ("iterateCount", "30000"),
            ("iterateDelta", "0"),
        ] {
            wb.settings.calc.insert(k.to_owned(), v.to_owned());
        }
        let handle = wb.store_formula(parse("A1+1").unwrap());
        let mut sheet = Sheet::new(SheetId(Id::from_parts(2, 1)), "S");
        sheet.cells.set(
            CellRef::new(0, 0),
            Cell {
                formula: Some(handle),
                ..Cell::default()
            },
        );
        wb.sheets.push(sheet);

        let passes = StdCell::new(0);
        let stop_after_a_few = || {
            passes.set(passes.get() + 1);
            passes.get() > 3
        };

        assert_eq!(
            recalculate_cancellable(&mut wb, &stop_after_a_few),
            Recalculated::Cancelled,
            "30,000 passes ran to the end despite a cancellation"
        );
        assert!(
            passes.get() <= 10,
            "it kept going for {} passes after being asked to stop",
            passes.get()
        );
    }

    #[test]
    fn a_recalculation_stops_itself_at_its_budget() {
        use crate::sheets::eval::{RecalcLimits, recalculate_within};
        let mut wb = many_formulas();

        let outcome = recalculate_within(
            &mut wb,
            &Never,
            RecalcLimits {
                max_cell_evaluations: 100,
            },
        );
        assert_eq!(outcome, Recalculated::OverBudget);
        assert_ne!(outcome, Recalculated::Cancelled);
    }

    #[test]
    fn the_budget_spans_every_pass() {
        use crate::sheets::eval::{RecalcLimits, recalculate_within};
        let mut wb = Workbook::new(Id::from_parts(1, 1));
        for (k, v) in [
            ("iterate", "1"),
            ("iterateCount", "30000"),
            ("iterateDelta", "0"),
        ] {
            wb.settings.calc.insert(k.to_owned(), v.to_owned());
        }
        let handle = wb.store_formula(parse("A1+1").unwrap());
        let mut sheet = Sheet::new(SheetId(Id::from_parts(2, 1)), "S");
        sheet.cells.set(
            CellRef::new(0, 0),
            Cell {
                formula: Some(handle),
                ..Cell::default()
            },
        );
        wb.sheets.push(sheet);

        let outcome = recalculate_within(
            &mut wb,
            &Never,
            RecalcLimits {
                max_cell_evaluations: 5,
            },
        );
        assert_eq!(
            outcome,
            Recalculated::OverBudget,
            "a per-pass budget lets a workbook ask for as many passes as it likes"
        );
    }

    #[test]
    fn the_default_budget_finishes_an_ordinary_workbook() {
        let mut wb = many_formulas();
        assert_eq!(
            recalculate_cancellable(&mut wb, &Never),
            Recalculated::Fully
        );
    }

    #[test]
    fn a_token_that_never_fires_is_invisible() {
        let mut with_token = many_formulas();
        let mut without = many_formulas();

        assert_eq!(
            recalculate_cancellable(&mut with_token, &Never),
            Recalculated::Fully
        );
        recalculate(&mut without);

        for row in [1, FORMULAS / 2, FORMULAS] {
            assert_eq!(
                value_at(&with_token, row),
                value_at(&without, row),
                "row {row}"
            );
        }
        assert_eq!(value_at(&without, FORMULAS), CellValue::Number(4.0));
    }
}

#[test]
fn dotted_statistical_names_match_their_legacy_twins_on_scalars() {
    for (legacy, modern) in [
        ("NORMDIST(1.5,2,3,TRUE)", "NORM.DIST(1.5,2,3,TRUE)"),
        ("NORMDIST(1.5,2,3,FALSE)", "NORM.DIST(1.5,2,3,FALSE)"),
        ("NORMINV(0.9,2,3)", "NORM.INV(0.9,2,3)"),
        ("NORMSINV(0.9)", "NORM.S.INV(0.9)"),
        ("CHIDIST(3.84,1)", "CHISQ.DIST.RT(3.84,1)"),
        ("CHIINV(0.05,1)", "CHISQ.INV.RT(0.05,1)"),
        ("FDIST(4,3,10)", "F.DIST.RT(4,3,10)"),
        ("FINV(0.05,3,10)", "F.INV.RT(0.05,3,10)"),
        ("TINV(0.05,10)", "T.INV.2T(0.05,10)"),
        ("BINOMDIST(3,10,0.3,TRUE)", "BINOM.DIST(3,10,0.3,TRUE)"),
        ("POISSON(2,3,TRUE)", "POISSON.DIST(2,3,TRUE)"),
        ("CONFIDENCE(0.05,1,100)", "CONFIDENCE.NORM(0.05,1,100)"),
        ("WEIBULL(2,1.5,1,TRUE)", "WEIBULL.DIST(2,1.5,1,TRUE)"),
        ("EXPONDIST(1,2,TRUE)", "EXPON.DIST(1,2,TRUE)"),
        ("GAMMADIST(2,3,1,TRUE)", "GAMMA.DIST(2,3,1,TRUE)"),
        ("GAMMAINV(0.5,3,1)", "GAMMA.INV(0.5,3,1)"),
        ("BETAINV(0.5,2,3)", "BETA.INV(0.5,2,3)"),
        ("LOGINV(0.5,0,1)", "LOGNORM.INV(0.5,0,1)"),
    ] {
        let a = num(legacy);
        let b = num(modern);
        assert_eq!(a, b, "{modern} must equal {legacy}");
    }
}

#[test]
fn dotted_statistical_names_match_their_legacy_twins_over_ranges() {
    const PAIRS: &[(&str, &str)] = &[
        ("STDEV(A1:A5)", "STDEV.S(A1:A5)"),
        ("STDEVP(A1:A5)", "STDEV.P(A1:A5)"),
        ("VAR(A1:A5)", "VAR.S(A1:A5)"),
        ("VARP(A1:A5)", "VAR.P(A1:A5)"),
        ("MODE(A1:A5)", "MODE.SNGL(A1:A5)"),
        ("PERCENTILE(A1:A5,0.4)", "PERCENTILE.INC(A1:A5,0.4)"),
        ("QUARTILE(A1:A5,1)", "QUARTILE.INC(A1:A5,1)"),
        ("RANK(4,A1:A5)", "RANK.EQ(4,A1:A5)"),
        ("PERCENTRANK(A1:A5,4)", "PERCENTRANK.INC(A1:A5,4)"),
        ("COVAR(A1:A5,B1:B5)", "COVARIANCE.P(A1:A5,B1:B5)"),
        ("TTEST(A1:A5,B1:B5,2,1)", "T.TEST(A1:A5,B1:B5,2,1)"),
        ("FTEST(A1:A5,B1:B5)", "F.TEST(A1:A5,B1:B5)"),
        ("ZTEST(A1:A5,3)", "Z.TEST(A1:A5,3)"),
        ("CHITEST(A1:A5,B1:B5)", "CHISQ.TEST(A1:A5,B1:B5)"),
    ];

    let mut b = Builder::new();
    for (i, v) in [2.0, 4.0, 4.0, 4.0, 5.0].iter().enumerate() {
        b.number((i as u32, 0), *v);
    }
    for (i, v) in [1.0, 3.0, 5.0, 7.0, 9.0].iter().enumerate() {
        b.number((i as u32, 1), *v);
    }
    for (i, (legacy, modern)) in PAIRS.iter().enumerate() {
        b.formula((i as u32, 3), legacy);
        b.formula((i as u32, 4), modern);
    }
    let mut wb = b.build();
    recalculate(&mut wb);
    for (i, (legacy, modern)) in PAIRS.iter().enumerate() {
        let row = i as u32;
        assert_eq!(
            value_at(&wb, row, 3),
            value_at(&wb, row, 4),
            "{modern} must equal {legacy}"
        );
        assert!(
            matches!(value_at(&wb, row, 3), CellValue::Number(_)),
            "{legacy} did not produce a number"
        );
    }
}

#[test]
fn dotted_names_that_gained_a_cumulative_flag_honour_it() {
    assert_eq!(num("NORM.S.DIST(1.5,TRUE)"), num("NORMSDIST(1.5)"));
    assert_eq!(num("LOGNORM.DIST(2,0,1,TRUE)"), num("LOGNORMDIST(2,0,1)"));

    let phi0 = 1.0 / (2.0 * std::f64::consts::PI).sqrt();
    assert!(
        (num("NORM.S.DIST(0,FALSE)") - phi0).abs() < 1e-12,
        "NORM.S.DIST(0,FALSE) = {}, want {phi0}",
        num("NORM.S.DIST(0,FALSE)")
    );
    assert!(
        (num("LOGNORM.DIST(1,0,1,FALSE)") - phi0).abs() < 1e-12,
        "LOGNORM.DIST(1,0,1,FALSE) = {}, want {phi0}",
        num("LOGNORM.DIST(1,0,1,FALSE)")
    );
    assert_ne!(num("NORM.S.DIST(1.5,TRUE)"), num("NORM.S.DIST(1.5,FALSE)"));
    assert_ne!(
        num("LOGNORM.DIST(2,0,1,TRUE)"),
        num("LOGNORM.DIST(2,0,1,FALSE)")
    );
}

#[test]
fn array_lifting_unary_if_and_sumproduct() {
    use crate::sheets::model::ErrorValue;
    let mut b = Builder::new();
    for i in 0..5u32 {
        b.number((i, 0), f64::from(i + 1));
    }
    b.number((0, 1), 1.0)
        .text((2, 1), "x")
        .number((3, 1), 4.0)
        .boolean((4, 1), true);
    b.number((0, 2), 1.0)
        .formula((1, 2), "1/0")
        .number((2, 2), 3.0);
    b.number((0, 5), 1.0)
        .number((0, 6), 2.0)
        .number((1, 5), 3.0)
        .number((1, 6), 4.0);

    let cases: &[(&str, CellValue)] = &[
        ("SUMPRODUCT(--(A1:A5>2))", CellValue::Number(3.0)),
        ("SUMPRODUCT((A1:A5>2)*A1:A5)", CellValue::Number(12.0)),
        ("SUM(IF(A1:A5>2,1,0))", CellValue::Number(3.0)),
        ("MAX(IF(A1:A5>2,A1:A5))", CellValue::Number(5.0)),
        ("SUM(-A1:A5)", CellValue::Number(-15.0)),
        ("SUM(+A1:A5)", CellValue::Number(15.0)),
        ("SUM(A1:A5%)", CellValue::Number(0.15)),
        ("MIN(IF(A1:A5>2,A1:A5))", CellValue::Number(3.0)),
        ("AVERAGE(IF(A1:A5>2,A1:A5))", CellValue::Number(4.0)),
        ("COUNT(IF(A1:A5>2,A1:A5))", CellValue::Number(3.0)),
        ("SUM(IF(A1:A5>0,A1:A5,1/0))", CellValue::Number(15.0)),
        ("SUM(IF(A1:A5>2,A1:A5,-A1:A5))", CellValue::Number(9.0)),
        ("SUM(IF(TRUE,A1:A5,0))", CellValue::Number(15.0)),
        ("SUM(-B1:B2)", CellValue::Number(-1.0)),
        ("SUM(--B1:B5)", CellValue::Error(ErrorValue::Value)),
        ("SUMPRODUCT(B1:B5)", CellValue::Number(5.0)),
        ("SUMPRODUCT(A1:A5>2)", CellValue::Number(0.0)),
        (
            "SUMPRODUCT(--(C1:C3>0))",
            CellValue::Error(ErrorValue::Div0),
        ),
        ("SUM(IF(C1:C3>0,1,0))", CellValue::Error(ErrorValue::Div0)),
        ("SUM(-C1:C3)", CellValue::Error(ErrorValue::Div0)),
        (
            "SUMPRODUCT(A1:A5,A1:A4)",
            CellValue::Error(ErrorValue::Value),
        ),
        (
            "SUMPRODUCT(A1:A5,TRANSPOSE(A1:A5))",
            CellValue::Error(ErrorValue::Value),
        ),
        (
            "SUMPRODUCT(A1:A2,F1:G1)",
            CellValue::Error(ErrorValue::Value),
        ),
        (
            "SUMPRODUCT(C1:C3,A1:A2)",
            CellValue::Error(ErrorValue::Value),
        ),
        ("SUMPRODUCT((F1:G2>1)*F1:G2)", CellValue::Number(9.0)),
        ("SUMPRODUCT(F1:G2,F1:G2)", CellValue::Number(30.0)),
        ("SUM(IF(F1:G2>2,F1:G2,0))", CellValue::Number(7.0)),
        ("SUMPRODUCT(-F1:G2)", CellValue::Number(-10.0)),
        ("-A1", CellValue::Number(-1.0)),
        ("--A2", CellValue::Number(2.0)),
        ("A1%", CellValue::Number(0.01)),
        ("IF(A1>5,1)", CellValue::Bool(false)),
        ("IF(A1>0,7,8)", CellValue::Number(7.0)),
        ("IF(A1>5,7,8)", CellValue::Number(8.0)),
        ("SUMPRODUCT(A1:A3,A1:A3)", CellValue::Number(14.0)),
        ("SUMPRODUCT(3)", CellValue::Number(3.0)),
    ];
    for (i, (f, _)) in cases.iter().enumerate() {
        b.formula((10 + i as u32, 3), f);
    }
    let mut wb = b.build();
    recalculate(&mut wb);
    let mut failures = Vec::new();
    for (i, (f, want)) in cases.iter().enumerate() {
        let got = value_at(&wb, 10 + i as u32, 3);
        let ok = match (&got, want) {
            (CellValue::Number(g), CellValue::Number(w)) => (g - w).abs() < 1e-9,
            _ => &got == want,
        };
        if !ok {
            failures.push(format!("={f}: got {got:?}, want {want:?}"));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

#[test]
fn a_sheet_scoped_name_wins_on_its_sheet_and_is_invisible_elsewhere() {
    use crate::sheets::model::DefinedName;
    let mut wb = Workbook::new(Id::from_parts(1, 1));
    let s1 = Sheet::new(SheetId(Id::from_parts(2, 1)), "Sheet1");
    let s2 = Sheet::new(SheetId(Id::from_parts(2, 2)), "Sheet2");
    let s2_id = s2.id;
    wb.sheets.push(s1);
    wb.sheets.push(s2);
    for (sheet, at, text) in [
        (0, 0, "Rate"),
        (1, 0, "Rate"),
        (0, 1, "rate*2"),
        (0, 2, "Local"),
    ] {
        let handle = wb.store_formula(parse(text).unwrap());
        let mut c = Cell::value(CellValue::Empty);
        c.formula = Some(handle);
        wb.sheets[sheet].cells.set(CellRef::new(0, at), c);
    }
    let name = |n: &str, sheet, text: &str| DefinedName {
        name: n.to_owned(),
        sheet,
        formula: parse(text).unwrap(),
        comment: None,
        attributes: Default::default(),
    };
    wb.defined_names.push(name("Rate", Some(s2_id), "5"));
    wb.defined_names.push(name("Rate", None, "3"));
    wb.defined_names.push(name("Local", Some(s2_id), "9"));
    recalculate(&mut wb);
    let at = |sheet: usize, col: u32| {
        wb.sheets[sheet]
            .cells
            .get(CellRef::new(0, col))
            .unwrap()
            .value
            .clone()
    };
    assert_eq!(
        at(0, 0),
        CellValue::Number(3.0),
        "Sheet1 sees the workbook Rate"
    );
    assert_eq!(
        at(1, 0),
        CellValue::Number(5.0),
        "Sheet2's own Rate shadows it"
    );
    assert_eq!(
        at(0, 1),
        CellValue::Number(6.0),
        "names are case-insensitive"
    );
    assert_eq!(
        at(0, 2),
        CellValue::Error(crate::sheets::model::ErrorValue::Name),
        "a name scoped to Sheet2 is not visible from Sheet1"
    );
}

#[test]
fn the_spill_operator_reads_the_whole_spill() {
    let mut b = Builder::new();
    b.number((0, 0), 7.0)
        .formula((0, 1), "SEQUENCE(3)")
        .formula((0, 2), "SUM(B1#)")
        .formula((1, 2), "ROWS(B1#)")
        .formula((2, 2), "INDEX(B1#,2)")
        .formula((3, 2), "COUNTIF(B1#,\">1\")")
        .formula((4, 2), "SUM(A1#)")
        .formula((5, 2), "SUM(Spill#)")
        .formula((6, 2), "SUM(Sheet1!B1#)");
    let mut wb = b.build();
    wb.defined_names.push(crate::sheets::model::DefinedName {
        name: "Spill".to_owned(),
        sheet: None,
        formula: parse("Sheet1!$B$1").unwrap(),
        comment: None,
        attributes: Default::default(),
    });
    recalculate(&mut wb);
    assert_eq!(value_at(&wb, 0, 2), CellValue::Number(6.0));
    assert_eq!(value_at(&wb, 1, 2), CellValue::Number(3.0));
    assert_eq!(value_at(&wb, 2, 2), CellValue::Number(2.0));
    assert_eq!(value_at(&wb, 3, 2), CellValue::Number(2.0));
    assert_eq!(
        value_at(&wb, 4, 2),
        CellValue::Error(crate::sheets::model::ErrorValue::Ref)
    );
    assert_eq!(value_at(&wb, 5, 2), CellValue::Number(6.0));
    assert_eq!(value_at(&wb, 6, 2), CellValue::Number(6.0));
}

#[test]
fn the_implicit_intersection_operator_picks_the_cell_in_line() {
    let mut b = Builder::new();
    for r in 0..5u32 {
        b.number((r, 0), f64::from(r + 1) * 10.0);
    }
    b.number((7, 1), 2.0)
        .number((7, 2), 3.0)
        .number((7, 3), 4.0)
        .formula((2, 4), "@A1:A5")
        .formula((6, 4), "@A1:A5")
        .formula((9, 2), "@B8:D8")
        .formula((9, 5), "@B8:D8")
        .formula((3, 4), "@{5,6,7}")
        .formula((4, 4), "@SEQUENCE(3)+1")
        .formula((1, 4), "@A1")
        .formula((0, 5), "@A:A");
    let mut wb = b.build();
    recalculate(&mut wb);
    let value_err = CellValue::Error(crate::sheets::model::ErrorValue::Value);
    assert_eq!(value_at(&wb, 2, 4), CellValue::Number(30.0));
    assert_eq!(value_at(&wb, 6, 4), value_err);
    assert_eq!(value_at(&wb, 9, 2), CellValue::Number(3.0));
    assert_eq!(value_at(&wb, 9, 5), value_err);
    assert_eq!(value_at(&wb, 3, 4), CellValue::Number(5.0));
    assert_eq!(value_at(&wb, 4, 4), CellValue::Number(2.0));
    assert_eq!(value_at(&wb, 1, 4), CellValue::Number(10.0));
    assert_eq!(value_at(&wb, 0, 5), CellValue::Number(10.0));
}

#[test]
fn three_d_references_aggregate_across_the_span() {
    let mut wb = Workbook::new(Id::from_parts(1, 1));
    let mut summary = Sheet::new(SheetId(Id::from_parts(2, 1)), "Summary");
    let formulas = [
        "SUM(Jan:Mar!B5)",
        "AVERAGE(Jan:Mar!B5)",
        "COUNT(Jan:Mar!B5:B6)",
        "COUNTA(Jan:Mar!B5:B6)",
        "MAX(Jan:Mar!B5)",
        "MIN(Mar:Jan!B5)",
        "PRODUCT(Jan:Mar!B5)",
        "SUM(Jan:Mar!B5:B6,100)",
        "ROWS(VSTACK(Jan:Mar!B5))",
        "Jan:Mar!B5",
        "COUNTIF(Jan:Mar!B5,\">0\")",
        "SUM(Jan:Mar!B5*2)",
        "SUM(Jan:Nope!B5)",
    ];
    for (row, text) in formulas.iter().enumerate() {
        let at = Origin::at(row as u32, 0);
        let handle = wb.store_formula_at(parse(text).unwrap(), at);
        let mut cell = Cell::value(CellValue::Empty);
        cell.formula = Some(handle);
        summary.cells.set(CellRef::new(row as u32, 0), cell);
    }
    wb.sheets.push(summary);
    for (i, (name, n)) in [("Jan", 1.0), ("Feb", 2.0), ("Mar", 4.0)]
        .iter()
        .enumerate()
    {
        let mut sheet = Sheet::new(SheetId(Id::from_parts(10 + i as u64, 1)), *name);
        sheet
            .cells
            .set(CellRef::new(4, 1), Cell::value(CellValue::Number(*n)));
        let label = wb.intern_string("note");
        sheet.cells.set(
            CellRef::new(5, 1),
            Cell::value(CellValue::InlineString(label)),
        );
        wb.sheets.push(sheet);
    }
    recalculate(&mut wb);
    let at = |wb: &Workbook, row: u32| {
        wb.sheets[0]
            .cells
            .get(CellRef::new(row, 0))
            .map(|c| c.value.clone())
            .unwrap()
    };
    use crate::sheets::model::ErrorValue;
    let n = CellValue::Number;
    assert_eq!(at(&wb, 0), n(7.0));
    assert_eq!(at(&wb, 1), n(7.0 / 3.0));
    assert_eq!(at(&wb, 2), n(3.0));
    assert_eq!(at(&wb, 3), n(6.0));
    assert_eq!(at(&wb, 4), n(4.0));
    assert_eq!(at(&wb, 5), n(1.0));
    assert_eq!(at(&wb, 6), n(8.0));
    assert_eq!(at(&wb, 7), n(107.0));
    assert_eq!(at(&wb, 8), n(3.0));
    assert_eq!(at(&wb, 9), CellValue::Error(ErrorValue::Value));
    assert_eq!(at(&wb, 10), CellValue::Error(ErrorValue::Value));
    assert_eq!(at(&wb, 11), CellValue::Error(ErrorValue::Value));
    assert_eq!(at(&wb, 12), CellValue::Error(ErrorValue::Ref));

    let mut extra = Sheet::new(SheetId(Id::from_parts(20, 1)), "Extra");
    extra
        .cells
        .set(CellRef::new(4, 1), Cell::value(CellValue::Number(10.0)));
    wb.sheets.insert(2, extra);
    recalculate(&mut wb);
    assert_eq!(at(&wb, 0), n(17.0));
    let moved = wb.sheets.remove(2);
    wb.sheets.push(moved);
    let feb = wb.sheets.remove(2);
    wb.sheets.push(feb);
    recalculate(&mut wb);
    assert_eq!(at(&wb, 0), n(5.0));
}
