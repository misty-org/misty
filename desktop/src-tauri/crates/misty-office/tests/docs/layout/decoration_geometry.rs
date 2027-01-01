use misty_office::docs::layout::block::BlockFragment;
use misty_office::docs::layout::compose::compose_page;
use misty_office::docs::layout::display::PaintItem;
use misty_office::docs::layout::document_layout::paginate_document;
use misty_office::docs::layout::hittest::LayoutSnapshot;
use misty_office::docs::layout::model::{ModelPos, ModelRange};
use misty_office::docs::layout::shape::ParleyShaper;
use misty_office::docs::model::NodeId;
use misty_office::docs::model::v1::{
    BlockNode, Definitions, Document, InlineNode, LineRule, Paragraph, ParagraphProperties, Run,
    RunProperties, Spacing,
};

fn node(id: u64) -> NodeId {
    NodeId::from_parts(id, 1).unwrap()
}

fn sized_run(id: u64, text: &str, half_points: Option<u32>) -> InlineNode {
    InlineNode::Run(Run {
        id: node(id),
        properties: RunProperties {
            size_half_points: half_points,
            ..RunProperties::default()
        }
        .into(),
        text: text.to_owned(),
    })
}

fn paragraph(id: u64, spacing: Option<Spacing>, inlines: Vec<InlineNode>) -> BlockNode {
    BlockNode::Paragraph(Paragraph {
        id: node(id),
        properties: ParagraphProperties {
            spacing,
            ..ParagraphProperties::default()
        }
        .into(),
        inlines,
    })
}

fn auto_multiple(percent: u16) -> Spacing {
    Spacing {
        line_percent: Some(percent),
        ..Spacing::default()
    }
}

struct Measured {
    painted_baseline: i32,
    decoration: (i32, i32),
    selection: (i32, i32),
    decoration_x: (i32, i32),
    selection_x: (i32, i32),
    caret: (i32, i32),
    line: (i32, i32, i32),
}

fn measure(block: BlockNode, start: u32, end: u32) -> Measured {
    let id = match &block {
        BlockNode::Paragraph(p) => p.id,
        _ => panic!("the fixture is a paragraph"),
    };
    let doc = Document::new(node(1), vec![block], Definitions::default()).expect("a document");
    let shaper = ParleyShaper::new();
    let layout = paginate_document(&doc, &shaper);
    let page = &layout.pages[0];
    let snap = LayoutSnapshot::new(&layout);
    let range = ModelRange::new(ModelPos::new(id, start), ModelPos::new(id, end));

    let painted_baseline = compose_page(page)
        .items
        .iter()
        .find_map(|item| match item {
            PaintItem::Glyphs { run } => Some(run.origin.y.raw()),
            _ => None,
        })
        .expect("the paragraph painted a glyph run");

    let decoration = snap.decoration_rects(range);
    let selection = snap.selection_rects(range);
    assert_eq!(decoration.len(), 1, "the fixture is one line");
    assert_eq!(selection.len(), 1, "the fixture is one line");
    let caret = snap.caret_rect(ModelPos::new(id, start)).expect("a caret");

    let line = match &page.placed[0].fragment {
        BlockFragment::Paragraph { lines, .. } => {
            let first = &lines.lines[0];
            (first.ascent.raw(), first.descent.raw(), first.height.raw())
        }
        _ => panic!("the fixture is a paragraph"),
    };

    Measured {
        painted_baseline,
        decoration: (
            decoration[0].1.origin.y.raw(),
            decoration[0].1.bottom().raw(),
        ),
        selection: (selection[0].1.origin.y.raw(), selection[0].1.bottom().raw()),
        decoration_x: (
            decoration[0].1.origin.x.raw(),
            decoration[0].1.right().raw(),
        ),
        selection_x: (selection[0].1.origin.x.raw(), selection[0].1.right().raw()),
        caret: (caret.1.origin.y.raw(), caret.1.bottom().raw()),
        line,
    }
}

fn eleven_point(id: u64, spacing: Option<Spacing>) -> Measured {
    measure(
        paragraph(
            id,
            spacing,
            vec![sized_run(id + 1, "mispelled word here", None)],
        ),
        0,
        9,
    )
}

#[test]
fn a_mark_sits_in_the_marked_runs_descender_space_not_at_the_line_box_bottom() {
    for (name, spacing) in [
        ("single", None),
        ("1.15x", Some(auto_multiple(115))),
        ("1.5x", Some(auto_multiple(150))),
        ("double", Some(auto_multiple(200))),
    ] {
        let m = eleven_point(100, spacing);
        let (ascent, descent, height) = m.line;
        let below = m.decoration.1 - m.painted_baseline;

        assert_eq!(
            m.decoration.0,
            m.painted_baseline - ascent,
            "{name}: the mark's top must be one ascent above the painted baseline",
        );
        assert!(
            below > 0 && below <= descent,
            "{name}: the mark must end inside the run's descender space \
             (ended {below} twips below the baseline, descent is {descent})",
        );

        assert_eq!(
            m.selection.1 - m.selection.0,
            height,
            "{name}: a SELECTION rect is still the line box — a region fill \
             covers the leading, which is what Word and Docs do",
        );
        if height > ascent + descent {
            assert!(
                m.decoration.1 < m.selection.1,
                "{name}: the mark ({:?}) must sit strictly above the line box \
                 bottom ({:?}) on a leaded line — this is the reported defect",
                m.decoration,
                m.selection,
            );
        }

        assert_eq!(
            m.decoration_x, m.selection_x,
            "{name}: the mark's horizontal span must match the selection's",
        );

        assert!(
            m.caret.0 <= m.painted_baseline && m.caret.1 > m.painted_baseline,
            "{name}: the caret must straddle the painted baseline (got {:?}, baseline {})",
            m.caret,
            m.painted_baseline,
        );
    }
}

#[test]
fn the_marks_offset_below_the_baseline_does_not_change_with_line_spacing() {
    let offsets: Vec<(&str, i32, i32)> = [
        ("single", None),
        ("1.15x", Some(auto_multiple(115))),
        ("1.5x", Some(auto_multiple(150))),
        ("double", Some(auto_multiple(200))),
    ]
    .into_iter()
    .map(|(name, spacing)| {
        let m = eleven_point(200, spacing);
        (
            name,
            m.decoration.1 - m.painted_baseline,
            m.selection.1 - m.painted_baseline,
        )
    })
    .collect();

    let (_, first_mark, _) = offsets[0];
    for (name, mark, region) in &offsets {
        assert_eq!(
            *mark, first_mark,
            "{name}: the mark's distance below the baseline must be the same at \
             every line spacing (got {mark}, single is {first_mark})",
        );
        assert!(
            *region >= *mark - 1,
            "{name}: the line box bottom cannot be above the text box bottom \
             (region {region}, mark {mark})",
        );
    }
    let (_, _, single_region) = offsets[0];
    let (_, _, double_region) = offsets[3];
    assert!(
        double_region > single_region + 200,
        "the fixture must actually gain leading at double spacing, or the \
         invariance above proves nothing (single {single_region}, double {double_region})",
    );
}

#[test]
fn a_mark_is_charged_its_own_run_not_the_tallest_one_on_the_line() {
    let mixed = measure(
        paragraph(
            300,
            None,
            vec![
                sized_run(301, "mispelled ", None),
                sized_run(302, "BIG", Some(56)),
            ],
        ),
        0,
        9,
    );
    let plain = eleven_point(310, None);

    assert!(
        mixed.line.1 > plain.line.1,
        "the fixture must really have a deeper LINE descent than the 11pt run \
         ({} vs {}), or this test proves nothing",
        mixed.line.1,
        plain.line.1,
    );
    assert_eq!(
        mixed.decoration.1 - mixed.painted_baseline,
        plain.decoration.1 - plain.painted_baseline,
        "the 11pt word must be marked at its own descent whether or not 28pt \
         text shares the line",
    );
    assert!(
        mixed.selection.1 - mixed.painted_baseline > mixed.decoration.1 - mixed.painted_baseline,
        "the line box on the mixed-size line really is lower than the mark",
    );
}

#[test]
fn an_at_least_line_anchors_the_mark_and_the_caret_on_the_painted_baseline() {
    let m = measure(
        paragraph(
            400,
            Some(Spacing {
                line_rule: Some(LineRule::AtLeast),
                line_twips: Some(480),
                ..Spacing::default()
            }),
            vec![sized_run(401, "mispelled word here", None)],
        ),
        0,
        9,
    );
    let (ascent, descent, _) = m.line;

    assert!(
        m.painted_baseline - ascent > m.selection.0,
        "the fixture must really have an atLeast floor above the baseline \
         (painted baseline {}, line top {}, ascent {ascent})",
        m.painted_baseline,
        m.selection.0,
    );

    assert_eq!(
        m.decoration.0,
        m.painted_baseline - ascent,
        "the mark's top is one ascent above the PAINTED baseline",
    );
    let below = m.decoration.1 - m.painted_baseline;
    assert!(
        below > 0 && below <= descent,
        "the mark ends inside the descender space ({below} twips below the baseline)",
    );
    assert!(
        m.caret.0 <= m.painted_baseline && m.caret.1 > m.painted_baseline,
        "the caret straddles the painted baseline (got {:?}, baseline {})",
        m.caret,
        m.painted_baseline,
    );
}

#[test]
fn an_empty_or_inverted_range_marks_nothing() {
    let block = paragraph(500, None, vec![sized_run(501, "mispelled word", None)]);
    let doc = Document::new(node(1), vec![block], Definitions::default()).expect("a document");
    let layout = paginate_document(&doc, &ParleyShaper::new());
    let snap = LayoutSnapshot::new(&layout);
    let at = |start, end| {
        ModelRange::new(
            ModelPos::new(node(500), start),
            ModelPos::new(node(500), end),
        )
    };
    assert!(snap.decoration_rects(at(3, 3)).is_empty(), "empty range");
    assert_eq!(
        snap.decoration_rects(at(7, 2)).len(),
        snap.selection_rects(at(7, 2)).len(),
        "an inverted range answers the same way both APIs do",
    );
    assert_eq!(snap.decoration_rects(at(0, 9)).len(), 1);
}
