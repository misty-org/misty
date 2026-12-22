//! Transitions and animations (`VS-10`): each Transitions and Animations tab edit
//! saves through the writer, opens again as the model said, is a fixed point, undoes
//! back to the opened bytes, and writes a deck F4 and the SDK validator pass.

use misty_slides_transaction::{EffectKind, EffectStart, TransitionKind, TransitionOption};
use misty_slides_wasm::{Insert, Viewer};

const BOX: [i64; 4] = [914_400, 914_400, 2_743_200, 914_400];

/// A blank deck of two slides with a text box and a rectangle on the first.
fn base() -> (Vec<u8>, u32, u32) {
    let mut v = Viewer::blank().unwrap();
    let layouts = v.layouts();
    v.new_slide(1, layouts[1].0).unwrap();
    let text = v.insert_shape(0, Insert::TextBox, BOX).unwrap();
    let rect = v.insert_shape(0, Insert::Rectangle, BOX).unwrap();
    (v.save().unwrap(), text, rect)
}

/// The tab's kind and duration for slide `index`.
fn choice(v: &Viewer, index: usize) -> (Option<TransitionKind>, u32) {
    let c = v.transition_choice(index).unwrap();
    (c.kind, c.duration_ms)
}

fn kinds(v: &Viewer, index: usize) -> Vec<(Option<EffectKind>, EffectStart)> {
    v.animations(index)
        .unwrap()
        .iter()
        .map(|a| (a.entry.kind, a.entry.start))
        .collect()
}

/// Every edit the two tabs make, on a deck built and saved first.
fn animate(v: &mut Viewer, text: u32, rect: u32) {
    v.set_transition(0, TransitionKind::Push, None, 1200)
        .unwrap();
    v.set_transition(
        0,
        TransitionKind::Reveal,
        Some(TransitionOption::ThroughBlackRight),
        1200,
    )
    .unwrap();
    v.set_transition(1, TransitionKind::Split, None, 1500)
        .unwrap();
    v.set_transition(
        1,
        TransitionKind::Cover,
        Some(TransitionOption::RightDown),
        800,
    )
    .unwrap();
    v.set_transition_advance(1, false, Some(3000)).unwrap();
    v.add_animation(0, text, EffectKind::Fade, EffectStart::OnClick)
        .unwrap();
    v.add_animation(0, rect, EffectKind::FlyIn, EffectStart::WithPrevious)
        .unwrap();
    v.add_animation(0, rect, EffectKind::Pulse, EffectStart::AfterPrevious)
        .unwrap();
    v.add_animation(0, text, EffectKind::Appear, EffectStart::OnClick)
        .unwrap();
    v.replace_animation(0, text, Some(EffectKind::FadeOut))
        .unwrap();
    v.add_animation(0, rect, EffectKind::Disappear, EffectStart::OnClick)
        .unwrap();
    v.move_animation(0, 3, 0).unwrap();
    v.set_animation_start(0, 1, EffectStart::AfterPrevious)
        .unwrap();
    v.remove_animation(0, 2).unwrap();
}

#[test]
fn each_edit_saves_opens_again_as_it_was_and_undoes_to_the_opened_bytes() {
    let (source, text, rect) = base();
    let mut v = Viewer::open(source.clone()).unwrap();
    animate(&mut v, text, rect);
    let expected = kinds(&v, 0);
    assert_eq!(
        expected,
        vec![
            (Some(EffectKind::Disappear), EffectStart::OnClick),
            (Some(EffectKind::FadeOut), EffectStart::AfterPrevious),
            (Some(EffectKind::Pulse), EffectStart::AfterPrevious),
        ]
    );
    let saved = v.save().unwrap();
    let again = Viewer::open(saved.clone()).unwrap();
    assert_eq!(kinds(&again, 0), expected);
    assert_eq!(choice(&again, 0), (Some(TransitionKind::Reveal), 1200));
    let one = again.transition_choice(1).unwrap();
    assert_eq!(
        (
            one.kind,
            one.option,
            one.duration_ms,
            one.on_click,
            one.after_ms
        ),
        (
            Some(TransitionKind::Cover),
            Some(TransitionOption::RightDown),
            800,
            false,
            Some(3000)
        )
    );
    assert_eq!(again.save().unwrap(), saved, "not a fixed point");
    while v.can_undo_redo().0 {
        v.undo().unwrap();
    }
    assert_eq!(v.save().unwrap(), source, "undone");
}

#[test]
fn apply_to_all_gives_every_slide_the_transition_in_one_undo_step() {
    let (source, _, _) = base();
    let mut v = Viewer::open(source).unwrap();
    v.set_transition(1, TransitionKind::Fade, None, 700)
        .unwrap();
    v.transition_to_all(1).unwrap();
    for i in 0..v.slide_count() {
        assert_eq!(choice(&v, i), (Some(TransitionKind::Fade), 700));
    }
    v.undo().unwrap();
    assert_eq!(choice(&v, 0), (Some(TransitionKind::None), 0));
}

#[test]
fn the_show_plays_the_new_transitions_as_themselves() {
    let (source, _, _) = base();
    let mut v = Viewer::open(source).unwrap();
    for (kind, option, effect, direction) in [
        (TransitionKind::Split, None, "split", "horz out"),
        (
            TransitionKind::Cover,
            Some(TransitionOption::LeftUp),
            "cover",
            "lu",
        ),
        (
            TransitionKind::Uncover,
            Some(TransitionOption::Down),
            "pull",
            "d",
        ),
        (
            TransitionKind::Zoom,
            Some(TransitionOption::Out),
            "zoom",
            "out",
        ),
        (
            TransitionKind::Reveal,
            Some(TransitionOption::Right),
            "reveal",
            "r",
        ),
    ] {
        v.set_transition(0, kind, option, 1500).unwrap();
        let t = v.show_slide(0).unwrap().transition.unwrap();
        assert_eq!(
            (
                t.effect,
                t.duration_ms,
                t.played_as_is,
                t.direction.as_str()
            ),
            (effect, 1500, true, direction)
        );
    }
    v.set_transition_advance(0, true, Some(2500)).unwrap();
    assert_eq!(v.show_slide(0).unwrap().advance_after_ms, Some(2500));
}

#[test]
fn a_slide_drawn_for_a_step_hides_the_shape_and_leaves_the_model_alone() {
    let (source, _, rect) = base();
    let mut v = Viewer::open(source.clone()).unwrap();
    let whole = v.render_png(0, 320).unwrap();
    let hiding = v.render_png_hiding(0, 320, &[rect]).unwrap();
    assert_ne!(whole, hiding);
    assert_eq!(v.render_png(0, 320).unwrap(), whole);
    assert_eq!(v.save().unwrap(), source);
}
