use misty_office::slides::wasm::{Ends, ShapeBox, Viewer};

#[test]
fn only_placeholders_are_flagged_for_the_empty_text_prompt() {
    let mut v = Viewer::blank().unwrap();
    let node = v
        .insert_preset(
            0,
            "rect",
            Ends::Plain,
            "Rectangle",
            [0, 0, 1_000_000, 1_000_000],
            (false, false),
        )
        .unwrap();
    let flagged = |b: &ShapeBox| b.flags & ShapeBox::PLACEHOLDER != 0;
    let shapes = v.shapes(0).unwrap();
    assert_eq!(shapes.iter().filter(|b| flagged(b)).count(), 2);
    let drawn = shapes.iter().find(|b| b.node == node).unwrap();
    assert!(!flagged(drawn));
}
