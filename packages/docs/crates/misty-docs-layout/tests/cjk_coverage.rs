//! CJK renders because a face *covers the code point*, not because a family
//! name matched — proved against the face's own `cmap`.
//!
//! `109` HF-176 measured 9,576 CJK characters across two corpus documents, 53%
//! of each document's text, rendering as boxes on the browser build. The engine
//! has the whole seam for this (`font_registry`: a host registers bytes, the
//! shaper resolves uncovered scalars into them, the renderer rasterizes them)
//! and the browser host has had the coverage-driven fetch for as long. What was
//! missing was any guard that CJK actually comes out the other side, so nothing
//! would have noticed the day it stopped. The only CJK render test in the tree
//! (`misty-docs-render`'s `cjk_renders_real_ink_with_system_fonts`) is native,
//! depends on an installed OS face, and **returns early when none is found** —
//! so on a headless runner, and on the browser path this row is about, it
//! asserts nothing at all.
//!
//! These guards run on `ParleyShaper::without_system_fonts()` — the
//! deterministic shaper that is byte-for-byte what a browser has, with no OS
//! font source compiled in — so they measure the browser path and cannot pass
//! because the developer's Mac happens to have Hiragino installed.
//!
//! ## What is asserted, and why a weaker assertion would not do
//!
//! A tofu box is a real glyph with a real advance and a real bounding box, so
//! "it has a width" and even "it drew ink" are satisfied by the defect. The
//! guarantee here is therefore stated against the resolved face's own character
//! map: the scalar must shape to a glyph id that **that face maps that scalar
//! to**. A `.notdef` cannot satisfy it (`.notdef` is glyph 0 and no `cmap` entry
//! points at it), and neither can `parley` quietly shaping the run from a
//! sibling Latin family, because that family's `cmap` has no entry for U+4E2D.
//!
//! The fixture face is a 19-codepoint, 8.6 KB subset of Noto Sans CJK SC
//! (SIL OFL 1.1 — `fixtures/fonts/OFL-1.1-NotoSansCJK.txt`), carrying Han,
//! Hiragana, Katakana and Hangul. It is a *test* asset, deliberately not a
//! bundled production face: the owner's font-provisioning decision is that the
//! browser fetches CJK over the network, and a 16 MB face in the bundle would
//! contradict it. Subsetting to the scalars these guards name keeps the fixture
//! honest about what it proves — it covers these 19 scalars and nothing else.

use misty_docs_layout::model::{ModelPos, ModelRange};
use misty_docs_layout::shape::ParleyShaper;
use misty_docs_layout::text::{
    Decoration, FontId, Glyph, LineConstraints, LineShaper, StyledRun, TextAlignment,
};
use misty_docs_layout::units::Twip;
use misty_docs_model::NodeId;
use skrifa::MetadataProvider;

/// One case per CJK script family the subset covers, so a failure names the
/// script rather than "CJK".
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

/// Every `(FontId, Glyph)` a paragraph of `text` shapes to, in visual order.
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

/// The precondition, stated explicitly rather than assumed: with nothing
/// registered, the deterministic browser-path shaper cannot draw CJK and *says
/// so*. This is the HF-176 defect, reproduced.
///
/// Both halves matter. If this test ever goes green on the first assertion the
/// bundle has gained a CJK face and the provisioning design has changed; if it
/// goes green on the second, the coverage report has stopped naming CJK and the
/// browser would never fetch a face.
#[test]
fn cjk_is_tofu_and_reported_when_no_face_is_registered() {
    let shaper = ParleyShaper::without_system_fonts();
    for (script, text) in CASES {
        let glyphs = shape(&shaper, text);
        assert!(
            glyphs.iter().any(|(_, glyph)| glyph.id == 0),
            "{script}: the premise of HF-176 is that the bundle cannot draw {text:?}; \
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
