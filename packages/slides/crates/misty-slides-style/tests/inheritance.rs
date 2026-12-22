//! BEH-01, BEH-02 and BEH-20 as tables: placeholder matching, inheritance order per
//! property family, and master-shape and background visibility.

use misty_slides_model::shape::{NodeKind, ObjectId, Placeholder, PlaceholderType as T, ShapeNode};
use misty_slides_model::slide::{CommonSlideData, SlideKind, SlidePart};
use misty_slides_style::{Chain, match_by_exact_type, match_by_index, match_by_type};

fn name_of(n: &ShapeNode) -> &str {
    n.non_visual
        .as_ref()
        .and_then(|v| v.name.as_deref())
        .unwrap_or("")
}

/// A part holding placeholders: `(name, kind, type, idx)`.
fn part_with(
    kind: SlideKind,
    ordinal: u32,
    items: &[(&str, NodeKind, Option<T>, Option<u32>)],
) -> SlidePart {
    let mut root = ShapeNode::new(
        ObjectId {
            part: ordinal,
            node: 1,
        },
        NodeKind::Group,
    );
    for (i, (name, node_kind, t, idx)) in items.iter().enumerate() {
        let mut n = ShapeNode::new(
            ObjectId {
                part: ordinal,
                node: u32::try_from(i).unwrap() + 2,
            },
            *node_kind,
        );
        n.non_visual = Some(misty_slides_model::shape::NonVisualDrawing {
            name: Some((*name).to_owned()),
            ..Default::default()
        });
        n.app = Some(misty_slides_model::shape::AppNonVisual {
            placeholder: Some(Placeholder {
                placeholder_type: *t,
                idx: *idx,
                ..Placeholder::default()
            }),
            ..Default::default()
        });
        root.children.push(n);
    }
    let mut p = SlidePart::new(ObjectId::part(ordinal), kind);
    p.common = Some(CommonSlideData {
        name: None,
        background: None,
        shape_tree: Some(root),
        controls: Vec::new(),
    });
    p
}

/// A slide placeholder case: what it is, its type, idx and kind, the layout match.
type SlideCase<'a> = (&'a str, Option<T>, Option<u32>, NodeKind, Option<&'a str>);

/// BEH-01: slide to layout by `idx` (MS-OI29500, Part 1 Section 19.3.1.36), layout to master by
/// type then class (Inferred), notes slide to notes master by type (documented).
#[test]
fn beh_01_placeholder_matching_table() {
    use NodeKind::{Connector, Shape};
    let layout = part_with(
        SlideKind::Layout,
        1,
        &[
            ("L title", Shape, Some(T::Title), None),
            ("L obj 1", Shape, None, Some(1)),
            ("L body 2", Shape, Some(T::Body), Some(2)),
            ("L max", Shape, Some(T::Body), Some(u32::MAX)),
            ("L dt 10", Shape, Some(T::Dt), Some(10)),
        ],
    );
    // (case, slide placeholder type, idx, node kind, expected layout match)
    let slide_cases: &[SlideCase<'_>] = &[
        (
            "absent idx is 0, matching the title",
            Some(T::Title),
            None,
            Shape,
            Some("L title"),
        ),
        (
            "idx alone matches, type left obj",
            None,
            Some(1),
            Shape,
            Some("L obj 1"),
        ),
        (
            "idx wins over a differing type",
            Some(T::Body),
            Some(1),
            Shape,
            Some("L obj 1"),
        ),
        (
            "same type, other idx: no match",
            Some(T::Body),
            Some(3),
            Shape,
            None,
        ),
        (
            "a date by idx",
            Some(T::Dt),
            Some(10),
            Shape,
            Some("L dt 10"),
        ),
        (
            "idx 4294967295 matches nothing",
            Some(T::Body),
            Some(u32::MAX),
            Shape,
            None,
        ),
        (
            "a connector is never a placeholder",
            None,
            Some(1),
            Connector,
            None,
        ),
        (
            "a title by type with another idx: no match",
            Some(T::Title),
            Some(5),
            Shape,
            None,
        ),
    ];
    for (case, t, idx, kind, expected) in slide_cases {
        let slide = part_with(SlideKind::Slide, 2, &[("S", *kind, *t, *idx)]);
        let node = &slide.shape_tree().unwrap().children[0];
        let chain = Chain {
            slide: Some(&slide),
            layout: Some(&layout),
            master: None,
        };
        let got = chain.inherited(node).layout.map(name_of);
        assert_eq!(got, *expected, "{case}");
        let direct = node
            .placeholder()
            .filter(|_| *kind == Shape)
            .and_then(|ph| match_by_index(ph, &layout))
            .map(name_of);
        assert_eq!(direct, *expected, "{case}, directly");
    }

    let master = part_with(
        SlideKind::Master,
        0,
        &[
            ("M title", Shape, Some(T::Title), None),
            ("M body", Shape, Some(T::Body), Some(1)),
            ("M dt", Shape, Some(T::Dt), Some(2)),
            ("M ftr", Shape, Some(T::Ftr), Some(3)),
            ("M sldNum", Shape, Some(T::SldNum), Some(4)),
        ],
    );
    let layout_cases: &[(Option<T>, Option<u32>, Option<&str>)] = &[
        (Some(T::Title), None, Some("M title")),
        (Some(T::CtrTitle), None, Some("M title")),
        (Some(T::SubTitle), Some(1), Some("M body")),
        (None, Some(1), Some("M body")),
        (Some(T::Pic), Some(13), Some("M body")),
        (Some(T::Tbl), Some(14), Some("M body")),
        (Some(T::Dt), Some(10), Some("M dt")),
        (Some(T::Ftr), Some(11), Some("M ftr")),
        (Some(T::SldNum), Some(12), Some("M sldNum")),
        (Some(T::Hdr), None, None),
        (Some(T::SldImg), None, None),
    ];
    for (t, idx, expected) in layout_cases {
        let ph = Placeholder {
            placeholder_type: *t,
            idx: *idx,
            ..Placeholder::default()
        };
        assert_eq!(match_by_type(&ph, &master).map(name_of), *expected, "{t:?}");
    }
    // A slide's master counterpart is its layout counterpart's.
    let slide = part_with(SlideKind::Slide, 2, &[("S", Shape, None, Some(2))]);
    let chain = Chain {
        slide: Some(&slide),
        layout: Some(&layout),
        master: Some(&master),
    };
    let found = chain.inherited(&slide.shape_tree().unwrap().children[0]);
    assert_eq!(
        (found.layout.map(name_of), found.master.map(name_of)),
        (Some("L body 2"), Some("M body"))
    );

    // Notes: by exact type, never by idx.
    let notes_master = part_with(
        SlideKind::NotesMaster,
        3,
        &[
            ("NM sldImg", Shape, Some(T::SldImg), Some(2)),
            ("NM body", Shape, Some(T::Body), Some(3)),
        ],
    );
    let notes = part_with(
        SlideKind::Notes,
        4,
        &[
            ("N body", Shape, Some(T::Body), Some(1)),
            ("N img", Shape, Some(T::SldImg), None),
            ("N obj", Shape, None, Some(3)),
        ],
    );
    let chain = Chain {
        slide: Some(&notes),
        layout: None,
        master: Some(&notes_master),
    };
    let got: Vec<Option<&str>> = notes
        .shape_tree()
        .unwrap()
        .children
        .iter()
        .map(|n| chain.inherited(n).master.map(name_of))
        .collect();
    assert_eq!(got, [Some("NM body"), Some("NM sldImg"), None]);
    let body = Placeholder {
        placeholder_type: Some(T::Body),
        ..Placeholder::default()
    };
    assert_eq!(
        match_by_exact_type(&body, &notes_master).map(name_of),
        Some("NM body")
    );
}
