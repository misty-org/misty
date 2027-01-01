use super::*;

const PX: f32 = 10.0;

fn w(text: &str) -> f32 {
    advance_width(text, PX, false, false, None)
}

#[test]
fn nothing_is_no_wide() {
    assert_eq!(w(""), 0.0);
}

#[test]
fn an_impossible_size_measures_nothing() {
    for px in [0.0, -12.0, f32::NAN, f32::INFINITY] {
        assert_eq!(
            advance_width("Series 1", px, false, false, None),
            0.0,
            "px = {px}"
        );
    }
}

#[test]
fn more_text_is_wider() {
    assert!(w("Series 1") > w("S"));
    assert!(w("Revenue by region") > w("Revenue"));
}

#[test]
fn the_longest_name_measures_widest() {
    let names = ["Q1", "Revenue by region", "Cost"];
    let widest = names
        .iter()
        .max_by(|a, b| w(a).partial_cmp(&w(b)).unwrap())
        .unwrap();
    assert_eq!(*widest, "Revenue by region");
}

#[test]
fn width_scales_with_size() {
    let small = advance_width("Series 1", 10.0, false, false, None);
    let large = advance_width("Series 1", 20.0, false, false, None);
    let ratio = large / small;
    assert!(
        (1.9..=2.1).contains(&ratio),
        "doubling the size scaled the width by {ratio}"
    );
}

#[test]
fn bold_is_never_narrower_than_regular() {
    let regular = advance_width("Revenue by region", PX, false, false, None);
    let bold = advance_width("Revenue by region", PX, true, false, None);
    assert!(bold >= regular, "bold {bold} < regular {regular}");
}

#[test]
fn an_uncovered_character_is_measured_as_nothing_rather_than_panicking() {
    let measured = advance_width("\u{F8FF}", PX, false, false, None);
    assert!(measured.is_finite(), "got {measured}");
}

#[test]
fn an_unbundled_family_still_measures() {
    for family in [
        Some("Arial"),
        Some("Helvetica Neue"),
        Some("Wingdings"),
        None,
    ] {
        let measured = advance_width("Series 1", PX, false, false, family);
        assert!(measured > 0.0, "{family:?} measured {measured}");
    }
}

#[test]
fn east_asian_font_names_lead_their_stack_with_the_mapped_cjk_face() {
    use crate::fonts::substitution::css_stack;
    for (name, face) in [
        ("游ゴシック", "Misty CJK JP Sans"),
        ("Yu Gothic", "Misty CJK JP Sans"),
        ("ＭＳ Ｐゴシック", "Misty CJK JP Sans"),
        ("Meiryo", "Misty CJK JP Sans"),
        ("ＭＳ 明朝", "Misty CJK JP Serif"),
        ("Yu Mincho", "Misty CJK JP Serif"),
        ("Microsoft YaHei", "Misty CJK SC Sans"),
        ("等线", "Misty CJK SC Sans"),
        ("SimSun", "Misty CJK SC Serif"),
        ("Microsoft JhengHei", "Misty CJK TC Sans"),
        ("PMingLiU", "Misty CJK TC Serif"),
        ("맑은 고딕", "Misty CJK KR Sans"),
        ("Batang", "Misty CJK KR Serif"),
    ] {
        let stack = css_stack(name);
        assert!(
            stack.starts_with(&format!("\"{face}\"")),
            "{name}: expected the stack to lead with {face}, got {stack}"
        );
        assert!(
            stack.contains(&format!("\"{name}\"")),
            "{name}: the requested name stays in the stack: {stack}"
        );
    }
}

#[test]
fn a_latin_font_stack_falls_back_to_the_cjk_faces() {
    let stack = crate::fonts::substitution::css_stack("Calibri");
    assert!(stack.starts_with("\"Carlito\", \"Calibri\""), "{stack}");
    for face in [
        "Misty CJK JP Sans",
        "Misty CJK SC Sans",
        "Misty CJK TC Sans",
        "Misty CJK KR Sans",
    ] {
        assert!(stack.contains(face), "{face} missing from {stack}");
    }
}

#[test]
fn cjk_text_measures_one_em_per_character_before_its_face_loads() {
    for (text, family, em) in [
        ("日本語", Some("Calibri"), 1.0),
        ("简体字", Some("Arial"), 1.0),
        ("한국어", None, 0.92),
        ("ひらがな", Some("游ゴシック"), 1.0),
    ] {
        let n = text.chars().count() as f32;
        let got = advance_width(text, 16.0, false, false, family);
        assert!(
            (got - 16.0 * n * em).abs() < 0.01,
            "{text} in {family:?}: {got}px, expected {}",
            16.0 * n * em
        );
    }
}
