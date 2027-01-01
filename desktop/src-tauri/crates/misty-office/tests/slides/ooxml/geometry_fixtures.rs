use misty_office::slides::geometry::Diagnostic;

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
