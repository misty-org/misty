use misty_office::docs::layout::fonts::NOTO_EMOJI;
use misty_office::docs::layout::model::{ModelPos, ModelRange};
use misty_office::docs::layout::shape::ParleyShaper;
use misty_office::docs::layout::text::{
    Decoration, FontId, Glyph, LineConstraints, LineShaper, StyledRun, TextAlignment,
};
use misty_office::docs::layout::units::Twip;
use misty_office::docs::model::NodeId;

const CASES: [(&str, &str); 5] = [
    ("lone scalar", "\u{1f600}"),
    ("ZWJ sequence", "\u{1f469}\u{200d}\u{1f4bb}"),
    ("skin-tone modifier", "\u{1f44d}\u{1f3fd}"),
    ("emoji-presentation sequence", "\u{2764}\u{fe0f}"),
    ("regional-indicator pair", "\u{1f1ec}\u{1f1e7}"),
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
fn every_emoji_shape_draws_from_the_bundled_emoji_face() {
    let shaper = ParleyShaper::without_system_fonts();
    for (name, text) in CASES {
        let glyphs = shape(&shaper, text);
        assert!(!glyphs.is_empty(), "{name}: shaped to nothing");
        for (font, glyph) in &glyphs {
            assert_ne!(
                glyph.id, 0,
                "{name} ({text:?}) shaped to .notdef — this is the tofu the owner saw",
            );
            assert!(
                NOTO_EMOJI.contains(*font),
                "{name} ({text:?}) resolved to {font:?}, not the bundled emoji family \
                 ({:?}..) — the renderer would outline that glyph id from the wrong face",
                NOTO_EMOJI.face_id(false, false),
            );
        }
    }
}

#[test]
fn an_emoji_is_one_cluster_however_many_scalars_it_has() {
    let shaper = ParleyShaper::without_system_fonts();
    for (name, text) in CASES {
        let padded = format!("A{text}B");
        let glyphs = shape(&shaper, &padded);
        let clusters: Vec<u32> = glyphs.iter().map(|(_, g)| g.cluster).collect();
        let emoji_start = 'A'.len_utf8() as u32;
        let emoji_end = emoji_start + text.len() as u32;

        let emoji_clusters: Vec<u32> = clusters
            .iter()
            .copied()
            .filter(|c| *c >= emoji_start && *c < emoji_end)
            .collect();
        assert!(
            !emoji_clusters.is_empty(),
            "{name}: no glyph anchored inside the emoji"
        );
        assert!(
            emoji_clusters.iter().all(|c| *c == emoji_start),
            "{name} ({text:?}) split into clusters {emoji_clusters:?}; a caret would \
             stop inside it and a backspace would leave part of it behind",
        );
        assert!(
            clusters.contains(&emoji_end),
            "{name} ({text:?}): the character after the emoji should anchor at \
             {emoji_end}, got {clusters:?}",
        );
    }
}

#[test]
fn coverage_reporting_names_every_scalar_of_a_degraded_emoji() {
    let shaper = ParleyShaper::without_system_fonts();
    for (_, text) in CASES {
        let _ = shape(&shaper, text);
    }
    let missing = shaper.registry().missing_coverage();
    for (name, text) in CASES {
        for ch in text.chars() {
            assert!(
                missing.contains(&ch),
                "{name}: {ch:?} (U+{:04X}) is drawn by the monochrome stand-in but was \
                 not reported, so no host would ever fetch a colour face for it",
                ch as u32,
            );
        }
    }
}

#[test]
fn an_uncovered_script_is_reported_scalar_for_scalar() {
    let shaper = ParleyShaper::without_system_fonts();
    let text = "\u{939}\u{93f}\u{928}\u{94d}\u{926}\u{940}";
    let glyphs = shape(&shaper, text);
    assert!(
        glyphs.iter().any(|(_, glyph)| glyph.id == 0),
        "the premise of this test is that nothing covers Devanagari here",
    );
    let missing = shaper.registry().missing_coverage();
    for ch in text.chars() {
        assert!(
            missing.contains(&ch),
            "U+{:04X} could not be drawn and was not reported — the loss report \
             understates the loss",
            ch as u32,
        );
    }
}

#[test]
fn ordinary_text_reports_no_coverage_gap() {
    let shaper = ParleyShaper::without_system_fonts();
    let _ = shape(&shaper, "The quick brown fox jumps over the lazy dog. 123");
    assert_eq!(
        shaper.registry().missing_coverage(),
        Vec::<char>::new(),
        "plain Latin text must not ask a host to fetch anything",
    );
}

#[test]
fn form_ballot_boxes_and_check_marks_draw_from_the_bundled_symbol_face() {
    use misty_office::docs::layout::fonts::NOTO_SYMBOLS;
    let shaper = ParleyShaper::without_system_fonts();
    for text in ["\u{2610}", "\u{2612}", "\u{2713}", "\u{2715}"] {
        let glyphs = shape(&shaper, text);
        assert!(!glyphs.is_empty(), "{text:?} shaped to nothing");
        for (font, glyph) in &glyphs {
            assert_ne!(glyph.id, 0, "{text:?} shaped to .notdef");
            assert!(
                NOTO_SYMBOLS.contains(*font),
                "{text:?} resolved to {font:?}, not the bundled symbol family"
            );
        }
    }
    let glyphs = shape(&shaper, "\u{2714}");
    assert!(
        glyphs.iter().all(|(font, _)| NOTO_EMOJI.contains(*font)),
        "a heavy check mark the emoji base covers stays with it: {glyphs:?}"
    );
}
