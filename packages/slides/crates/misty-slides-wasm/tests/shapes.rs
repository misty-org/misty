//! PowerPoint's shape experience (`SHAPE-01`): every preset of the Shapes gallery inserts
//! and saves a deck that opens again and passes the SDK validator (F4); a dragged
//! adjust handle saves its `a:avLst` and reads back to the same handle; Shape Fill,
//! Outline and Styles save and undo.

use misty_slides_wasm::{Ends, ShapeBox, Viewer};

#[test]
fn only_placeholders_are_flagged_for_the_empty_text_prompt() {
    // The blank deck's Title Slide has two placeholders; a drawn shape is not one,
    // so "Click to add text" never shows over it.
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
