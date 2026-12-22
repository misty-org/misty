//! TP1 and convergence over the real model (`docs/24` §Text OT; `VS-09`).

use misty_slides_model::presentation::{Coordinate, Point, PositiveSize};
use misty_slides_model::shape::{NodeKind, ObjectId, ShapeNode, Transform};
use misty_slides_model::slide::{CommonSlideData, SlideKind, SlidePart, SlideParts};
use misty_slides_model::text::{
    CharacterProperties, Paragraph, TextBody, TextItem, TextRun, UnderlineType,
};

use super::wire::{Codec, Id, SlideEngine, WireAttribute, WireOp, WireTransform};
use super::{Engine, Replica, Side};
use crate::{Operation, apply};

const ROOT: ObjectId = ObjectId { part: 0, node: 1 };
const A: ObjectId = ObjectId { part: 0, node: 2 };
const B: ObjectId = ObjectId { part: 0, node: 3 };

fn run(text: &str, bold: Option<bool>) -> TextItem {
    TextItem::Run(TextRun {
        properties: bold.map(|b| {
            Box::new(CharacterProperties {
                bold: Some(b),
                ..Default::default()
            })
        }),
        text: Some(text.to_owned()),
    })
}

fn shape(id: ObjectId) -> ShapeNode {
    let mut shape = ShapeNode::new(id, NodeKind::Shape);
    shape.text_body = Some(Box::new(TextBody {
        paragraphs: vec![
            Paragraph {
                items: vec![run("Hello ", None), run("world", Some(true))],
                ..Default::default()
            },
            Paragraph {
                items: vec![
                    run("Sec", None),
                    TextItem::Break(Default::default()),
                    run("ond", None),
                ],
                ..Default::default()
            },
        ],
        ..Default::default()
    }));
    shape
}

fn deck() -> SlideParts {
    let mut tree = ShapeNode::new(ROOT, NodeKind::Group);
    tree.children.push(shape(A));
    tree.children.push(shape(B));
    let mut part = SlidePart::new(ObjectId::part(0), SlideKind::Slide);
    part.common = Some(CommonSlideData {
        name: None,
        background: None,
        shape_tree: Some(tree),
        controls: Vec::new(),
    });
    SlideParts {
        parts: vec![Some(part)],
        ..Default::default()
    }
}

/// The test's codec: run properties cross as an index into a table every copy in
/// the test shares, and a node as nothing but its number. The host's codec writes and
/// reads real XML (`misty-slides-wasm`'s `collab.rs`).
struct Table;

thread_local! {
    static RUNS: std::cell::RefCell<Vec<CharacterProperties>> = const { std::cell::RefCell::new(Vec::new()) };
}

struct Copy(SlideParts);

impl Replica<SlideEngine> for Copy {
    type Error = ();
    fn apply_remote(&mut self, op: &WireOp) -> Result<(), ()> {
        let op = op.operation(&Table).map_err(|_| ())?;
        apply(&mut self.0, op).map(|_| ()).map_err(|_| ())
    }
    fn write_snapshot(&self) -> Result<Vec<u8>, ()> {
        Ok(Vec::new())
    }
    fn read_snapshot(&mut self, _: &[u8]) -> Result<(), ()> {
        Ok(())
    }
}

/// What a reader sees: per shape in z-order, its id, transform, paragraphs, and each
/// character with its bold, italic and underline. Run boundaries are not compared,
/// since two orders may cut the same text into runs differently and draw it alike.
fn seen(parts: &SlideParts) -> String {
    seen_as(parts, true)
}

/// The text alone, paragraphs and line breaks included.
fn text_seen(parts: &SlideParts) -> String {
    seen_as(parts, false)
}

fn seen_as(parts: &SlideParts, formats: bool) -> String {
    let mut out = String::new();
    let root = parts.get(0).and_then(|p| p.shape_tree()).unwrap();
    for node in &root.children {
        out += &format!("[{} {:?}]", node.id, node.transform);
        if let Some(body) = node.text_body.as_deref() {
            for p in &body.paragraphs {
                out.push('¶');
                for item in &p.items {
                    let props = super::super::properties_of(item)
                        .cloned()
                        .unwrap_or_default();
                    let flags = if formats {
                        format!(
                            "{:?}{:?}{:?}{:?}",
                            props.bold, props.italic, props.underline, props.size
                        )
                    } else {
                        String::new()
                    };
                    match item {
                        TextItem::Run(r) => {
                            for c in r.text.as_deref().unwrap_or("").chars() {
                                out += &format!("{c}{flags}|");
                            }
                        }
                        TextItem::Break(_) => out += &format!("⏎{flags}|"),
                        _ => {}
                    }
                }
            }
        }
    }
    out
}

/// A fixed-seed generator: tests are deterministic (CLAUDE.md).
struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % (n.max(1) as u64)) as usize
    }
}

fn length(parts: &SlideParts, id: ObjectId) -> usize {
    parts
        .get(0)
        .and_then(|p| p.node(id))
        .and_then(|n| n.text_body.as_deref())
        .map_or(0, crate::body_length)
}

/// A random shareable edit of `parts`, in its wire form, against that state.
fn random_op(rng: &mut Lcg, parts: &SlideParts, fresh: u32, breaks: bool) -> WireOp {
    let object = if rng.below(2) == 0 { A } else { B };
    let len = length(parts, object);
    let attribute = match rng.below(4) {
        0 => WireAttribute::Bold(Some(rng.below(2) == 0)),
        1 => WireAttribute::Italic(Some(true)),
        2 => WireAttribute::Size(Some(1200 + 100 * rng.below(3) as i32)),
        _ => WireAttribute::Underline(Some("sng".to_owned())),
    };
    let op = match rng.below(9) {
        0..=2 => Operation::InsertText {
            object,
            at: rng.below(len + 1),
            text: if breaks {
                ["x", "yz", "\n", "a\u{b}b", "Q\nR"][rng.below(5)]
            } else {
                ["x", "yz", "abc"][rng.below(3)]
            }
            .to_owned(),
        },
        3 | 4 => {
            let s = rng.below(len + 1);
            Operation::DeleteRange {
                object,
                start: s,
                end: s + rng.below(len + 1 - s),
            }
        }
        5 | 6 => {
            let s = rng.below(len + 1);
            Operation::FormatRange {
                object,
                start: s,
                end: s + rng.below(len + 1 - s),
                attribute: match attribute {
                    WireAttribute::Bold(v) => crate::Attribute::Bold(v),
                    WireAttribute::Italic(v) => crate::Attribute::Italic(v),
                    WireAttribute::Underline(_) => {
                        crate::Attribute::Underline(Some(UnderlineType::Sng))
                    }
                    WireAttribute::Size(v) => crate::Attribute::Size(v),
                    _ => unreachable!(),
                },
            }
        }
        7 => Operation::SetTransform {
            node: object,
            transform: Some(Transform {
                offset: Some(Point {
                    x: Coordinate(rng.below(1000) as i64),
                    y: Coordinate(0),
                }),
                extent: Some(PositiveSize { cx: 10, cy: 10 }),
                ..Default::default()
            }),
        },
        _ => {
            let root = parts.get(0).and_then(|p| p.shape_tree()).unwrap();
            let id = ObjectId {
                part: 0,
                node: fresh,
            };
            return WireOp::InsertNode {
                parent: ROOT.into(),
                index: rng.below(root.children.len() + 1),
                node: id.into(),
                xml: String::new(),
                media: None,
            };
        }
    };
    let mut scratch = parts.clone();
    let inverse = apply(&mut scratch, op.clone()).unwrap();
    // Typed text is sent as the runs it became, as a shared history sends it.
    let sent = crate::sent_form(&scratch, op);
    WireOp::of(&sent, &inverse, &Table).unwrap()
}

fn applied(parts: &SlideParts, ops: &[&WireOp]) -> SlideParts {
    let mut copy = Copy(parts.clone());
    for op in ops {
        if !SlideEngine::is_noop(op) {
            copy.apply_remote(op).unwrap();
        }
    }
    copy.0
}

#[test]
fn every_pair_of_concurrent_edits_converges_whichever_order_it_is_applied_in() {
    tp1(false, seen);
}

/// Text typed with a paragraph or line break in it converges, format and all.
#[test]
fn concurrent_edits_with_breaks_converge_with_their_formatting() {
    tp1(true, seen);
}

fn tp1(breaks: bool, seen: fn(&SlideParts) -> String) {
    // TP1: a then b' leaves what b then a' leaves.
    let mut rng = Lcg(9);
    for case in 0..4000 {
        // Half the cases start from a state a third edit made, with the two edits
        // rebased over it, so transforms of what transform made (batches, split
        // ranges) are checked too.
        let origin = deck();
        let first = random_op(&mut rng, &origin, 99, breaks);
        let a = random_op(&mut rng, &origin, 100, breaks);
        let b = random_op(&mut rng, &origin, 101, breaks);
        let (start, a, b) = if case % 2 == 0 {
            (origin, a, b)
        } else {
            (
                applied(&origin, &[&first]),
                SlideEngine::transform(&a, &first, Side::Later),
                SlideEngine::transform(&b, &first, Side::Later),
            )
        };
        let b_after_a = SlideEngine::transform(&b, &a, Side::Later);
        let a_after_b = SlideEngine::transform(&a, &b, Side::Earlier);
        let left = applied(&start, &[&a, &b_after_a]);
        let right = applied(&start, &[&b, &a_after_b]);
        assert_eq!(
            seen(&left),
            seen(&right),
            "case {case}: a = {a:?}, b = {b:?}, b' = {b_after_a:?}, a' = {a_after_b:?}"
        );
    }
}

#[test]
fn a_delete_beats_a_concurrent_move_of_the_same_shape() {
    let start = deck();
    let mv = WireOp::SetTransform {
        node: A.into(),
        transform: Some(WireTransform {
            x: Some(5),
            y: Some(5),
            ..Default::default()
        }),
    };
    let del = WireOp::DeleteNode {
        node: A.into(),
        parent: ROOT.into(),
        index: 0,
    };
    assert_eq!(SlideEngine::transform(&mv, &del, Side::Later), WireOp::Noop);
    let left = applied(
        &start,
        &[&del, &SlideEngine::transform(&mv, &del, Side::Later)],
    );
    let right = applied(
        &start,
        &[&mv, &SlideEngine::transform(&del, &mv, Side::Earlier)],
    );
    assert_eq!(seen(&left), seen(&right));
}

#[test]
fn of_two_moves_of_one_shape_the_one_ordered_later_stands() {
    let mv = |x| WireOp::SetTransform {
        node: A.into(),
        transform: Some(WireTransform {
            x: Some(x),
            y: Some(0),
            ..Default::default()
        }),
    };
    assert_eq!(SlideEngine::transform(&mv(1), &mv(2), Side::Later), mv(1));
    assert_eq!(
        SlideEngine::transform(&mv(1), &mv(2), Side::Earlier),
        WireOp::Noop
    );
}

#[test]
fn a_wire_operation_survives_json_both_ways() {
    let op = WireOp::Batch {
        ops: vec![
            WireOp::InsertText {
                object: Id { part: 1, node: 4 },
                at: 3,
                text: "hé\n".to_owned(),
                run: "<a:rPr b=\"1\"/>".to_owned(),
                formats: vec![WireAttribute::Size(Some(2400))],
            },
            WireOp::FormatRange {
                object: Id { part: 1, node: 4 },
                start: 0,
                end: 2,
                attribute: WireAttribute::Underline(Some("dbl".to_owned())),
            },
        ],
    };
    let json = serde_json::to_string(&op).unwrap();
    assert_eq!(serde_json::from_str::<WireOp>(&json).unwrap(), op);
}

#[test]
fn a_value_outside_the_format_is_refused_not_applied() {
    let bad = WireOp::SetTransform {
        node: A.into(),
        transform: Some(WireTransform {
            x: Some(i64::MAX),
            y: Some(0),
            ..Default::default()
        }),
    };
    assert_eq!(
        bad.operation(&Table).unwrap_err(),
        super::wire::WireError::BadValue
    );
    let underline = WireOp::FormatRange {
        object: A.into(),
        start: 0,
        end: 1,
        attribute: WireAttribute::Underline(Some("<script>".to_owned())),
    };
    assert!(underline.operation(&Table).is_err());
    let size = WireOp::FormatRange {
        object: A.into(),
        start: 0,
        end: 1,
        attribute: WireAttribute::Size(Some(i32::MAX)),
    };
    assert!(size.operation(&Table).is_err());
}

#[test]
fn a_shared_history_refuses_what_it_cannot_send_and_journals_what_it_applies() {
    let mut parts = deck();
    let mut history = crate::History::new();
    history.share(Some(super::wire::shareable));
    let refused = history.apply(
        &mut parts,
        Operation::SetSlideShow {
            ordinal: 0,
            show: Some(false),
        },
    );
    assert_eq!(refused, Err(crate::TxnError::NotShared));
    history
        .apply(
            &mut parts,
            Operation::InsertText {
                object: A,
                at: 0,
                text: "x".to_owned(),
            },
        )
        .unwrap();
    let journal = history.take_journal();
    assert_eq!(journal.len(), 1);
    // Typing is sent as the run it became, with that run's properties.
    assert!(matches!(
        &journal[0].0,
        Operation::InsertRun { at: 0, text, .. } if text == "x"
    ));
    // Undo of typing is a delete, which travels: applied and journaled.
    let before = parts.clone();
    assert!(history.undo(&mut parts).unwrap().is_some());
    assert_ne!(parts, before);
    let journal = history.take_journal();
    assert_eq!(
        journal[0].0,
        Operation::DeleteRange {
            object: A,
            start: 0,
            end: 1
        }
    );
    assert_eq!(text_seen(&parts), text_seen(&deck()));
}
