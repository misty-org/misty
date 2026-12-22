// `UX-003`'s engine tests: the Home tab's Font and Paragraph groups, and the
// clipboard and multiple-selection edits, each through the bridge's own methods,
// saved and read back.

use super::*;

#[test]
fn slides_copied_paste_within_the_deck_as_one_step_and_save() {
    let mut v = Viewer::blank().unwrap();
    v.new_slide(1, v.layout_of(0).unwrap()).unwrap();
    let clip = v.copy_slides(&[0, 1]).unwrap();
    assert_eq!(clip.len(), 2);
    let first = v.paste_slides(2, &clip).unwrap();
    assert_eq!((first, v.slide_count()), (2, 4));
    assert_eq!(v.shapes(2).unwrap().len(), v.shapes(0).unwrap().len());
    let saved = v.save().unwrap();
    assert_eq!(Viewer::open(saved).unwrap().slide_count(), 4);
    v.undo().unwrap();
    assert_eq!(v.slide_count(), 2, "one undo takes both back");
}
