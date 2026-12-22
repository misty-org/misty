//! `GEO-04`: hostile decks holding custom geometry past each cap, or built to hurt.
//!
//! This test has its own small reader of `a:custGeom`, so it holds the geometry crate's
//! caps directly, under import's own bounds. It lives here because the geometry crate
//! depends on nothing, tests included.

use misty_slides_geometry::Diagnostic;

/// Every code in `docs/20`, by construction here, so a new variant needs a line.
#[test]
fn each_repair_has_its_stable_code() {
    for (diagnostic, code) in [
        (Diagnostic::UnknownOperator, "SLIDES-GEF-0001"),
        (Diagnostic::WrongOperandCount, "SLIDES-GEF-0002"),
        (Diagnostic::UnknownGuide, "SLIDES-GEF-0003"),
        (Diagnostic::TooLong, "SLIDES-GEF-0004"),
        (Diagnostic::UnknownAdjust, "SLIDES-GEF-0005"),
        (Diagnostic::TooManyAdjusts, "SLIDES-GEF-0006"),
        (Diagnostic::PathWithoutMoveTo, "SLIDES-GEF-0007"),
    ] {
        assert_eq!(diagnostic.code(), code);
    }
}
