use misty_office::docs::layout::model::{ModelPos, ModelRange};
use misty_office::docs::layout::shape::ParleyShaper;
use misty_office::docs::layout::text::{
    Decoration, FontId, Glyph, LineConstraints, LineShaper, StyledRun, TextAlignment,
};
use misty_office::docs::layout::units::Twip;
use misty_office::docs::model::NodeId;

const CASES: [(&str, &str); 4] = [
    ("Han", "中文字"),
    ("Hiragana", "あいう"),
    ("Katakana", "アイウ"),
    ("Hangul", "한글"),
];

fn run(text: &str) -> StyledRun<'_> {
    StyledRun {
        text: text.into(),
        requested_family: None,
        requested_family_kind: None,
        font: FontId(0),
        size: Twip::from_points(14),
        character_scale_percent: 100,
        bold: false,
        italic: false,
        letter_spacing: Twip::ZERO,
        color: [0, 0, 0, 255],
        decoration: Decoration::default(),
        highlight: None,
        shading: None,
        baseline_shift: Twip::ZERO,
    }
}

fn shape(shaper: &ParleyShaper, text: &str) -> Vec<(FontId, Glyph)> {
    let node = NodeId::from_parts(1, 1).unwrap();
    let layout = shaper.shape_paragraph(
        &[run(text)],
        LineConstraints {
            max_width: Twip::from_points(600),
            alignment: TextAlignment::Start,
            ..LineConstraints::default()
        },
        ModelRange::new(ModelPos::new(node, 0), ModelPos::new(node, 0)),
    );
    layout
        .lines
        .iter()
        .flat_map(|line| &line.runs)
        .flat_map(|r| r.glyphs.iter().map(move |g| (r.font, *g)))
        .collect()
}

#[test]
fn cjk_is_tofu_and_reported_when_no_face_is_registered() {
    let shaper = ParleyShaper::without_system_fonts();
    for (script, text) in CASES {
        let glyphs = shape(&shaper, text);
        assert!(
            glyphs.iter().any(|(_, glyph)| glyph.id == 0),
            "{script}: the premise of this test is that the bundle cannot draw {text:?}; \
             if this fails, a CJK face has entered the bundle and the provisioning \
             decision (browser fetches CJK over the network) needs re-reading",
        );
    }
    let missing = shaper.registry().missing_coverage();
    for (script, text) in CASES {
        for ch in text.chars() {
            assert!(
                missing.contains(&ch),
                "{script}: U+{:04X} could not be drawn and was not reported, so no host \
                 would ever fetch a face for it — the loss report understates the loss",
                ch as u32,
            );
        }
    }
}
