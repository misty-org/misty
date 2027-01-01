use crate::sheets::model::{CellRange, CellRef, GRID_MAX_COL, GRID_MAX_ROW};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Parsed<T> {
    Ok(T),
    OutOfGrid,
    Malformed,
}

impl<T> Parsed<T> {
    pub(crate) fn ok(self) -> Option<T> {
        match self {
            Parsed::Ok(value) => Some(value),
            _ => None,
        }
    }

    pub(crate) fn is_out_of_grid(&self) -> bool {
        matches!(self, Parsed::OutOfGrid)
    }
}

pub fn parse_range(text: &str) -> Option<CellRange> {
    parse_range_classified(text).ok()
}

pub(crate) fn parse_range_classified(text: &str) -> Parsed<CellRange> {
    match text.split_once(':') {
        Some((a, b)) => match (parse_a1_classified(a), parse_a1_classified(b)) {
            (Parsed::Ok(a), Parsed::Ok(b)) => Parsed::Ok(CellRange::new(a, b)),
            (x, y) if x.is_out_of_grid() || y.is_out_of_grid() => Parsed::OutOfGrid,
            _ => Parsed::Malformed,
        },
        None => match parse_a1_classified(text) {
            Parsed::Ok(cell) => Parsed::Ok(CellRange::new(cell, cell)),
            Parsed::OutOfGrid => Parsed::OutOfGrid,
            Parsed::Malformed => Parsed::Malformed,
        },
    }
}

pub fn parse_a1(reference: &str) -> Option<CellRef> {
    parse_a1_classified(reference).ok()
}

pub(crate) fn parse_a1_classified(reference: &str) -> Parsed<CellRef> {
    let bytes = reference.trim().as_bytes();
    let mut i = 0;

    let mut column: u64 = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'$' => {}
            c if c.is_ascii_alphabetic() => {
                let value = u64::from(c.to_ascii_uppercase() - b'A' + 1);
                column = column.saturating_mul(26).saturating_add(value);
            }
            _ => break,
        }
        i += 1;
    }
    if column == 0 {
        return Parsed::Malformed;
    }

    let mut row: u64 = 0;
    let mut saw_digit = false;
    while i < bytes.len() {
        match bytes[i] {
            b'$' => {}
            c if c.is_ascii_digit() => {
                row = row.saturating_mul(10).saturating_add(u64::from(c - b'0'));
                saw_digit = true;
            }
            _ => return Parsed::Malformed,
        }
        i += 1;
    }
    if !saw_digit || row == 0 {
        return Parsed::Malformed;
    }

    let (row, column) = (row - 1, column - 1);
    if row > u64::from(GRID_MAX_ROW) || column > u64::from(GRID_MAX_COL) {
        return Parsed::OutOfGrid;
    }
    Parsed::Ok(CellRef::new(row as u32, column as u32))
}

#[cfg(test)]
mod tests {
    use super::{Parsed, parse_a1, parse_a1_classified, parse_range};
    use crate::sheets::model::{CellRef, GRID_MAX_COL, GRID_MAX_ROW};

    #[test]
    fn parses_references() {
        assert_eq!(parse_a1("A1"), Some(CellRef::new(0, 0)));
        assert_eq!(parse_a1("B7"), Some(CellRef::new(6, 1)));
        assert_eq!(parse_a1("$B$7"), Some(CellRef::new(6, 1)));
        assert_eq!(parse_a1("Z1"), Some(CellRef::new(0, 25)));
        assert_eq!(parse_a1("AA1"), Some(CellRef::new(0, 26)));
        assert_eq!(parse_a1("AB10"), Some(CellRef::new(9, 27)));
    }

    #[test]
    fn rejects_malformed() {
        assert_eq!(parse_a1(""), None);
        assert_eq!(parse_a1("1"), None);
        assert_eq!(parse_a1("A"), None);
        assert_eq!(parse_a1("A0"), None);
        assert_eq!(parse_a1("1A"), None);
    }

    #[test]
    fn the_grid_is_bounded_at_its_last_cell() {
        assert_eq!(
            parse_a1("XFD1048576"),
            Some(CellRef::new(GRID_MAX_ROW, GRID_MAX_COL))
        );
        assert_eq!(parse_a1("XFD1048577"), None);
        assert_eq!(parse_a1("XFE1048576"), None);
        assert_eq!(parse_a1("ZZZZ4294967295"), None);
        assert_eq!(parse_range("A1:ZZZZ4294967295"), None);
    }

    #[test]
    fn out_of_grid_is_told_apart_from_malformed() {
        assert_eq!(parse_a1_classified("XFD1048577"), Parsed::OutOfGrid);
        assert_eq!(parse_a1_classified("ZZZZ4294967295"), Parsed::OutOfGrid);
        assert_eq!(parse_a1_classified("ZZZZZZZZZZ1"), Parsed::OutOfGrid);
        assert_eq!(
            parse_a1_classified("A99999999999999999999"),
            Parsed::OutOfGrid
        );
        assert_eq!(parse_a1_classified("A1:B2"), Parsed::Malformed);
        assert_eq!(parse_a1_classified("A0"), Parsed::Malformed);
        assert_eq!(parse_a1_classified("Sheet1"), Parsed::OutOfGrid);
    }
}
