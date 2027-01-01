use crate::sheets::formula::reference::{CellReference, parse_a1};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefSpan {
    pub start: usize,
    pub end: usize,
    pub sheet: Option<String>,
    pub row0: u32,
    pub col0: u32,
    pub row1: u32,
    pub col1: u32,
}

fn is_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '$' || c == '.'
}

#[must_use]
pub fn reference_spans(text: &str) -> Vec<RefSpan> {
    let chars: Vec<char> = text.chars().collect();
    let mut out: Vec<RefSpan> = Vec::new();
    let mut i = 0;

    while i < chars.len() {
        match chars[i] {
            '"' => {
                i += 1;
                while i < chars.len() {
                    if chars[i] == '"' {
                        if chars.get(i + 1) == Some(&'"') {
                            i += 2;
                            continue;
                        }
                        i += 1;
                        break;
                    }
                    i += 1;
                }
            }
            '\'' => {
                let start = i;
                let mut name = String::new();
                i += 1;
                while i < chars.len() {
                    if chars[i] == '\'' {
                        if chars.get(i + 1) == Some(&'\'') {
                            name.push('\'');
                            i += 2;
                            continue;
                        }
                        i += 1;
                        break;
                    }
                    name.push(chars[i]);
                    i += 1;
                }
                if chars.get(i) == Some(&'!') {
                    i += 1;
                    scan_from(&chars, &mut i, start, Some(name), &mut out);
                }
            }
            c if is_word_char(c) => {
                let start = i;
                let word_end = word_end(&chars, i);
                if chars.get(word_end) == Some(&'!') {
                    let name: String = chars[start..word_end].iter().collect();
                    i = word_end + 1;
                    scan_from(&chars, &mut i, start, Some(name), &mut out);
                } else {
                    i = start;
                    scan_from(&chars, &mut i, start, None, &mut out);
                }
            }
            _ => i += 1,
        }
    }
    out
}

fn scan_from(
    chars: &[char],
    i: &mut usize,
    span_start: usize,
    sheet: Option<String>,
    out: &mut Vec<RefSpan>,
) {
    let first_start = *i;
    let first_end = word_end(chars, first_start);
    if first_end == first_start {
        *i = first_start + 1;
        return;
    }
    let first: String = chars[first_start..first_end].iter().collect();
    if chars.get(first_end) == Some(&'(') {
        *i = first_end;
        return;
    }
    let Some(a) = parse_a1(&first) else {
        *i = first_end;
        return;
    };
    if chars.get(first_end) == Some(&':') {
        let second_start = first_end + 1;
        let second_end = word_end(chars, second_start);
        let second: String = chars[second_start..second_end].iter().collect();
        if let Some(b) = parse_a1(&second) {
            out.push(span_of(span_start, second_end, sheet, &a, &b));
            *i = second_end;
            return;
        }
    }
    out.push(span_of(span_start, first_end, sheet, &a, &a));
    *i = first_end;
}

fn span_of(
    start: usize,
    end: usize,
    sheet: Option<String>,
    a: &CellReference,
    b: &CellReference,
) -> RefSpan {
    RefSpan {
        start,
        end,
        sheet,
        row0: a.row.min(b.row),
        col0: a.col.min(b.col),
        row1: a.row.max(b.row),
        col1: a.col.max(b.col),
    }
}

fn word_end(chars: &[char], from: usize) -> usize {
    let mut i = from;
    while i < chars.len() && is_word_char(chars[i]) {
        i += 1;
    }
    i
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spans(text: &str) -> Vec<(usize, usize, u32, u32, u32, u32)> {
        reference_spans(text)
            .into_iter()
            .map(|r| (r.start, r.end, r.row0, r.col0, r.row1, r.col1))
            .collect()
    }

    #[test]
    fn finds_cells_and_ranges_with_their_spans() {
        assert_eq!(
            spans("=SUM(B2:D9)+A1"),
            vec![(5, 10, 1, 1, 8, 3), (12, 14, 0, 0, 0, 0)]
        );
    }

    #[test]
    fn function_names_are_not_references() {
        assert_eq!(spans("=LOG10(A1)"), vec![(7, 9, 0, 0, 0, 0)]);
        assert_eq!(spans("=LOG10+1"), vec![(1, 6, 9, 8508, 9, 8508)]);
    }

    #[test]
    fn string_literals_are_skipped() {
        assert_eq!(
            spans(r#"=IF(A1="B2",C3,"D4")"#),
            vec![(4, 6, 0, 0, 0, 0), (12, 14, 2, 2, 2, 2),]
        );
        assert_eq!(spans(r#"="say ""A1"" now"&B2"#), vec![(18, 20, 1, 1, 1, 1)]);
    }

    #[test]
    fn anchors_and_reversed_ranges_normalize() {
        let r = &reference_spans("=$B$7")[0];
        assert_eq!((r.start, r.end, r.row0, r.col0), (1, 5, 6, 1));
        let r = &reference_spans("=D9:B2")[0];
        assert_eq!((r.row0, r.col0, r.row1, r.col1), (1, 1, 8, 3));
    }

    #[test]
    fn sheet_qualifiers_are_carried_and_included_in_the_span() {
        let r = &reference_spans("=Sheet2!A1")[0];
        assert_eq!((r.start, r.end), (1, 10));
        assert_eq!(r.sheet.as_deref(), Some("Sheet2"));
        let r = &reference_spans("='My Sheet'!B2:C3")[0];
        assert_eq!((r.start, r.end), (1, 17));
        assert_eq!(r.sheet.as_deref(), Some("My Sheet"));
        assert_eq!((r.row0, r.col0, r.row1, r.col1), (1, 1, 2, 2));
    }

    #[test]
    fn plain_text_and_numbers_yield_nothing() {
        assert!(reference_spans("=1+2*3").is_empty());
        assert!(reference_spans("=TODAY()").is_empty());
        assert!(reference_spans("not a formula").is_empty());
    }
}
