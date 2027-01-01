use crate::docs::model::v1::DashStyle;

use crate::docs::layout::display::{Color, PaintItem, ShapeGeometry, ShapeOutline};
use crate::docs::layout::text::{Line, LineBreak, TabExtent};
use crate::docs::layout::units::{Point, Rect, Size, Twip};

const MIN_INK: Twip = Twip(15);

const FALLBACK_EM: Twip = Twip(200);

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct FormattingMarks {
    pub paragraph: bool,
    pub tab: bool,
    pub space: bool,
    pub line_break: bool,
    pub page_break: bool,
    pub color: Option<Color>,
}

impl FormattingMarks {
    pub const ALL: Self = Self {
        paragraph: true,
        tab: true,
        space: true,
        line_break: true,
        page_break: true,
        color: None,
    };

    #[must_use]
    pub const fn is_empty(&self) -> bool {
        !self.paragraph && !self.tab && !self.space && !self.line_break && !self.page_break
    }
}

#[derive(Debug)]
pub(crate) struct MarkLayer {
    marks: FormattingMarks,
    items: Vec<PaintItem>,
}

impl MarkLayer {
    pub(crate) fn new(marks: FormattingMarks) -> Self {
        Self {
            marks,
            items: Vec::new(),
        }
    }

    pub(crate) const fn is_on(&self) -> bool {
        !self.marks.is_empty()
    }

    pub(crate) fn fork(&self) -> Self {
        Self::new(self.marks)
    }

    pub(crate) fn into_items(self) -> Vec<PaintItem> {
        self.items
    }

    pub(crate) fn line(&mut self, line: &Line, origin: Point, line_top: Twip, measure: Twip) {
        if !self.is_on() {
            return;
        }
        let style = LineInk::of(line, self.marks.color);
        let baseline = origin.y
            + line
                .runs
                .iter()
                .find(|run| !run.is_marker && !run.is_leader)
                .map_or(line_top + line.ascent, |run| run.origin.y);

        if self.marks.space {
            self.spaces(line, origin.x, baseline, style);
        }
        if self.marks.tab {
            for extent in &line.tab_extents {
                self.tab(*extent, origin.x, baseline, style);
            }
        }
        match line.line_break {
            LineBreak::ParagraphEnd if self.marks.paragraph => {
                let x = origin.x + content_end(line) + style.em_frac(1, 8);
                self.pilcrow(x, baseline, style);
            }
            LineBreak::Hard if self.marks.line_break => {
                let x = origin.x + content_end(line) + style.em_frac(1, 8);
                self.return_arrow(x, baseline, style);
            }
            LineBreak::Page | LineBreak::Column if self.marks.page_break => {
                self.break_rule(origin, line_top, line, measure, style);
            }
            _ => {}
        }
    }

    fn spaces(&mut self, line: &Line, origin_x: Twip, baseline: Twip, style: LineInk) {
        let diameter = style.em_frac(1, 8).max(MIN_INK);
        let centre_y = baseline - style.em_frac(27, 100);
        for run in &line.runs {
            if run.is_marker || run.is_leader {
                continue;
            }
            let mut pen = origin_x + run.origin.x;
            for glyph in &run.glyphs {
                let advance = glyph.advance;
                if glyph.is_whitespace && advance.raw() > 0 {
                    let centre_x = Twip(pen.raw() + advance.raw() / 2);
                    self.items.push(PaintItem::Ellipse {
                        rect: centred_square(centre_x, centre_y, diameter),
                        fill: Some(style.ink),
                        stroke: None,
                    });
                }
                pen = pen + advance;
            }
        }
    }

    fn tab(&mut self, extent: TabExtent, origin_x: Twip, baseline: Twip, style: LineInk) {
        let width = extent.width();
        let thickness = style.em_frac(1, 18).max(MIN_INK);
        if width.raw() <= thickness.raw() * 2 {
            return;
        }
        let nominal = style.em_frac(3, 4);
        let drawn = Twip(width.raw().min(nominal.raw()));
        let slack = width.raw() - drawn.raw();
        let left = Twip(origin_x.raw() + extent.start.raw() + slack / 2);
        let right = Twip(left.raw() + drawn.raw());
        let shaft_y = baseline - style.em_frac(22, 100);
        let head = Twip(style.em_frac(22, 100).raw().min(drawn.raw()));
        let half_height = style.em_frac(15, 100).max(thickness);
        let (apex_x, base_x, shaft_from, shaft_to) = if style.rtl {
            (left, Twip(left.raw() + head.raw()), left, right)
        } else {
            (right, Twip(right.raw() - head.raw()), left, right)
        };
        self.items.push(PaintItem::Rect {
            rect: Rect::new(
                Point::new(shaft_from, Twip(shaft_y.raw() - thickness.raw() / 2)),
                Size::new(Twip(shaft_to.raw() - shaft_from.raw()), thickness),
            ),
            fill: Some(style.ink),
            stroke: None,
        });
        self.items.push(PaintItem::Polygon {
            points: vec![
                Point::new(apex_x, shaft_y),
                Point::new(base_x, Twip(shaft_y.raw() - half_height.raw())),
                Point::new(base_x, Twip(shaft_y.raw() + half_height.raw())),
            ],
            fill: Some(style.ink),
            stroke: None,
        });
    }

    fn pilcrow(&mut self, x: Twip, baseline: Twip, style: LineInk) {
        let height = style.em_frac(66, 100);
        let bowl = style.em_frac(42, 100);
        let stem = style.em_frac(1, 14).max(MIN_INK);
        let gap = style.em_frac(16, 100);
        let top = baseline - height;
        self.items.push(PaintItem::Ellipse {
            rect: Rect::new(Point::new(x, top), Size::new(bowl, bowl)),
            fill: Some(style.ink),
            stroke: None,
        });
        for stem_x in [
            Twip(x.raw() + bowl.raw() - stem.raw()),
            Twip(x.raw() + bowl.raw() + gap.raw()),
        ] {
            self.items.push(PaintItem::Rect {
                rect: Rect::new(Point::new(stem_x, top), Size::new(stem, height)),
                fill: Some(style.ink),
                stroke: None,
            });
        }
    }

    fn return_arrow(&mut self, x: Twip, baseline: Twip, style: LineInk) {
        let thickness = style.em_frac(1, 14).max(MIN_INK);
        let width = style.em_frac(55, 100);
        let top = baseline - style.em_frac(60, 100);
        let bar_y = baseline - style.em_frac(14, 100);
        let head = style.em_frac(20, 100);
        let half_height = style.em_frac(14, 100).max(thickness);
        let right = Twip(x.raw() + width.raw());
        self.items.push(PaintItem::Rect {
            rect: Rect::new(
                Point::new(Twip(right.raw() - thickness.raw()), top),
                Size::new(thickness, Twip(bar_y.raw() - top.raw())),
            ),
            fill: Some(style.ink),
            stroke: None,
        });
        self.items.push(PaintItem::Rect {
            rect: Rect::new(
                Point::new(
                    Twip(x.raw() + head.raw()),
                    Twip(bar_y.raw() - thickness.raw() / 2),
                ),
                Size::new(Twip(right.raw() - x.raw() - head.raw()), thickness),
            ),
            fill: Some(style.ink),
            stroke: None,
        });
        self.items.push(PaintItem::Polygon {
            points: vec![
                Point::new(x, bar_y),
                Point::new(
                    Twip(x.raw() + head.raw()),
                    Twip(bar_y.raw() - half_height.raw()),
                ),
                Point::new(
                    Twip(x.raw() + head.raw()),
                    Twip(bar_y.raw() + half_height.raw()),
                ),
            ],
            fill: Some(style.ink),
            stroke: None,
        });
    }

    fn break_rule(
        &mut self,
        origin: Point,
        line_top: Twip,
        line: &Line,
        measure: Twip,
        style: LineInk,
    ) {
        let y = Twip(origin.y.raw() + line_top.raw() + line.height.raw() / 2);
        let width = Twip(measure.raw().max(style.em_frac(2, 1).raw()));
        self.items.push(PaintItem::Shape {
            geometry: ShapeGeometry::Line {
                from: Point::new(origin.x, y),
                to: Point::new(Twip(origin.x.raw() + width.raw()), y),
            },
            fill: None,
            stroke: Some(ShapeOutline {
                color: style.ink,
                width: 1.0,
                dash: DashStyle::Dash,
            }),
            head_end: None,
            tail_end: None,
            transform: None,
        });
    }
}

#[derive(Clone, Copy, Debug)]
struct LineInk {
    ink: Color,
    em: Twip,
    rtl: bool,
}

impl LineInk {
    fn of(line: &Line, override_color: Option<Color>) -> Self {
        let source = line
            .runs
            .iter()
            .rfind(|run| !run.is_marker && !run.is_leader);
        let rtl = line
            .runs
            .iter()
            .find(|run| !run.is_marker && !run.is_leader)
            .is_some_and(|run| run.bidi_level % 2 == 1);
        let ink = override_color.unwrap_or_else(|| {
            source.map_or(Color::BLACK, |run| Color {
                r: run.color[0],
                g: run.color[1],
                b: run.color[2],
                a: run.color[3],
            })
        });
        let em = source
            .map(|run| run.size)
            .filter(|size| size.raw() > 0)
            .unwrap_or(FALLBACK_EM);
        Self { ink, em, rtl }
    }

    fn em_frac(self, numerator: i32, denominator: i32) -> Twip {
        Twip((self.em.raw().max(0) * numerator / denominator).max(0))
    }
}

fn content_end(line: &Line) -> Twip {
    line.runs
        .iter()
        .filter(|run| !run.is_marker)
        .map(|run| {
            run.origin.x
                + run
                    .glyphs
                    .iter()
                    .fold(Twip::ZERO, |sum, glyph| sum + glyph.advance)
        })
        .max()
        .unwrap_or(Twip::ZERO)
}

fn centred_square(cx: Twip, cy: Twip, size: Twip) -> Rect {
    Rect::new(
        Point::new(
            Twip(cx.raw() - size.raw() / 2),
            Twip(cy.raw() - size.raw() / 2),
        ),
        Size::new(size, size),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docs::layout::model::{ModelPos, ModelRange};
    use crate::docs::layout::text::{Decoration, FontId, Glyph, GlyphRun};
    use crate::docs::model::NodeId;

    fn node() -> NodeId {
        NodeId::from_parts(1, 1).expect("1/1 is a valid node id")
    }

    fn run(x: i32, text_advances: &[(i32, bool)]) -> GlyphRun {
        GlyphRun {
            font: FontId(0),
            size: Twip(240),
            ascent: Twip(200),
            descent: Twip(40),
            character_scale_percent: 100,
            color: [0, 0, 0, 255],
            origin: Point::new(Twip(x), Twip(200)),
            bidi_level: 0,
            decoration: Decoration::default(),
            highlight: None,
            shading: None,
            glyphs: text_advances
                .iter()
                .enumerate()
                .map(|(i, (advance, whitespace))| Glyph {
                    id: 1,
                    advance: Twip(*advance),
                    cluster: i as u32,
                    is_whitespace: *whitespace,
                })
                .collect(),
            is_marker: false,
            node: Some(node()),
            is_leader: false,
        }
    }

    fn line(runs: Vec<GlyphRun>, line_break: LineBreak) -> Line {
        Line {
            runs,
            ascent: Twip(200),
            descent: Twip(40),
            height: Twip(240),
            clip: false,
            range: ModelRange::new(ModelPos::new(node(), 0), ModelPos::new(node(), 0)),
            line_break,
            page_break_after: matches!(line_break, LineBreak::Page | LineBreak::Column),
            bars: Vec::new(),
            images: Vec::new(),
            fields: Vec::new(),
            notes: Vec::new(),
            text_boxes: Vec::new(),
            rules: Vec::new(),
            tab_extents: Vec::new(),
            charts: Vec::new(),
        }
    }

    fn collect(marks: FormattingMarks, line: &Line, measure: Twip) -> Vec<PaintItem> {
        let mut layer = MarkLayer::new(marks);
        layer.line(
            line,
            Point::new(Twip(1_440), Twip(1_440)),
            Twip::ZERO,
            measure,
        );
        layer.into_items()
    }

    #[test]
    fn an_empty_mark_set_collects_nothing() {
        let l = line(
            vec![run(0, &[(120, false), (60, true)])],
            LineBreak::ParagraphEnd,
        );
        assert!(collect(FormattingMarks::default(), &l, Twip(9_360)).is_empty());
        assert!(FormattingMarks::default().is_empty());
        assert!(!FormattingMarks::ALL.is_empty());
    }

    #[test]
    fn one_dot_per_whitespace_cluster_at_its_own_centre() {
        let l = line(
            vec![run(
                0,
                &[
                    (120, false),
                    (60, true),
                    (120, false),
                    (60, true),
                    (120, false),
                ],
            )],
            LineBreak::Wrap,
        );
        let items = collect(
            FormattingMarks {
                space: true,
                ..FormattingMarks::default()
            },
            &l,
            Twip(9_360),
        );
        let centres: Vec<i32> = items
            .iter()
            .map(|item| match item {
                PaintItem::Ellipse { rect, .. } => rect.origin.x.raw() + rect.size.width.raw() / 2,
                other => panic!("a space dot is an ellipse, got {other:?}"),
            })
            .collect();
        assert_eq!(centres, vec![1_440 + 150, 1_440 + 330]);
    }

    #[test]
    fn a_marker_or_leader_run_contributes_no_dots() {
        let mut marker = run(0, &[(60, true)]);
        marker.is_marker = true;
        let mut leader = run(200, &[(60, true), (60, true)]);
        leader.is_leader = true;
        let l = line(vec![marker, leader], LineBreak::Wrap);
        assert!(
            collect(
                FormattingMarks {
                    space: true,
                    ..FormattingMarks::default()
                },
                &l,
                Twip(9_360)
            )
            .is_empty(),
            "a bullet glyph and a tab-leader fill are not the document's spaces"
        );
    }

    #[test]
    fn the_tab_arrow_stays_inside_the_tabs_advance_and_keeps_its_head() {
        let mut wide = line(vec![run(0, &[(120, false)])], LineBreak::Wrap);
        wide.tab_extents.push(TabExtent {
            start: Twip(120),
            end: Twip(1_000),
        });
        let items = collect(
            FormattingMarks {
                tab: true,
                ..FormattingMarks::default()
            },
            &wide,
            Twip(9_360),
        );
        let (mut min_x, mut max_x) = (i32::MAX, i32::MIN);
        for item in &items {
            match item {
                PaintItem::Rect { rect, .. } => {
                    min_x = min_x.min(rect.origin.x.raw());
                    max_x = max_x.max(rect.right().raw());
                }
                PaintItem::Polygon { points, .. } => {
                    for point in points {
                        min_x = min_x.min(point.x.raw());
                        max_x = max_x.max(point.x.raw());
                    }
                }
                other => panic!("unexpected tab mark item {other:?}"),
            }
        }
        assert!(
            min_x >= 1_440 + 120 && max_x <= 1_440 + 1_000,
            "the arrow ({min_x}..{max_x}) must stay inside the tab's advance \
             ({}..{})",
            1_440 + 120,
            1_440 + 1_000
        );
        let mut narrow = line(vec![run(0, &[(120, false)])], LineBreak::Wrap);
        narrow.tab_extents.push(TabExtent {
            start: Twip(120),
            end: Twip(220),
        });
        let narrow_items = collect(
            FormattingMarks {
                tab: true,
                ..FormattingMarks::default()
            },
            &narrow,
            Twip(9_360),
        );
        let apex = narrow_items
            .iter()
            .find_map(|item| match item {
                PaintItem::Polygon { points, .. } => Some(points[0].x.raw()),
                _ => None,
            })
            .expect("the arrow has a head");
        assert_eq!(apex, 1_440 + 220, "the head sits on the tab's right edge");
    }

    #[test]
    fn a_tab_that_advanced_nothing_paints_nothing() {
        let mut l = line(vec![run(0, &[(120, false)])], LineBreak::Wrap);
        l.tab_extents.push(TabExtent {
            start: Twip(120),
            end: Twip(120),
        });
        assert!(
            collect(
                FormattingMarks {
                    tab: true,
                    ..FormattingMarks::default()
                },
                &l,
                Twip(9_360)
            )
            .is_empty()
        );
    }

    #[test]
    fn each_line_ending_draws_its_own_mark_and_only_its_own() {
        let text = vec![run(0, &[(120, false)])];
        for (ending, expect_items) in [
            (LineBreak::ParagraphEnd, 3),
            (LineBreak::Hard, 3),
            (LineBreak::Page, 1),
            (LineBreak::Column, 1),
            (LineBreak::Wrap, 0),
        ] {
            let l = line(text.clone(), ending);
            let items = collect(FormattingMarks::ALL, &l, Twip(9_360));
            assert_eq!(items.len(), expect_items, "{ending:?} produced {items:?}");
        }
    }

    #[test]
    fn a_mark_takes_the_lines_own_ink_unless_the_host_overrides_it() {
        let mut coloured = run(0, &[(120, false)]);
        coloured.color = [255, 0, 0, 255];
        let l = line(vec![coloured], LineBreak::ParagraphEnd);
        let default_ink = collect(FormattingMarks::ALL, &l, Twip(9_360));
        let fill = default_ink.iter().find_map(|item| match item {
            PaintItem::Ellipse { fill, .. } => *fill,
            _ => None,
        });
        assert_eq!(
            fill,
            Some(Color::rgb(255, 0, 0)),
            "white text keeps its marks"
        );
        let forced = collect(
            FormattingMarks {
                color: Some(Color::rgb(0, 0, 255)),
                ..FormattingMarks::ALL
            },
            &l,
            Twip(9_360),
        );
        let fill = forced.iter().find_map(|item| match item {
            PaintItem::Ellipse { fill, .. } => *fill,
            _ => None,
        });
        assert_eq!(fill, Some(Color::rgb(0, 0, 255)));
    }

    #[test]
    fn an_rtl_line_points_its_tab_arrow_the_other_way() {
        let mut rtl = run(0, &[(120, false)]);
        rtl.bidi_level = 1;
        let mut l = line(vec![rtl], LineBreak::Wrap);
        l.tab_extents.push(TabExtent {
            start: Twip(120),
            end: Twip(1_000),
        });
        let items = collect(
            FormattingMarks {
                tab: true,
                ..FormattingMarks::default()
            },
            &l,
            Twip(9_360),
        );
        let apex = items
            .iter()
            .find_map(|item| match item {
                PaintItem::Polygon { points, .. } => Some(points[0].x.raw()),
                _ => None,
            })
            .expect("the arrow has a head");
        let base = items
            .iter()
            .find_map(|item| match item {
                PaintItem::Polygon { points, .. } => Some(points[1].x.raw()),
                _ => None,
            })
            .expect("the arrow has a head");
        assert!(
            apex < base,
            "an RTL tab arrow points left ({apex} < {base})"
        );
    }

    #[test]
    fn an_empty_paragraph_still_gets_a_pilcrow_at_a_readable_size() {
        let l = line(Vec::new(), LineBreak::ParagraphEnd);
        let items = collect(FormattingMarks::ALL, &l, Twip(9_360));
        assert_eq!(items.len(), 3, "bowl and two stems");
        let heights: Vec<i32> = items
            .iter()
            .filter_map(|item| match item {
                PaintItem::Rect { rect, .. } => Some(rect.size.height.raw()),
                _ => None,
            })
            .collect();
        assert!(
            heights.iter().all(|h| *h >= MIN_INK.raw()),
            "a fallback-size pilcrow is still visible: {heights:?}"
        );
    }
}
