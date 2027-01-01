use crate::sheets::formula::reference::CellReference;

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StoredRef {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheet: Option<String>,
    pub col: i64,
    pub row: i64,
    #[serde(default, skip_serializing_if = "is_not_set")]
    pub col_absolute: bool,
    #[serde(default, skip_serializing_if = "is_not_set")]
    pub row_absolute: bool,
    #[serde(default, skip_serializing_if = "is_not_set")]
    pub row_implicit: bool,
    #[serde(default, skip_serializing_if = "is_not_set")]
    pub col_implicit: bool,
}

fn is_not_set(value: &bool) -> bool {
    !*value
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ResolvedRef {
    pub sheet: Option<String>,
    pub col: u32,
    pub row: u32,
    pub col_absolute: bool,
    pub row_absolute: bool,
    pub row_implicit: bool,
    pub col_implicit: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Origin {
    pub row: u32,
    pub col: u32,
}

impl Origin {
    #[must_use]
    pub const fn at(row: u32, col: u32) -> Self {
        Self { row, col }
    }
}

impl ResolvedRef {
    #[must_use]
    pub fn store(&self, origin: Origin) -> StoredRef {
        StoredRef {
            sheet: self.sheet.clone(),
            col: if self.col_absolute || self.col_implicit {
                i64::from(self.col)
            } else {
                i64::from(self.col) - i64::from(origin.col)
            },
            row: if self.row_absolute || self.row_implicit {
                i64::from(self.row)
            } else {
                i64::from(self.row) - i64::from(origin.row)
            },
            col_absolute: self.col_absolute,
            row_absolute: self.row_absolute,
            row_implicit: self.row_implicit,
            col_implicit: self.col_implicit,
        }
    }
}

impl StoredRef {
    #[must_use]
    pub fn resolve(&self, origin: Origin) -> Option<ResolvedRef> {
        let col = if self.col_absolute || self.col_implicit {
            self.col
        } else {
            self.col + i64::from(origin.col)
        };
        let row = if self.row_absolute || self.row_implicit {
            self.row
        } else {
            self.row + i64::from(origin.row)
        };
        if col < 0 || row < 0 {
            return None;
        }
        let (col, row) = (u32::try_from(col).ok()?, u32::try_from(row).ok()?);
        if col > crate::sheets::formula::reference::MAX_COL
            || row > crate::sheets::formula::reference::MAX_ROW
        {
            return None;
        }
        Some(ResolvedRef {
            sheet: self.sheet.clone(),
            col,
            row,
            col_absolute: self.col_absolute,
            row_absolute: self.row_absolute,
            row_implicit: self.row_implicit,
            col_implicit: self.col_implicit,
        })
    }
}

pub const ABSOLUTE: Origin = Origin::at(0, 0);

impl StoredRef {
    #[must_use]
    pub fn absolute(reference: &CellReference) -> Self {
        ResolvedRef::from(reference).store(ABSOLUTE)
    }

    #[must_use]
    pub fn at(&self, origin: Origin) -> Option<CellReference> {
        let resolved = self.resolve(origin)?;
        Some(CellReference {
            sheet: resolved.sheet,
            col: resolved.col,
            row: resolved.row,
            col_absolute: resolved.col_absolute,
            row_absolute: resolved.row_absolute,
            row_implicit: resolved.row_implicit,
            col_implicit: resolved.col_implicit,
        })
    }
}

impl From<&CellReference> for ResolvedRef {
    fn from(r: &CellReference) -> Self {
        Self {
            sheet: r.sheet.clone(),
            col: r.col,
            row: r.row,
            col_absolute: r.col_absolute,
            row_absolute: r.row_absolute,
            row_implicit: r.row_implicit,
            col_implicit: r.col_implicit,
        }
    }
}

impl From<&ResolvedRef> for CellReference {
    fn from(r: &ResolvedRef) -> Self {
        Self {
            sheet: r.sheet.clone(),
            col: r.col,
            row: r.row,
            col_absolute: r.col_absolute,
            row_absolute: r.row_absolute,
            row_implicit: r.row_implicit,
            col_implicit: r.col_implicit,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolved(row: u32, col: u32) -> ResolvedRef {
        ResolvedRef {
            sheet: None,
            col,
            row,
            col_absolute: false,
            row_absolute: false,
            row_implicit: false,
            col_implicit: false,
        }
    }

    #[test]
    fn a_filled_down_reference_stores_to_one_value() {
        let first = resolved(0, 0).store(Origin::at(0, 1));
        let second = resolved(1, 0).store(Origin::at(1, 1));
        let third = resolved(2, 0).store(Origin::at(2, 1));
        assert_eq!(first, second);
        assert_eq!(second, third);
        assert_eq!(first.col, -1, "one column left");
        assert_eq!(first.row, 0, "same row");
    }

    #[test]
    fn different_shapes_do_not_collapse_together() {
        let one_left = resolved(0, 0).store(Origin::at(0, 1));
        let two_left = resolved(0, 0).store(Origin::at(0, 2));
        let one_up = resolved(0, 1).store(Origin::at(1, 1));
        assert_ne!(one_left, two_left);
        assert_ne!(one_left, one_up);
    }

    #[test]
    fn an_anchored_reference_stores_its_address() {
        let mut anchored = resolved(0, 0);
        anchored.col_absolute = true;
        anchored.row_absolute = true;

        let here = anchored.store(Origin::at(0, 1));
        let far = anchored.store(Origin::at(500, 7));
        assert_eq!(
            here, far,
            "an anchored reference stored differently by position"
        );
        assert_eq!(here.row, 0);
        assert_eq!(here.col, 0);
    }

    #[test]
    fn a_mixed_reference_normalises_one_axis() {
        let mut mixed = resolved(3, 0);
        mixed.col_absolute = true;
        let stored = mixed.store(Origin::at(5, 2));
        assert_eq!(stored.col, 0, "the anchored column kept its address");
        assert_eq!(stored.row, -2, "the relative row became an offset");
    }

    #[test]
    fn storing_then_resolving_returns_the_original() {
        for row_absolute in [false, true] {
            for col_absolute in [false, true] {
                for origin in [Origin::at(0, 0), Origin::at(4, 9), Origin::at(1000, 3)] {
                    let mut original = resolved(7, 5);
                    original.row_absolute = row_absolute;
                    original.col_absolute = col_absolute;

                    let round = original.store(origin).resolve(origin);
                    assert_eq!(
                        round.as_ref(),
                        Some(&original),
                        "r{row_absolute} c{col_absolute} at {origin:?} did not survive"
                    );
                }
            }
        }
    }

    #[test]
    fn a_reference_off_the_sheet_does_not_wrap() {
        let one_left = resolved(0, 0).store(Origin::at(0, 1));
        assert!(
            one_left.resolve(Origin::at(0, 1)).is_some(),
            "B1 can see A1"
        );
        assert!(
            one_left.resolve(Origin::at(0, 0)).is_none(),
            "one column left of A wrapped instead of failing"
        );

        let one_up = resolved(0, 0).store(Origin::at(1, 0));
        assert!(
            one_up.resolve(Origin::at(0, 0)).is_none(),
            "one row above row 1 wrapped"
        );
    }

    #[test]
    fn a_reference_past_the_last_row_does_not_resolve() {
        let one_down = resolved(1, 0).store(Origin::at(0, 0));
        assert!(
            one_down
                .resolve(Origin::at(crate::sheets::formula::reference::MAX_ROW, 0))
                .is_none(),
            "one row past the last row resolved to something"
        );
    }

    #[test]
    fn conversion_to_and_from_the_existing_reference_is_lossless() {
        let original = CellReference {
            sheet: Some("Sheet 2".to_owned()),
            col: 3,
            row: 11,
            col_absolute: true,
            row_absolute: false,
            row_implicit: false,
            col_implicit: true,
        };
        let there: ResolvedRef = (&original).into();
        let back: CellReference = (&there).into();
        assert_eq!(back, original);
    }
}

#[cfg(test)]
mod wire_identity {
    use super::*;
    use crate::sheets::formula::reference::CellReference;

    #[test]
    fn a_reference_stored_at_the_zero_origin_serialises_as_the_absolute_one() {
        let cases = [
            CellReference {
                sheet: None,
                col: 0,
                row: 0,
                col_absolute: false,
                row_absolute: false,
                row_implicit: false,
                col_implicit: false,
            },
            CellReference {
                sheet: None,
                col: 2,
                row: 2,
                col_absolute: true,
                row_absolute: true,
                row_implicit: false,
                col_implicit: false,
            },
            CellReference {
                sheet: None,
                col: 5,
                row: 9,
                col_absolute: true,
                row_absolute: false,
                row_implicit: false,
                col_implicit: false,
            },
            CellReference {
                sheet: Some("Sheet2".into()),
                col: 1,
                row: 7,
                col_absolute: false,
                row_absolute: true,
                row_implicit: false,
                col_implicit: false,
            },
            CellReference {
                sheet: None,
                col: 3,
                row: 0,
                col_absolute: false,
                row_absolute: false,
                row_implicit: true,
                col_implicit: false,
            },
            CellReference {
                sheet: None,
                col: 0,
                row: 4,
                col_absolute: false,
                row_absolute: false,
                row_implicit: false,
                col_implicit: true,
            },
        ];
        for absolute in cases {
            let stored = ResolvedRef::from(&absolute).store(Origin::at(0, 0));
            assert_eq!(
                serde_json::to_string(&stored).unwrap(),
                serde_json::to_string(&absolute).unwrap(),
                "the zero-origin form must be byte-identical to the absolute one: {absolute:?}"
            );
        }
    }

    #[test]
    fn the_absolute_encoding_reads_back_as_the_zero_origin_form() {
        let absolute = CellReference {
            sheet: Some("S".into()),
            col: 4,
            row: 6,
            col_absolute: true,
            row_absolute: false,
            row_implicit: false,
            col_implicit: false,
        };
        let json = serde_json::to_string(&absolute).unwrap();
        let stored: StoredRef = serde_json::from_str(&json).unwrap();
        let back = stored.resolve(Origin::at(0, 0)).expect("on the sheet");
        assert_eq!(back, ResolvedRef::from(&absolute));
    }
}

#[cfg(test)]
mod implicit_axes {
    use super::*;
    use crate::sheets::formula::reference::{CellReference, MAX_ROW};

    #[test]
    fn an_unnamed_axis_holds_while_a_named_one_follows() {
        let whole_column_end = CellReference {
            sheet: None,
            col: 0,
            row: MAX_ROW,
            col_absolute: false,
            row_absolute: false,
            row_implicit: true,
            col_implicit: false,
        };
        let stored = StoredRef::absolute(&whole_column_end);
        for origin in [Origin::at(0, 0), Origin::at(5, 0), Origin::at(1_000, 3)] {
            let back = stored
                .resolve(origin)
                .expect("a whole column is on the sheet");
            assert_eq!(back.row, MAX_ROW, "the row placeholder moved at {origin:?}");
            assert_eq!(back.col, origin.col, "the named axis stopped following");
        }
    }
}
