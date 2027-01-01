use crate::docs::layout::block::CellFragment;
use crate::docs::layout::block::{
    BlockFragment, BorderPattern, CellBorders, CellVerticalMerge, ParagraphDecor,
    ResolvedBorderSegment, ResolvedEdge,
};
use crate::docs::layout::display::LayerBlend;
use crate::docs::layout::display::ShapeTransform;
use crate::docs::layout::display::{
    Color, DisplayList, Fill, Gradient, GradientKind, GradientStop, PaintItem, ShapeGeometry,
    ShapeOutline, Stroke,
};
use crate::docs::layout::formatting_marks::{FormattingMarks, MarkLayer};
use crate::docs::layout::page::PlacedFragment;
use crate::docs::layout::page::PlacedWatermarkContent;
use crate::docs::layout::page::{
    AnchorContent, AnchorStroke, Page, PlacedAnchor, ResolvedPageBorders,
};
use crate::docs::layout::text::{
    ChartPrimitive, ChartStroke, InlineImage, LineLayout, TextBoxContentLayout,
};
use crate::docs::layout::units::{Point, Rect, Size, Twip};
use crate::docs::model::v1::FillRule;
use crate::docs::model::v1::PathFill;

const BAR_TAB_WIDTH: Twip = Twip(10);

const COLUMN_SEPARATOR_WIDTH: Twip = Twip(10);

pub(crate) const FOOTNOTE_SEPARATOR_WIDTH: Twip = Twip(10);

pub(crate) const FOOTNOTE_SEPARATOR_LENGTH: Twip = Twip(2_880);

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ComposeOptions {
    pub marks: FormattingMarks,
}

#[must_use]
pub fn compose_paragraph(layout: &LineLayout, origin: Point) -> DisplayList {
    let mut list = DisplayList::new();
    compose_paragraph_into(
        &mut list,
        layout,
        origin,
        Twip::ZERO,
        &mut MarkLayer::new(FormattingMarks::default()),
    );
    list
}

fn compose_paragraph_into(
    list: &mut DisplayList,
    layout: &LineLayout,
    origin: Point,
    measure: Twip,
    marks: &mut MarkLayer,
) {
    let mut line_top = Twip::ZERO;
    for line in &layout.lines {
        let current_top = line_top;
        marks.line(line, origin, current_top, measure);
        if line.clip {
            const HORIZONTAL_CLIP_EXTENT: Twip = Twip(1 << 27);
            list.push(PaintItem::PushClip(Rect::new(
                Point::new(origin.x - HORIZONTAL_CLIP_EXTENT, origin.y + current_top),
                Size::new(HORIZONTAL_CLIP_EXTENT + HORIZONTAL_CLIP_EXTENT, line.height),
            )));
        }
        for &bar_x in &line.bars {
            list.push(PaintItem::Rect {
                rect: Rect::new(
                    Point::new(origin.x + bar_x, origin.y + line_top),
                    Size::new(BAR_TAB_WIDTH, line.height),
                ),
                fill: Some(Color::BLACK),
                stroke: None,
            });
        }
        line_top = line_top + line.height;
        for run in &line.runs {
            let placed_x = origin.x + run.origin.x;
            let baseline_y = origin.y + run.origin.y;
            let run_box = |advance: Twip| {
                Rect::new(
                    Point::new(placed_x, baseline_y - line.ascent),
                    Size::new(advance, line.ascent + line.descent),
                )
            };
            if run.shading.is_some() || run.highlight.is_some() {
                let advance = run.glyphs.iter().fold(Twip::ZERO, |acc, g| acc + g.advance);
                if let Some(shading) = run.shading {
                    list.push(PaintItem::Rect {
                        rect: run_box(advance),
                        fill: Some(rgba(shading)),
                        stroke: None,
                    });
                }
                if let Some(highlight) = run.highlight {
                    list.push(PaintItem::Rect {
                        rect: run_box(advance),
                        fill: Some(rgba(highlight)),
                        stroke: None,
                    });
                }
            }
            let mut placed = run.clone();
            placed.origin = Point::new(placed_x, baseline_y);
            list.push(PaintItem::Glyphs { run: placed });
            if run.decoration.border.is_some() || run.decoration.emphasis.is_some() {
                let advance = run.glyphs.iter().fold(Twip::ZERO, |acc, g| acc + g.advance);
                if let Some(edge) = run.decoration.border {
                    compose_run_border(list, run_box(advance), edge);
                }
                if let Some(mark) = run.decoration.emphasis {
                    compose_emphasis_marks(
                        list,
                        run,
                        Point::new(placed_x, baseline_y),
                        line.ascent,
                        line.descent,
                        mark,
                    );
                }
            }
        }
        for image in &line.images {
            let rect = Rect::new(
                Point::new(origin.x + image.origin.x, origin.y + image.origin.y),
                image.size,
            );
            list.push(PaintItem::Image {
                media: image.media.clone(),
                rect,
                crop: image.crop,
                transform: inline_image_transform(image, rect),
                opacity: image.opacity,
            });
        }
        for text_box in &line.text_boxes {
            let box_origin = Point::new(origin.x + text_box.origin.x, origin.y + text_box.origin.y);
            let box_rect = Rect::new(box_origin, text_box.size);
            if let Some(fill) = text_box.fill {
                list.push(PaintItem::Rect {
                    rect: box_rect,
                    fill: Some(rgba(fill)),
                    stroke: None,
                });
            }
            if let Some(border) = text_box.border {
                list.push(PaintItem::Rect {
                    rect: box_rect,
                    fill: None,
                    stroke: Some(Stroke {
                        color: rgba(border.color),
                        width: stroke_px(border.width),
                    }),
                });
            }
            let content_origin = Point::new(
                box_origin.x + text_box.content_layout.origin.x,
                box_origin.y + text_box.content_layout.origin.y,
            );
            let clip = text_box_clip(box_rect, text_box.content_layout);
            list.push(PaintItem::PushClip(clip));
            let inner = Twip(
                (text_box.size.width.raw() - 2 * text_box.content_layout.origin.x.raw()).max(0),
            );
            compose_blocks(list, &text_box.blocks, content_origin, inner, marks);
            list.push(PaintItem::PopClip);
        }
        for chart in &line.charts {
            let box_origin = Point::new(origin.x + chart.origin.x, origin.y + chart.origin.y);
            list.push(PaintItem::PushClip(Rect::new(box_origin, chart.size)));
            for primitive in &chart.primitives {
                compose_chart_primitive(list, primitive, box_origin);
            }
            list.push(PaintItem::PopClip);
        }
        for rule in &line.rules {
            list.push(PaintItem::Rect {
                rect: Rect::new(
                    Point::new(origin.x + rule.origin.x, origin.y + rule.origin.y),
                    rule.size,
                ),
                fill: Some(rgba(rule.color)),
                stroke: None,
            });
        }
        if line.clip {
            list.push(PaintItem::PopClip);
        }
    }
}

fn compose_chart_primitive(list: &mut DisplayList, primitive: &ChartPrimitive, origin: Point) {
    let shift = |point: Point| Point::new(origin.x + point.x, origin.y + point.y);
    let shift_rect = |rect: Rect| Rect::new(shift(rect.origin), rect.size);
    let outline = |stroke: Option<ChartStroke>| {
        stroke.map(|stroke| ShapeOutline {
            color: rgba(stroke.color),
            width: stroke_px(stroke.width),
            dash: stroke.dash,
        })
    };
    let solid = |fill: Option<[u8; 4]>| fill.map(|fill| Fill::Solid(rgba(fill)));
    match primitive {
        ChartPrimitive::Rect { rect, fill, stroke } => list.push(PaintItem::Shape {
            geometry: ShapeGeometry::Rect {
                rect: shift_rect(*rect),
            },
            fill: solid(*fill),
            stroke: outline(*stroke),
            head_end: None,
            tail_end: None,
            transform: None,
        }),
        ChartPrimitive::Ellipse { rect, fill, stroke } => list.push(PaintItem::Shape {
            geometry: ShapeGeometry::Ellipse {
                rect: shift_rect(*rect),
            },
            fill: solid(*fill),
            stroke: outline(*stroke),
            head_end: None,
            tail_end: None,
            transform: None,
        }),
        ChartPrimitive::Line { from, to, stroke } => list.push(PaintItem::Shape {
            geometry: ShapeGeometry::Line {
                from: shift(*from),
                to: shift(*to),
            },
            fill: None,
            stroke: outline(Some(*stroke)),
            head_end: None,
            tail_end: None,
            transform: None,
        }),
        ChartPrimitive::Path {
            commands,
            closed,
            fill,
            stroke,
        } => {
            let commands = commands.iter().map(|command| command.map(shift)).collect();
            list.push(PaintItem::Shape {
                geometry: ShapeGeometry::Path {
                    commands,
                    closed: *closed,
                    fill_rule: FillRule::NonZero,
                },
                fill: solid(*fill),
                stroke: outline(*stroke),
                head_end: None,
                tail_end: None,
                transform: None,
            });
        }
        ChartPrimitive::Text { run } => {
            let mut placed = run.clone();
            placed.origin = shift(run.origin);
            list.push(PaintItem::Glyphs { run: placed });
        }
        ChartPrimitive::RotatedText {
            runs,
            center,
            quarter_turns,
        } => {
            list.push(PaintItem::PushLayer {
                transform: Some(ShapeTransform {
                    rotation: i32::from(*quarter_turns) * 90 * 60_000,
                    flip_h: false,
                    flip_v: false,
                    center: shift(*center),
                }),
                blend: LayerBlend::Normal,
            });
            for run in runs {
                let mut placed = run.clone();
                placed.origin = shift(run.origin);
                list.push(PaintItem::Glyphs { run: placed });
            }
            list.push(PaintItem::PopLayer);
        }
    }
}

fn stroke_px(width: Twip) -> f32 {
    (width.raw() as f32 * 96.0 / 1440.0).max(1.0)
}

fn rgba(c: [u8; 4]) -> Color {
    Color {
        r: c[0],
        g: c[1],
        b: c[2],
        a: c[3],
    }
}

fn fill_to_display(fill: &crate::docs::model::v1::Fill) -> Fill {
    use crate::docs::model::v1::{Fill as ModelFill, GradientKind as ModelGradientKind};
    match fill {
        ModelFill::Solid(color) => Fill::Solid(rgba([color.r, color.g, color.b, color.a])),
        ModelFill::Gradient { stops, kind } => Fill::Gradient(Gradient {
            stops: stops
                .iter()
                .map(|stop| GradientStop {
                    position: (stop.position as f32 / 100_000.0).clamp(0.0, 1.0),
                    color: rgba([stop.color.r, stop.color.g, stop.color.b, stop.color.a]),
                })
                .collect(),
            kind: match kind {
                ModelGradientKind::Linear { angle } => GradientKind::Linear {
                    angle_deg: *angle as f32 / 60_000.0,
                },
                ModelGradientKind::Radial => GradientKind::Radial,
            },
        }),
    }
}

fn shape_outline(stroke: &AnchorStroke) -> ShapeOutline {
    ShapeOutline {
        color: rgba(stroke.color),
        width: stroke_px(stroke.width),
        dash: stroke.dash,
    }
}

#[must_use]
pub fn compose_page(page: &Page) -> DisplayList {
    compose_page_with(page, &ComposeOptions::default())
}

#[must_use]
pub fn compose_page_with(page: &Page, options: &ComposeOptions) -> DisplayList {
    let mut list = DisplayList::new();
    let mut marks = MarkLayer::new(options.marks);
    let mut floats: Vec<&PlacedAnchor> = page.anchored.iter().collect();
    floats.sort_by_key(|anchor| anchor.z);
    for anchor in floats.iter().filter(|anchor| anchor.behind_doc) {
        compose_anchor(&mut list, anchor, &mut marks);
    }
    for sep in &page.separators {
        list.push(PaintItem::Line {
            from: Point::new(sep.x, sep.top),
            to: Point::new(sep.x, sep.bottom),
            stroke: Stroke {
                color: Color::BLACK,
                width: stroke_px(COLUMN_SEPARATOR_WIDTH),
            },
        });
    }
    compose_placed_stack(&mut list, &page.header, &mut marks);
    compose_placed_stack(&mut list, &page.placed, &mut marks);
    compose_footnote_separators(&mut list, page);
    compose_placed_stack(&mut list, &page.footnotes, &mut marks);
    compose_placed_stack(&mut list, &page.footer, &mut marks);
    for stamp in &page.line_numbers {
        list.push(PaintItem::Glyphs {
            run: stamp.run.clone(),
        });
    }
    if let Some(borders) = &page.page_borders {
        compose_page_borders(&mut list, borders);
    }
    for anchor in floats.iter().filter(|anchor| !anchor.behind_doc) {
        compose_anchor(&mut list, anchor, &mut marks);
    }
    compose_watermark(&mut list, page);
    list.items.extend(marks.into_items());
    list
}

fn compose_footnote_separators(list: &mut DisplayList, page: &Page) {
    if page.footnotes.is_empty() {
        return;
    }
    let continuation = !crate::docs::layout::notes::page_originates_footnote(page);

    let mut bands: std::collections::BTreeMap<Twip, (Twip, Twip)> =
        std::collections::BTreeMap::new();
    for placed in &page.footnotes {
        let entry = bands
            .entry(placed.rect.origin.x)
            .or_insert((placed.rect.origin.y, placed.rect.size.width));
        entry.0 = entry.0.min(placed.rect.origin.y);
        entry.1 = entry.1.max(placed.rect.size.width);
    }

    for (x, (top, width)) in bands {
        let length = if continuation {
            width
        } else {
            FOOTNOTE_SEPARATOR_LENGTH.min(width)
        };
        list.push(PaintItem::Line {
            from: Point::new(x, top),
            to: Point::new(x + length, top),
            stroke: Stroke {
                color: Color::BLACK,
                width: stroke_px(FOOTNOTE_SEPARATOR_WIDTH),
            },
        });
    }
}

fn compose_watermark(list: &mut DisplayList, page: &Page) {
    let Some(stamp) = &page.watermark else {
        return;
    };
    list.push(PaintItem::PushLayer {
        transform: stamp.transform,
        blend: LayerBlend::Multiply,
    });
    match &stamp.content {
        PlacedWatermarkContent::Text { runs } => {
            for run in runs {
                list.push(PaintItem::Glyphs { run: run.clone() });
            }
        }
        PlacedWatermarkContent::Picture {
            media,
            rect,
            opacity,
        } => list.push(PaintItem::Image {
            media: media.clone(),
            rect: *rect,
            crop: None,
            transform: None,
            opacity: *opacity,
        }),
    }
    list.push(PaintItem::PopLayer);
}

fn compose_page_borders(list: &mut DisplayList, borders: &ResolvedPageBorders) {
    let rect = borders.rect;
    if let Some(edge) = borders.top {
        paint_border(
            list,
            Rect::new(rect.origin, Size::new(rect.size.width, edge.width)),
            edge,
            BorderAxis::Horizontal,
        );
    }
    if let Some(edge) = borders.bottom {
        paint_border(
            list,
            Rect::new(
                Point::new(rect.origin.x, rect.bottom() - edge.width),
                Size::new(rect.size.width, edge.width),
            ),
            edge,
            BorderAxis::Horizontal,
        );
    }
    if let Some(edge) = borders.start {
        paint_border(
            list,
            Rect::new(rect.origin, Size::new(edge.width, rect.size.height)),
            edge,
            BorderAxis::Vertical,
        );
    }
    if let Some(edge) = borders.end {
        paint_border(
            list,
            Rect::new(
                Point::new(rect.right() - edge.width, rect.origin.y),
                Size::new(edge.width, rect.size.height),
            ),
            edge,
            BorderAxis::Vertical,
        );
    }
}

fn compose_run_border(list: &mut DisplayList, rect: Rect, edge: ResolvedEdge) {
    if rect.size.width <= Twip::ZERO || rect.size.height <= Twip::ZERO {
        return;
    }
    paint_border(
        list,
        Rect::new(rect.origin, Size::new(rect.size.width, edge.width)),
        edge,
        BorderAxis::Horizontal,
    );
    paint_border(
        list,
        Rect::new(
            Point::new(rect.origin.x, rect.bottom() - edge.width),
            Size::new(rect.size.width, edge.width),
        ),
        edge,
        BorderAxis::Horizontal,
    );
    paint_border(
        list,
        Rect::new(rect.origin, Size::new(edge.width, rect.size.height)),
        edge,
        BorderAxis::Vertical,
    );
    paint_border(
        list,
        Rect::new(
            Point::new(rect.right() - edge.width, rect.origin.y),
            Size::new(edge.width, rect.size.height),
        ),
        edge,
        BorderAxis::Vertical,
    );
}

const EMPHASIS_MARK_EM_DIVISOR: i32 = 4;

fn compose_emphasis_marks(
    list: &mut DisplayList,
    run: &crate::docs::layout::text::GlyphRun,
    origin: Point,
    line_ascent: Twip,
    line_descent: Twip,
    mark: crate::docs::model::v1::EmphasisMark,
) {
    use crate::docs::model::v1::EmphasisMark;

    if run.is_marker || run.is_leader || matches!(mark, EmphasisMark::None) {
        return;
    }
    let diameter = Twip((run.size.raw() / EMPHASIS_MARK_EM_DIVISOR).max(1));
    let gap = Twip((diameter.raw() / 4).max(1));
    let ascent = if run.ascent > Twip::ZERO {
        run.ascent
    } else {
        line_ascent
    };
    let descent = if run.descent > Twip::ZERO {
        run.descent
    } else {
        line_descent
    };
    let top = match mark {
        EmphasisMark::UnderDot => origin.y + descent + gap,
        _ => origin.y - ascent - gap - diameter,
    };
    let width = match mark {
        EmphasisMark::Comma => Twip((diameter.raw() * 3 / 5).max(1)),
        _ => diameter,
    };
    let color = rgba(run.color);

    let mut x = origin.x;
    let mut index = 0;
    while index < run.glyphs.len() {
        let cluster = run.glyphs[index].cluster;
        let mut advance = Twip::ZERO;
        let mut blank = true;
        while index < run.glyphs.len() && run.glyphs[index].cluster == cluster {
            advance = advance + run.glyphs[index].advance;
            blank &= run.glyphs[index].is_whitespace;
            index += 1;
        }
        let next_x = x + advance;
        if !blank && advance > Twip::ZERO {
            let center = Twip(x.raw() + advance.raw() / 2);
            let rect = Rect::new(
                Point::new(Twip(center.raw() - width.raw() / 2), top),
                Size::new(width, diameter),
            );
            match mark {
                EmphasisMark::Circle => list.push(PaintItem::Ellipse {
                    rect,
                    fill: None,
                    stroke: Some(Stroke {
                        color,
                        width: stroke_px(Twip((diameter.raw() / 5).max(1))),
                    }),
                }),
                _ => list.push(PaintItem::Ellipse {
                    rect,
                    fill: Some(color),
                    stroke: None,
                }),
            }
        }
        x = next_x;
    }
}

fn compose_anchor(list: &mut DisplayList, anchor: &PlacedAnchor, marks: &mut MarkLayer) {
    push_shadow_items(list, anchor);
    match &anchor.content {
        AnchorContent::Image {
            media,
            crop,
            border,
            opacity,
        } => {
            list.push(PaintItem::Image {
                media: media.clone(),
                rect: anchor.rect,
                crop: *crop,
                transform: anchor.transform,
                opacity: *opacity,
            });
            if let Some(border) = border {
                list.push(PaintItem::Shape {
                    geometry: ShapeGeometry::Rect { rect: anchor.rect },
                    fill: None,
                    stroke: Some(shape_outline(border)),
                    head_end: None,
                    tail_end: None,
                    transform: anchor.transform,
                });
            }
        }
        AnchorContent::Rectangle { .. }
        | AnchorContent::Ellipse { .. }
        | AnchorContent::RoundedRectangle { .. }
        | AnchorContent::Path { .. }
        | AnchorContent::Line { .. } => {
            push_shape_items(list, &anchor.content, anchor.rect, anchor.transform);
        }
        AnchorContent::TextBox {
            blocks,
            fill,
            border,
            content_layout,
            backdrop,
            orientation,
        } => {
            let chrome_layer = anchor.transform.is_some();
            let chrome_transform = if chrome_layer {
                list.push(PaintItem::PushLayer {
                    transform: anchor.transform,
                    blend: LayerBlend::Normal,
                });
                None
            } else {
                anchor.transform
            };
            if let Some(content) = backdrop.as_deref() {
                push_shape_items(list, content, anchor.rect, chrome_transform);
            }
            if let Some(fill) = fill {
                list.push(PaintItem::Shape {
                    geometry: ShapeGeometry::Rect { rect: anchor.rect },
                    fill: Some(fill_to_display(fill)),
                    stroke: None,
                    head_end: None,
                    tail_end: None,
                    transform: chrome_transform,
                });
            }
            if let Some(border) = border {
                list.push(PaintItem::Rect {
                    rect: anchor.rect,
                    fill: None,
                    stroke: Some(Stroke {
                        color: rgba(border.color),
                        width: stroke_px(border.width),
                    }),
                });
            }
            if chrome_layer {
                list.push(PaintItem::PopLayer);
            }
            let content_box = orientation.content_box(anchor.rect);
            let text_transform = orientation.transform(anchor.rect);
            if text_transform.is_some() {
                list.push(PaintItem::PushLayer {
                    transform: text_transform,
                    blend: LayerBlend::Normal,
                });
            }
            let content_origin = Point::new(
                content_box.origin.x + content_layout.origin.x,
                content_box.origin.y + content_layout.origin.y,
            );
            let clip = text_box_clip(content_box, *content_layout);
            list.push(PaintItem::PushClip(clip));
            let inner =
                Twip((content_box.size.width.raw() - 2 * content_layout.origin.x.raw()).max(0));
            compose_blocks(list, blocks, content_origin, inner, marks);
            list.push(PaintItem::PopClip);
            if text_transform.is_some() {
                list.push(PaintItem::PopLayer);
            }
        }
        AnchorContent::Chart { primitives } => {
            list.push(PaintItem::PushClip(anchor.rect));
            for primitive in primitives {
                compose_chart_primitive(list, primitive, anchor.rect.origin);
            }
            list.push(PaintItem::PopClip);
        }
        AnchorContent::Table { rows } => {
            compose_blocks(
                list,
                rows,
                anchor.rect.origin,
                anchor.rect.size.width,
                marks,
            );
        }
    }
}

fn push_shadow_items(list: &mut DisplayList, anchor: &PlacedAnchor) {
    let Some(shadow) = anchor.shadow.as_ref() else {
        return;
    };
    let mut silhouettes = DisplayList::new();
    match &anchor.content {
        AnchorContent::TextBox {
            fill,
            border,
            backdrop,
            ..
        } => {
            if let Some(content) = backdrop.as_deref() {
                push_shape_items(&mut silhouettes, content, anchor.rect, anchor.transform);
            } else if fill.is_some() || border.is_some() {
                silhouettes.push(PaintItem::Shape {
                    geometry: ShapeGeometry::Rect { rect: anchor.rect },
                    fill: fill.as_ref().map(fill_to_display),
                    stroke: border.as_ref().map(|border| ShapeOutline {
                        color: rgba(border.color),
                        width: stroke_px(border.width),
                        dash: crate::docs::model::v1::DashStyle::Solid,
                    }),
                    head_end: None,
                    tail_end: None,
                    transform: anchor.transform,
                });
            }
        }
        other => push_shape_items(&mut silhouettes, other, anchor.rect, anchor.transform),
    }
    let (mut dx, mut dy) = shadow.offset_emu();
    if shadow.rotates_with_shape()
        && let Some(transform) = anchor.transform
        && transform.rotation != 0
    {
        let turn = (f64::from(transform.rotation) / 60_000.0).to_radians();
        let (sin, cos) = turn.sin_cos();
        (dx, dy) = (dx * cos - dy * sin, dx * sin + dy * cos);
    }
    let offset = Point::new(
        crate::docs::layout::units::emu_to_twip_rounded(dx),
        crate::docs::layout::units::emu_to_twip_rounded(dy),
    );
    let blur = crate::docs::layout::units::emu_to_twip_extent(shadow.blur_rad_emu);
    let color = rgba([
        shadow.color.r,
        shadow.color.g,
        shadow.color.b,
        shadow.color.a,
    ]);
    for item in silhouettes.items {
        if let PaintItem::Shape {
            geometry,
            fill,
            stroke,
            transform,
            ..
        } = item
            && (fill.is_some() || stroke.is_some())
        {
            list.push(PaintItem::Shadow {
                geometry,
                filled: fill.is_some(),
                stroke_width: stroke.map(|outline| outline.width),
                color,
                offset,
                blur,
                transform,
            });
        }
    }
}

fn push_shape_items(
    list: &mut DisplayList,
    content: &AnchorContent,
    rect: Rect,
    transform: Option<crate::docs::layout::display::ShapeTransform>,
) {
    let single =
        |geometry, fill: Option<&crate::docs::model::v1::Fill>, stroke: Option<&AnchorStroke>| {
            PaintItem::Shape {
                geometry,
                fill: fill.map(fill_to_display),
                stroke: stroke.map(shape_outline),
                head_end: None,
                tail_end: None,
                transform,
            }
        };
    match content {
        AnchorContent::Rectangle { fill, stroke } => list.push(single(
            ShapeGeometry::Rect { rect },
            fill.as_ref(),
            stroke.as_ref(),
        )),
        AnchorContent::Ellipse { fill, stroke } => list.push(single(
            ShapeGeometry::Ellipse { rect },
            fill.as_ref(),
            stroke.as_ref(),
        )),
        AnchorContent::RoundedRectangle {
            radius,
            fill,
            stroke,
        } => list.push(single(
            ShapeGeometry::RoundedRect {
                rect,
                radius: *radius,
            },
            fill.as_ref(),
            stroke.as_ref(),
        )),
        AnchorContent::Path {
            paths,
            fill,
            stroke,
            head_end,
            tail_end,
        } => {
            let open_stroked = |path: &crate::docs::layout::page::AnchorPath| {
                path.stroke
                    && crate::docs::layout::display::open_path_ends(&path.commands).is_some()
            };
            let head_at = paths.iter().position(open_stroked);
            let tail_at = paths.iter().rposition(open_stroked);
            for (index, path) in paths.iter().enumerate() {
                if path.fill == PathFill::None && !path.stroke {
                    continue;
                }
                let fill = fill.as_ref().and_then(|fill| shaded_fill(fill, path.fill));
                let stroke = stroke.as_ref().filter(|_| path.stroke).map(shape_outline);
                list.push(PaintItem::Shape {
                    geometry: ShapeGeometry::Path {
                        commands: path.commands.clone(),
                        closed: false,
                        fill_rule: path.fill_rule,
                    },
                    fill,
                    stroke,
                    head_end: if head_at == Some(index) {
                        *head_end
                    } else {
                        None
                    },
                    tail_end: if tail_at == Some(index) {
                        *tail_end
                    } else {
                        None
                    },
                    transform,
                });
            }
        }
        AnchorContent::Line {
            from,
            to,
            stroke,
            head_end,
            tail_end,
        } => list.push(PaintItem::Shape {
            geometry: ShapeGeometry::Line {
                from: *from,
                to: *to,
            },
            fill: None,
            stroke: Some(shape_outline(stroke)),
            head_end: *head_end,
            tail_end: *tail_end,
            transform,
        }),
        AnchorContent::Image { .. }
        | AnchorContent::TextBox { .. }
        | AnchorContent::Table { .. }
        | AnchorContent::Chart { .. } => {}
    }
}

fn shaded_fill(fill: &crate::docs::model::v1::Fill, mode: PathFill) -> Option<Fill> {
    let factor = match mode {
        PathFill::None => return None,
        PathFill::Norm => return Some(fill_to_display(fill)),
        PathFill::Darken => -0.6,
        PathFill::DarkenLess => -0.8,
        PathFill::Lighten => 0.6,
        PathFill::LightenLess => 0.8,
    };
    let shade = |color: Color| {
        let channel = |value: u8| {
            let value = f32::from(value);
            let shaded = if factor < 0.0 {
                value * -factor
            } else {
                255.0 - (255.0 - value) * factor
            };
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            {
                shaded.round().clamp(0.0, 255.0) as u8
            }
        };
        Color {
            r: channel(color.r),
            g: channel(color.g),
            b: channel(color.b),
            a: color.a,
        }
    };
    Some(match fill_to_display(fill) {
        Fill::Solid(color) => Fill::Solid(shade(color)),
        Fill::Gradient(mut gradient) => {
            for stop in &mut gradient.stops {
                stop.color = shade(stop.color);
            }
            Fill::Gradient(gradient)
        }
    })
}

fn text_box_clip(rect: Rect, layout: TextBoxContentLayout) -> Rect {
    const PAD: i32 = 1_000_000;
    let (y, height) = if layout.clip_vertical {
        (rect.origin.y, rect.size.height)
    } else {
        (
            Twip(rect.origin.y.raw().saturating_sub(PAD)),
            Twip(rect.size.height.raw().saturating_add(PAD.saturating_mul(2))),
        )
    };
    Rect::new(
        Point::new(rect.origin.x, y),
        Size::new(rect.size.width, height),
    )
}

#[cfg(test)]
fn compose_fragment(
    list: &mut DisplayList,
    fragment: &BlockFragment,
    origin: Point,
    measure: Twip,
    marks: &mut MarkLayer,
) {
    compose_fragment_above(list, fragment, origin, measure, marks, None);
}

fn compose_placed_stack(list: &mut DisplayList, stack: &[PlacedFragment], marks: &mut MarkLayer) {
    for (index, placed) in stack.iter().enumerate() {
        let below = stack
            .get(index + 1)
            .filter(|next| {
                next.rect.origin.x == placed.rect.origin.x
                    && next.rect.origin.y == placed.rect.bottom()
            })
            .map(|next| &next.fragment);
        compose_fragment_above(
            list,
            &placed.fragment,
            placed.rect.origin,
            placed.rect.size.width,
            marks,
            below,
        );
    }
}

fn compose_fragment_above(
    list: &mut DisplayList,
    fragment: &BlockFragment,
    origin: Point,
    measure: Twip,
    marks: &mut MarkLayer,
    below: Option<&BlockFragment>,
) {
    match fragment {
        BlockFragment::Paragraph {
            lines,
            box_metrics,
            decor,
            ..
        } => {
            let content_origin = Point::new(
                origin.x + box_metrics.indent_start,
                origin.y + box_metrics.space_before,
            );
            if !decor.is_empty() {
                let box_width = Twip(
                    (decor.width.raw()
                        - box_metrics.indent_start.raw()
                        - box_metrics.indent_end.raw())
                    .max(0),
                );
                let box_rect = Rect::new(content_origin, Size::new(box_width, lines.height()));
                compose_paragraph_decor(list, box_rect, decor);
            }
            let content_measure = Twip(
                (measure.raw() - box_metrics.indent_start.raw() - box_metrics.indent_end.raw())
                    .max(0),
            );
            compose_paragraph_into(list, lines, content_origin, content_measure, marks);
        }
        BlockFragment::TableRow {
            cells, clip, table, ..
        } => {
            let row_height = fragment.height();
            for cell in cells {
                if matches!(cell.vertical_merge, CellVerticalMerge::Continue) {
                    continue;
                }
                let cell_height = cell.box_height(row_height);
                let cell_origin = Point::new(origin.x + cell.x, origin.y + cell.cell_spacing.top);
                let cell_rect = Rect::new(cell_origin, Size::new(cell.width, cell_height));
                if !cell.table_borders.is_empty() {
                    let table_slot = Rect::new(
                        Point::new(cell_origin.x - cell.cell_spacing.start, origin.y),
                        Size::new(
                            cell.width + cell.cell_spacing.start + cell.cell_spacing.end,
                            cell_height + cell.cell_spacing.top + cell.cell_spacing.bottom,
                        ),
                    );
                    compose_cell_borders(
                        list,
                        table_slot,
                        &cell.table_borders,
                        EdgeOwnership::OWN_BOX,
                    );
                }
                if let Some(fill) = cell.shading {
                    list.push(PaintItem::Rect {
                        rect: cell_rect,
                        fill: Some(rgba(fill)),
                        stroke: None,
                    });
                }
            }
            let below_row = match below {
                Some(BlockFragment::TableRow {
                    table: below_table,
                    cells: below_cells,
                    ..
                }) if below_table == table => Some(below_cells.as_slice()),
                _ => None,
            };
            let edges = RowEdgeIndex::new(cells, below_row);
            for cell in cells {
                if matches!(cell.vertical_merge, CellVerticalMerge::Continue) {
                    continue;
                }
                let cell_height = cell.box_height(row_height);
                let cell_origin = Point::new(origin.x + cell.x, origin.y + cell.cell_spacing.top);
                let cell_rect = Rect::new(cell_origin, Size::new(cell.width, cell_height));
                compose_cell_borders(list, cell_rect, &cell.borders, edges.ownership(cell));
                if let Some(turned) = cell.turned_content(cell_origin) {
                    list.push(PaintItem::PushClip(cell_rect));
                    list.push(PaintItem::PushLayer {
                        transform: turned.orientation.transform(turned.frame),
                        blend: LayerBlend::Normal,
                    });
                    let mut turned_marks = marks.fork();
                    compose_blocks(
                        list,
                        &cell.blocks,
                        turned.origin,
                        turned.measure,
                        &mut turned_marks,
                    );
                    list.items.extend(turned_marks.into_items());
                    list.push(PaintItem::PopLayer);
                    list.push(PaintItem::PopClip);
                    continue;
                }
                let content_origin = Point::new(
                    cell_origin.x + cell.margins.start,
                    cell_origin.y + cell.content_y_offset(cell_height),
                );
                let cell_measure = Twip(
                    (cell.width.raw() - cell.margins.start.raw() - cell.margins.end.raw()).max(0),
                );
                if *clip {
                    list.push(PaintItem::PushClip(cell_rect));
                    compose_blocks(list, &cell.blocks, content_origin, cell_measure, marks);
                    list.push(PaintItem::PopClip);
                } else {
                    compose_blocks(list, &cell.blocks, content_origin, cell_measure, marks);
                }
            }
        }
    }
}

const MAX_BORDER_PATTERN_RECTS: usize = 2_048;

#[derive(Clone, Copy)]
enum BorderAxis {
    Horizontal,
    Vertical,
}

#[derive(Clone, Copy)]
struct EdgeOwnership {
    centred: bool,
    start: bool,
    bottom: bool,
}

impl EdgeOwnership {
    const OWN_BOX: Self = Self {
        centred: false,
        start: true,
        bottom: true,
    };
}

struct RowEdgeIndex {
    right_edges: Vec<Twip>,
    below: Option<Vec<(Twip, Twip)>>,
}

impl RowEdgeIndex {
    fn new(cells: &[CellFragment], below: Option<&[CellFragment]>) -> Self {
        let mut right_edges: Vec<Twip> = cells
            .iter()
            .map(|cell| {
                note_edge_visit();
                cell.x + cell.width
            })
            .collect();
        right_edges.sort_unstable();
        let below = below.map(|row| {
            let mut spans: Vec<(Twip, Twip)> = row
                .iter()
                .inspect(|_| note_edge_visit())
                .filter(|cell| !matches!(cell.vertical_merge, CellVerticalMerge::Continue))
                .map(|cell| (cell.x, cell.x + cell.width))
                .collect();
            spans.sort_unstable_by_key(|span| span.0);
            let mut merged: Vec<(Twip, Twip)> = Vec::with_capacity(spans.len());
            for (start, end) in spans {
                match merged.last_mut() {
                    Some(last) if start <= last.1 => last.1 = last.1.max(end),
                    _ => merged.push((start, end)),
                }
            }
            merged
        });
        Self { right_edges, below }
    }

    fn ownership(&self, cell: &CellFragment) -> EdgeOwnership {
        if !cell.cell_spacing.is_empty() {
            return EdgeOwnership::OWN_BOX;
        }
        let left = cell.x;
        let right = cell.x + cell.width;
        let ending_here = self.right_edges.partition_point(|&x| x <= left)
            - self.right_edges.partition_point(|&x| x < left);
        let shared_start = ending_here > usize::from(cell.width == Twip::ZERO);
        let bottom_shared = !matches!(cell.vertical_merge, CellVerticalMerge::Restart { .. })
            && self
                .below
                .as_deref()
                .is_some_and(|spans| covers(spans, left, right));
        EdgeOwnership {
            centred: true,
            start: !shared_start,
            bottom: !bottom_shared,
        }
    }
}

fn covers(spans: &[(Twip, Twip)], left: Twip, right: Twip) -> bool {
    if left >= right {
        return true;
    }
    let at = spans.partition_point(|span| span.0 <= left);
    at > 0 && spans[at - 1].1 >= right
}

#[cfg(test)]
thread_local! {
    static EDGE_VISITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[inline]
fn note_edge_visit() {
    #[cfg(test)]
    EDGE_VISITS.with(|visits| visits.set(visits.get() + 1));
}

fn compose_cell_borders(
    list: &mut DisplayList,
    rect: Rect,
    borders: &CellBorders,
    own: EdgeOwnership,
) {
    compose_horizontal_border(list, rect, borders.top, &borders.top_segments, false);
    if own.bottom {
        compose_horizontal_border(list, rect, borders.bottom, &borders.bottom_segments, true);
    }
    let vertical = |x: Twip, e: ResolvedEdge, leading: bool| {
        let band = e.total_thickness();
        let left = if own.centred {
            x - Twip(band.raw() / 2)
        } else if leading {
            x
        } else {
            x - band
        };
        Rect::new(
            Point::new(left, rect.origin.y),
            Size::new(band, rect.size.height),
        )
    };
    if let Some(e) = borders.start
        && own.start
    {
        paint_border(
            list,
            vertical(rect.origin.x, e, true),
            e,
            BorderAxis::Vertical,
        );
    }
    if let Some(e) = borders.end {
        paint_border(
            list,
            vertical(rect.right(), e, false),
            e,
            BorderAxis::Vertical,
        );
    }
}

fn compose_horizontal_border(
    list: &mut DisplayList,
    rect: Rect,
    fallback: Option<ResolvedEdge>,
    segments: &[ResolvedBorderSegment],
    bottom: bool,
) {
    if segments.is_empty() {
        let Some(edge) = fallback else {
            return;
        };
        let band = edge.total_thickness();
        let y = if bottom {
            rect.bottom() - band
        } else {
            rect.origin.y
        };
        paint_border(
            list,
            Rect::new(
                Point::new(rect.origin.x, y),
                Size::new(rect.size.width, band),
            ),
            edge,
            BorderAxis::Horizontal,
        );
        return;
    }
    for segment in segments {
        let band = segment.edge.total_thickness();
        let y = if bottom {
            rect.bottom() - band
        } else {
            rect.origin.y
        };
        paint_border(
            list,
            Rect::new(
                Point::new(rect.origin.x + segment.offset, y),
                Size::new(segment.length, band),
            ),
            segment.edge,
            BorderAxis::Horizontal,
        );
    }
}

fn paint_border(list: &mut DisplayList, rect: Rect, edge: ResolvedEdge, axis: BorderAxis) {
    match edge.pattern {
        BorderPattern::Solid => push_border_rect(list, rect, edge.color),
        BorderPattern::Double => {
            let thickness = match axis {
                BorderAxis::Horizontal => rect.size.height,
                BorderAxis::Vertical => rect.size.width,
            };
            let band = Twip((thickness.raw() / 3).max(1));
            match axis {
                BorderAxis::Horizontal => {
                    push_border_rect(
                        list,
                        Rect::new(rect.origin, Size::new(rect.size.width, band)),
                        edge.color,
                    );
                    push_border_rect(
                        list,
                        Rect::new(
                            Point::new(rect.origin.x, rect.bottom() - band),
                            Size::new(rect.size.width, band),
                        ),
                        edge.color,
                    );
                }
                BorderAxis::Vertical => {
                    push_border_rect(
                        list,
                        Rect::new(rect.origin, Size::new(band, rect.size.height)),
                        edge.color,
                    );
                    push_border_rect(
                        list,
                        Rect::new(
                            Point::new(rect.right() - band, rect.origin.y),
                            Size::new(band, rect.size.height),
                        ),
                        edge.color,
                    );
                }
            }
        }
        pattern => {
            if let Some(rects) = patterned_rects(rect, edge.width, pattern, axis) {
                for dash in rects {
                    push_border_rect(list, dash, edge.color);
                }
            } else {
                push_border_rect(list, rect, edge.color);
            }
        }
    }
}

fn patterned_rects(
    rect: Rect,
    width: Twip,
    pattern: BorderPattern,
    axis: BorderAxis,
) -> Option<Vec<Rect>> {
    let runs: &[(i32, i32)] = match pattern {
        BorderPattern::Dotted => &[(1, 1)],
        BorderPattern::Dashed => &[(3, 2)],
        BorderPattern::DotDash => &[(1, 1), (3, 1)],
        BorderPattern::DotDotDash => &[(1, 1), (1, 1), (3, 1)],
        BorderPattern::Solid | BorderPattern::Double => return Some(vec![rect]),
    };
    let start = match axis {
        BorderAxis::Horizontal => rect.origin.x.raw(),
        BorderAxis::Vertical => rect.origin.y.raw(),
    };
    let total = match axis {
        BorderAxis::Horizontal => rect.size.width.raw(),
        BorderAxis::Vertical => rect.size.height.raw(),
    }
    .max(0);
    let end = start.saturating_add(total);
    let unit = width.raw().max(1);
    let cycle_units = runs
        .iter()
        .map(|(on, off)| on.saturating_add(*off))
        .sum::<i32>();
    let cycle = unit.saturating_mul(cycle_units).max(1);
    let mut out = Vec::new();
    let mut cursor = start - start.rem_euclid(cycle);
    let mut run_index = 0usize;
    while cursor < end {
        let (on_units, off_units) = runs[run_index % runs.len()];
        let on = unit.saturating_mul(on_units);
        let paint_start = cursor.max(start);
        let paint_end = cursor.saturating_add(on).min(end);
        if paint_start < paint_end {
            if out.len() == MAX_BORDER_PATTERN_RECTS {
                return None;
            }
            let dash = match axis {
                BorderAxis::Horizontal => Rect::new(
                    Point::new(Twip(paint_start), rect.origin.y),
                    Size::new(Twip(paint_end - paint_start), rect.size.height),
                ),
                BorderAxis::Vertical => Rect::new(
                    Point::new(rect.origin.x, Twip(paint_start)),
                    Size::new(rect.size.width, Twip(paint_end - paint_start)),
                ),
            };
            out.push(dash);
        }
        cursor = cursor.saturating_add(on);
        cursor = cursor.saturating_add(unit.saturating_mul(off_units));
        run_index += 1;
    }
    Some(out)
}

fn push_border_rect(list: &mut DisplayList, rect: Rect, color: [u8; 4]) {
    list.push(PaintItem::Rect {
        rect,
        fill: Some(Color {
            r: color[0],
            g: color[1],
            b: color[2],
            a: color[3],
        }),
        stroke: None,
    });
}

fn inline_image_transform(image: &InlineImage, rect: Rect) -> Option<ShapeTransform> {
    if image.transform.is_identity() {
        return None;
    }
    Some(ShapeTransform {
        rotation: image.transform.rotation,
        flip_h: image.transform.flip_h,
        flip_v: image.transform.flip_v,
        center: Point::new(
            Twip(rect.origin.x.raw() + rect.size.width.raw() / 2),
            Twip(rect.origin.y.raw() + rect.size.height.raw() / 2),
        ),
    })
}

fn compose_paragraph_decor(list: &mut DisplayList, rect: Rect, decor: &ParagraphDecor) {
    let b = &decor.borders;
    let s = &decor.space;
    let out = |edge: Option<ResolvedEdge>, space: Twip| {
        edge.map_or(Twip::ZERO, |edge| space + edge.width)
    };
    let (top, bottom) = (out(b.top, s.top), out(b.bottom, s.bottom));
    let (start, end) = (out(b.start, s.start), out(b.end, s.end));
    let outer = Rect::new(
        Point::new(rect.origin.x - start, rect.origin.y - top),
        Size::new(
            rect.size.width + start + end,
            rect.size.height + top + bottom,
        ),
    );
    if let Some(fill) = decor.shading {
        list.push(PaintItem::Rect {
            rect: outer,
            fill: Some(rgba(fill)),
            stroke: None,
        });
    }
    if let Some(e) = b.top {
        paint_border(
            list,
            Rect::new(outer.origin, Size::new(outer.size.width, e.width)),
            e,
            BorderAxis::Horizontal,
        );
    }
    if let Some(e) = b.bottom {
        paint_border(
            list,
            Rect::new(
                Point::new(outer.origin.x, outer.bottom() - e.width),
                Size::new(outer.size.width, e.width),
            ),
            e,
            BorderAxis::Horizontal,
        );
    }
    if let Some(e) = b.start {
        paint_border(
            list,
            Rect::new(outer.origin, Size::new(e.width, outer.size.height)),
            e,
            BorderAxis::Vertical,
        );
    }
    if let Some(e) = b.end {
        paint_border(
            list,
            Rect::new(
                Point::new(outer.right() - e.width, outer.origin.y),
                Size::new(e.width, outer.size.height),
            ),
            e,
            BorderAxis::Vertical,
        );
    }
}

fn compose_blocks(
    list: &mut DisplayList,
    blocks: &[BlockFragment],
    origin: Point,
    measure: Twip,
    marks: &mut MarkLayer,
) {
    let mut y = origin.y;
    for (index, block) in blocks.iter().enumerate() {
        compose_fragment_above(
            list,
            block,
            Point::new(origin.x, y),
            measure,
            marks,
            blocks.get(index + 1),
        );
        y = y + block.height();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docs::layout::model::{ModelPos, ModelRange};
    use crate::docs::layout::shape::ParleyShaper;
    use crate::docs::layout::text::{Decoration, FontId, LineConstraints, LineShaper, StyledRun};
    use crate::docs::layout::units::Twip;
    use crate::docs::model::NodeId;
    use crate::docs::model::v1::DashStyle;

    fn compose_fragment(list: &mut DisplayList, fragment: &BlockFragment, origin: Point) {
        super::compose_fragment(
            list,
            fragment,
            origin,
            Twip::ZERO,
            &mut MarkLayer::new(FormattingMarks::default()),
        );
    }

    fn compose_anchor(list: &mut DisplayList, anchor: &PlacedAnchor) {
        super::compose_anchor(
            list,
            anchor,
            &mut MarkLayer::new(FormattingMarks::default()),
        );
    }

    #[test]
    fn compose_places_glyph_runs_at_the_paragraph_origin() {
        let shaper = ParleyShaper::new();
        let node = NodeId::from_parts(1, 1).unwrap();
        let layout = shaper.shape_paragraph(
            &[StyledRun {
                text: "Hi".into(),
                requested_family: None,
                requested_family_kind: None,
                font: FontId(0),
                size: Twip::from_points(11),
                character_scale_percent: 100,
                bold: false,
                italic: false,
                letter_spacing: Twip::ZERO,
                color: [0, 0, 0, 255],
                decoration: Decoration::default(),
                highlight: None,
                shading: None,
                baseline_shift: Twip::ZERO,
            }],
            LineConstraints {
                max_width: Twip::from_points(500),
                ..LineConstraints::default()
            },
            ModelRange::new(ModelPos::new(node, 0), ModelPos::new(node, 0)),
        );
        let origin = Point::new(Twip::from_points(72), Twip::from_points(72));
        let list = compose_paragraph(&layout, origin);
        assert!(
            !list.items.is_empty(),
            "the paragraph composes to paint items"
        );
        let PaintItem::Glyphs { run } = &list.items[0] else {
            panic!("expected a glyph run");
        };
        assert!(run.origin.x.raw() >= origin.x.raw());
        assert!(run.origin.y.raw() >= origin.y.raw());
    }

    #[test]
    fn an_exact_height_line_clips_oversized_glyph_ink_to_its_line_box() {
        let shaper = ParleyShaper::new();
        let node = NodeId::from_parts(2, 1).unwrap();
        let layout = shaper.shape_paragraph(
            &[StyledRun {
                text: "Oversized".into(),
                requested_family: None,
                requested_family_kind: None,
                font: FontId(0),
                size: Twip::from_points(24),
                character_scale_percent: 100,
                bold: false,
                italic: false,
                letter_spacing: Twip::ZERO,
                color: [0, 0, 0, 255],
                decoration: Decoration::default(),
                highlight: None,
                shading: None,
                baseline_shift: Twip::ZERO,
            }],
            LineConstraints {
                max_width: Twip::from_points(500),
                line_exact: Some(Twip(120)),
                ..LineConstraints::default()
            },
            ModelRange::new(ModelPos::new(node, 0), ModelPos::new(node, 9)),
        );
        assert_eq!(layout.lines[0].height, Twip(120));
        assert!(layout.lines[0].clip);

        let origin = Point::new(Twip(50), Twip(75));
        let list = compose_paragraph(&layout, origin);
        let PaintItem::PushClip(clip) = &list.items[0] else {
            panic!("an exact line starts a vertical clip");
        };
        assert_eq!(clip.origin.y, origin.y);
        assert_eq!(clip.size.height, Twip(120));
        assert!(matches!(list.items.last(), Some(PaintItem::PopClip)));
    }

    fn bordered_cell(
        id: u64,
        x: i32,
        borders: CellBorders,
    ) -> crate::docs::layout::block::CellFragment {
        use crate::docs::layout::block::{
            CellContentMargins, CellFragment, CellVAlign, CellVerticalMerge,
        };
        CellFragment {
            rotation: None,
            id: NodeId::from_parts(id, 1).unwrap(),
            grid_span: 1,
            x: Twip(x),
            width: Twip(3000),
            cell_spacing: Default::default(),
            blocks: Vec::new(),
            margins: CellContentMargins::default(),
            vertical_alignment: CellVAlign::default(),
            vertical_merge: CellVerticalMerge::None,
            borders,
            border_reserve: crate::docs::layout::block::CellBorderReserve::default(),
            table_borders: CellBorders::default(),
            shading: None,
        }
    }

    fn bordered_row(
        id: u64,
        cells: Vec<crate::docs::layout::block::CellFragment>,
    ) -> BlockFragment {
        BlockFragment::TableRow {
            id: NodeId::from_parts(id, 1).unwrap(),
            table: NodeId::from_parts(900, 1).unwrap(),
            cells,
            height: Twip(400),
            can_split: true,
            header: false,
            merge_keep_next: false,
            clip: false,
        }
    }

    fn edge_of(width: i32, pattern: BorderPattern) -> ResolvedEdge {
        ResolvedEdge {
            color: [0, 0, 0, 255],
            width: Twip(width),
            pattern,
        }
    }

    fn filled(list: &DisplayList) -> Vec<(i32, i32, i32, i32)> {
        list.items
            .iter()
            .filter_map(|item| match item {
                PaintItem::Rect {
                    rect,
                    fill: Some(_),
                    ..
                } => Some((
                    rect.origin.x.raw(),
                    rect.origin.y.raw(),
                    rect.size.width.raw(),
                    rect.size.height.raw(),
                )),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_shared_vertical_cell_edge_is_painted_once_on_the_grid_line() {
        let thick = edge_of(60, BorderPattern::Solid);
        let left = bordered_cell(
            1,
            0,
            CellBorders {
                end: Some(thick),
                ..CellBorders::default()
            },
        );
        let right = bordered_cell(
            2,
            3000,
            CellBorders {
                start: Some(thick),
                ..CellBorders::default()
            },
        );
        let mut list = DisplayList::new();
        compose_fragment(
            &mut list,
            &bordered_row(10, vec![left, right]),
            Point::new(Twip::ZERO, Twip::ZERO),
        );
        let bands = filled(&list);
        assert_eq!(
            bands,
            vec![(2970, 0, 60, 400)],
            "one 60-twip band centred on the grid line at x=3000"
        );
    }

    #[test]
    fn a_shared_horizontal_cell_edge_is_painted_once_by_the_row_below() {
        let rule = edge_of(60, BorderPattern::Solid);
        let upper = bordered_row(
            10,
            vec![bordered_cell(
                1,
                0,
                CellBorders {
                    bottom: Some(rule),
                    ..CellBorders::default()
                },
            )],
        );
        let lower = bordered_row(
            11,
            vec![bordered_cell(
                2,
                0,
                CellBorders {
                    top: Some(rule),
                    ..CellBorders::default()
                },
            )],
        );
        let mut list = DisplayList::new();
        compose_blocks(
            &mut list,
            &[upper.clone(), lower],
            Point::new(Twip::ZERO, Twip::ZERO),
            Twip(3000),
            &mut MarkLayer::new(FormattingMarks::default()),
        );
        assert_eq!(
            filled(&list),
            vec![(0, 400, 3000, 60)],
            "one band, at the top of the lower row"
        );

        let mut alone = DisplayList::new();
        compose_fragment(&mut alone, &upper, Point::new(Twip::ZERO, Twip::ZERO));
        assert_eq!(
            filled(&alone),
            vec![(0, 340, 3000, 60)],
            "with nothing below, the row closes itself"
        );
    }

    fn ruled_row(id: u64) -> BlockFragment {
        let rule = edge_of(60, BorderPattern::Solid);
        bordered_row(
            id,
            vec![bordered_cell(
                id,
                0,
                CellBorders {
                    top: Some(rule),
                    bottom: Some(rule),
                    ..CellBorders::default()
                },
            )],
        )
    }

    fn placed_at(fragment: BlockFragment, x: i32, y: i32) -> PlacedFragment {
        let height = fragment.height();
        PlacedFragment {
            fragment,
            rect: Rect::new(Point::new(Twip(x), Twip(y)), Size::new(Twip(3000), height)),
            section: None,
        }
    }

    fn empty_page() -> Page {
        use crate::docs::layout::page::{FlowPos, FlowSpan};
        let node = NodeId::from_parts(1, 1).unwrap();
        let at = FlowPos {
            fragment: 0,
            line: 0,
        };
        Page {
            number: 1,
            section: crate::docs::model::v1::SectionId::new(node),
            page_size: Size::new(Twip(12_240), Twip(15_840)),
            content_area: Rect::new(
                Point::new(Twip(1440), Twip(1440)),
                Size::new(Twip(9360), Twip(12_960)),
            ),
            placed: Vec::new(),
            header: Vec::new(),
            footer: Vec::new(),
            anchored: Vec::new(),
            footnotes: Vec::new(),
            separators: Vec::new(),
            page_borders: None,
            line_numbers: Vec::new(),
            watermark: None,
            start: ModelPos::new(node, 0),
            end: ModelPos::new(node, 0),
            flow: FlowSpan { start: at, end: at },
        }
    }

    fn page_bands(page: &Page) -> Vec<(i32, i32, i32, i32)> {
        let mut bands = filled(&compose_page(page));
        bands.sort_unstable();
        bands
    }

    #[test]
    fn a_table_row_at_a_column_foot_paints_its_own_bottom_edge() {
        let mut page = empty_page();
        page.placed = vec![
            placed_at(ruled_row(10), 0, 0),
            placed_at(ruled_row(11), 0, 400),
            placed_at(ruled_row(12), 5000, 0),
        ];
        assert_eq!(
            page_bands(&page),
            vec![
                (0, 0, 3000, 60),
                (0, 400, 3000, 60),
                (0, 740, 3000, 60),
                (5000, 0, 3000, 60),
                (5000, 340, 3000, 60),
            ],
            "the column-1 foot row keeps its bottom rule; the shared rule between \
             rows 10 and 11 is painted once"
        );
    }

    #[test]
    fn header_footer_and_footnote_tables_paint_a_shared_row_edge_once() {
        let stack = || {
            vec![
                placed_at(ruled_row(10), 0, 0),
                placed_at(ruled_row(11), 0, 400),
            ]
        };
        let once = vec![(0, 0, 3000, 60), (0, 400, 3000, 60), (0, 740, 3000, 60)];
        for band in ["header", "footer", "footnotes"] {
            let mut page = empty_page();
            match band {
                "header" => page.header = stack(),
                "footer" => page.footer = stack(),
                _ => page.footnotes = stack(),
            }
            assert_eq!(
                page_bands(&page),
                once,
                "the {band} table paints the rule between its rows once, not as \
                 the upper row's bottom plus the lower row's top"
            );
        }
    }

    #[test]
    fn doubling_a_row_doubles_the_edge_ownership_work_not_squares_it() {
        let visits = |n: usize| {
            let rule = edge_of(20, BorderPattern::Solid);
            let row = |id: u64| {
                let cells = (0..n)
                    .map(|i| {
                        bordered_cell(
                            id * 1000 + i as u64,
                            (i * 3000) as i32,
                            CellBorders {
                                top: Some(rule),
                                bottom: Some(rule),
                                start: Some(rule),
                                end: Some(rule),
                                ..CellBorders::default()
                            },
                        )
                    })
                    .collect();
                bordered_row(id, cells)
            };
            EDGE_VISITS.with(|visits| visits.set(0));
            let mut list = DisplayList::new();
            compose_blocks(
                &mut list,
                &[row(1), row(2)],
                Point::new(Twip::ZERO, Twip::ZERO),
                Twip(3000),
                &mut MarkLayer::new(FormattingMarks::default()),
            );
            EDGE_VISITS.with(std::cell::Cell::get)
        };
        let (small, double) = (visits(32), visits(64));
        let ratio = double as f64 / small as f64;
        assert!(
            ratio < 2.6,
            "doubling a row's cells must roughly double the edge-ownership work, \
             not square it ({small} -> {double} cell visits, ratio {ratio:.2})"
        );
    }

    #[test]
    fn a_double_cell_edge_paints_line_gap_line_across_its_reserved_band() {
        let double = edge_of(20, BorderPattern::Double);
        let cell = bordered_cell(
            1,
            0,
            CellBorders {
                top: Some(double),
                ..CellBorders::default()
            },
        );
        let mut list = DisplayList::new();
        compose_fragment(
            &mut list,
            &bordered_row(10, vec![cell]),
            Point::new(Twip::ZERO, Twip::ZERO),
        );
        assert_eq!(
            filled(&list),
            vec![(0, 0, 3000, 20), (0, 40, 3000, 20)],
            "two 20-twip lines with a 20-twip gap: a 60-twip band"
        );
    }

    #[test]
    fn an_exact_row_clips_and_draws_its_resolved_borders() {
        use crate::docs::layout::block::{
            BlockFragment, CellBorders, CellContentMargins, CellFragment, CellVAlign,
            CellVerticalMerge, ResolvedEdge,
        };
        use crate::docs::layout::units::Size;
        let cell = CellFragment {
            rotation: None,
            id: NodeId::from_parts(1, 1).unwrap(),
            grid_span: 1,
            x: Twip::ZERO,
            width: Twip(3000),
            cell_spacing: Default::default(),
            blocks: Vec::new(),
            margins: CellContentMargins::default(),
            vertical_alignment: CellVAlign::default(),
            vertical_merge: CellVerticalMerge::None,
            borders: CellBorders {
                bottom: Some(ResolvedEdge {
                    color: [10, 20, 30, 255],
                    width: Twip(40),
                    pattern: BorderPattern::Solid,
                }),
                ..CellBorders::default()
            },
            border_reserve: crate::docs::layout::block::CellBorderReserve::default(),
            table_borders: CellBorders::default(),
            shading: None,
        };
        let row = BlockFragment::TableRow {
            id: NodeId::from_parts(2, 1).unwrap(),
            table: NodeId::from_parts(3, 1).unwrap(),
            cells: vec![cell],
            height: Twip(300),
            can_split: false,
            header: false,
            merge_keep_next: false,
            clip: true,
        };
        let mut list = DisplayList::new();
        compose_fragment(&mut list, &row, Point::new(Twip(100), Twip(200)));

        assert!(
            list.items
                .iter()
                .any(|i| matches!(i, PaintItem::PushClip(_))),
            "an exact row pushes a clip"
        );
        assert!(
            list.items.iter().any(|i| matches!(i, PaintItem::PopClip)),
            "and pops it"
        );
        let border = list.items.iter().find_map(|i| match i {
            PaintItem::Rect {
                rect,
                fill: Some(color),
                stroke: None,
            } if rect.size == Size::new(Twip(3000), Twip(40)) => Some(*color),
            _ => None,
        });
        let color = border.expect("the resolved bottom border is drawn");
        assert_eq!(color.r, 10);
        assert_eq!(color.g, 20);
        assert_eq!(color.b, 30);
    }

    #[test]
    fn common_border_patterns_expand_to_deterministic_geometry() {
        let rect = Rect::new(
            Point::new(Twip::ZERO, Twip::ZERO),
            Size::new(Twip(100), Twip(10)),
        );
        let cases = [
            (
                BorderPattern::Dotted,
                vec![(0, 10), (20, 10), (40, 10), (60, 10), (80, 10)],
            ),
            (BorderPattern::Dashed, vec![(0, 30), (50, 30)]),
            (
                BorderPattern::DotDash,
                vec![(0, 10), (20, 30), (60, 10), (80, 20)],
            ),
            (
                BorderPattern::DotDotDash,
                vec![(0, 10), (20, 10), (40, 30), (80, 10)],
            ),
        ];
        for (pattern, expected) in cases {
            let mut list = DisplayList::new();
            paint_border(
                &mut list,
                rect,
                ResolvedEdge {
                    color: [1, 2, 3, 255],
                    width: Twip(10),
                    pattern,
                },
                BorderAxis::Horizontal,
            );
            let actual: Vec<(i32, i32)> = list
                .items
                .iter()
                .filter_map(|item| match item {
                    PaintItem::Rect { rect, .. } => {
                        Some((rect.origin.x.raw(), rect.size.width.raw()))
                    }
                    _ => None,
                })
                .collect();
            assert_eq!(actual, expected, "{pattern:?} keeps a stable phase");
        }
    }

    #[test]
    fn shared_dashes_keep_the_same_phase_across_different_segment_partitions() {
        let make_rect = |x, width| {
            Rect::new(
                Point::new(Twip(x), Twip::ZERO),
                Size::new(Twip(width), Twip(10)),
            )
        };
        let covered = |rects: Vec<Rect>| {
            rects
                .into_iter()
                .flat_map(|rect| rect.origin.x.raw()..rect.right().raw())
                .collect::<std::collections::BTreeSet<_>>()
        };
        let whole = covered(
            patterned_rects(
                make_rect(13, 100),
                Twip(10),
                BorderPattern::DotDash,
                BorderAxis::Horizontal,
            )
            .unwrap(),
        );
        let partitioned = covered(
            [
                patterned_rects(
                    make_rect(13, 37),
                    Twip(10),
                    BorderPattern::DotDash,
                    BorderAxis::Horizontal,
                )
                .unwrap(),
                patterned_rects(
                    make_rect(50, 63),
                    Twip(10),
                    BorderPattern::DotDash,
                    BorderAxis::Horizontal,
                )
                .unwrap(),
            ]
            .concat(),
        );
        assert_eq!(
            whole, partitioned,
            "both cells sharing an edge paint the same on/off twips"
        );
    }

    #[test]
    fn a_double_border_paints_two_parallel_bands_inside_the_total_width() {
        let mut list = DisplayList::new();
        paint_border(
            &mut list,
            Rect::new(
                Point::new(Twip(100), Twip(200)),
                Size::new(Twip(500), Twip(60)),
            ),
            ResolvedEdge {
                color: [1, 2, 3, 255],
                width: Twip(60),
                pattern: BorderPattern::Double,
            },
            BorderAxis::Horizontal,
        );
        let bands: Vec<(i32, i32)> = list
            .items
            .iter()
            .filter_map(|item| match item {
                PaintItem::Rect { rect, .. } => Some((rect.origin.y.raw(), rect.size.height.raw())),
                _ => None,
            })
            .collect();
        assert_eq!(bands, vec![(200, 20), (240, 20)]);
    }

    #[test]
    fn pathological_dash_expansion_falls_back_to_one_bounded_solid_band() {
        let rect = Rect::new(
            Point::new(Twip::ZERO, Twip::ZERO),
            Size::new(Twip(10_000), Twip(1)),
        );
        let mut list = DisplayList::new();
        paint_border(
            &mut list,
            rect,
            ResolvedEdge {
                color: [1, 2, 3, 255],
                width: Twip(1),
                pattern: BorderPattern::Dotted,
            },
            BorderAxis::Horizontal,
        );
        assert_eq!(list.items.len(), 1);
        assert!(matches!(
            list.items[0],
            PaintItem::Rect {
                rect: painted,
                ..
            } if painted == rect
        ));
    }

    #[test]
    fn horizontal_border_segments_override_the_whole_side_fallback() {
        let mut list = DisplayList::new();
        let borders = CellBorders {
            bottom: Some(ResolvedEdge {
                color: [255, 0, 255, 255],
                width: Twip(5),
                pattern: BorderPattern::Solid,
            }),
            bottom_segments: vec![
                ResolvedBorderSegment {
                    offset: Twip(0),
                    length: Twip(50),
                    edge: ResolvedEdge {
                        color: [255, 0, 0, 255],
                        width: Twip(10),
                        pattern: BorderPattern::Solid,
                    },
                },
                ResolvedBorderSegment {
                    offset: Twip(50),
                    length: Twip(50),
                    edge: ResolvedEdge {
                        color: [0, 0, 255, 255],
                        width: Twip(10),
                        pattern: BorderPattern::Solid,
                    },
                },
            ],
            ..CellBorders::default()
        };
        compose_cell_borders(
            &mut list,
            Rect::new(
                Point::new(Twip(20), Twip(30)),
                Size::new(Twip(100), Twip(40)),
            ),
            &borders,
            EdgeOwnership::OWN_BOX,
        );
        let painted: Vec<(i32, i32, Color)> = list
            .items
            .iter()
            .filter_map(|item| match item {
                PaintItem::Rect {
                    rect,
                    fill: Some(color),
                    ..
                } => Some((rect.origin.x.raw(), rect.size.width.raw(), *color)),
                _ => None,
            })
            .collect();
        assert_eq!(
            painted,
            vec![
                (20, 50, Color::rgb(255, 0, 0)),
                (70, 50, Color::rgb(0, 0, 255)),
            ],
            "segment geometry and colors paint independently; magenta fallback is absent"
        );
    }

    use crate::docs::layout::block::BlockBorderSpace;
    use crate::docs::layout::block::{BlockBorders, BoxMetrics, ParagraphDecor, ResolvedEdge};
    use crate::docs::layout::text::{Glyph, GlyphRun, Line, LineBreak, LineLayout};

    fn node(id: u64) -> NodeId {
        NodeId::from_parts(id, 1).unwrap()
    }

    fn one_run_line(advance: Twip, highlight: Option<[u8; 4]>) -> LineLayout {
        let run = GlyphRun {
            is_marker: false,
            is_leader: false,
            node: None,
            font: FontId(0),
            size: Twip(200),
            ascent: Twip(0),
            descent: Twip(0),
            character_scale_percent: 100,
            color: [0, 0, 0, 255],
            origin: Point::new(Twip::ZERO, Twip(200)),
            bidi_level: 0,
            decoration: Decoration::default(),
            highlight,
            shading: None,
            glyphs: vec![Glyph {
                id: 1,
                advance,
                cluster: 0,
                is_whitespace: false,
            }],
        };
        LineLayout {
            lines: vec![Line {
                runs: vec![run],
                ascent: Twip(200),
                descent: Twip(50),
                height: Twip(250),
                clip: false,
                range: ModelRange::new(ModelPos::new(node(1), 0), ModelPos::new(node(1), 0)),
                line_break: LineBreak::ParagraphEnd,
                page_break_after: false,
                bars: Vec::new(),
                images: Vec::new(),
                fields: Vec::new(),
                notes: Vec::new(),
                text_boxes: Vec::new(),
                rules: Vec::new(),
                tab_extents: Vec::new(),
                charts: Vec::new(),
            }],
        }
    }

    #[test]
    fn a_bar_tab_stop_draws_a_vertical_rule() {
        let mut layout = one_run_line(Twip(500), None);
        layout.lines[0].bars = vec![Twip(1500)];
        let list = compose_paragraph(&layout, Point::new(Twip(100), Twip(200)));
        let bar = list.items.iter().find_map(|i| match i {
            PaintItem::Rect {
                rect,
                fill: Some(fill),
                stroke: None,
            } if fill.r == 0 && rect.size.width == BAR_TAB_WIDTH => Some(rect.origin.x.raw()),
            _ => None,
        });
        assert_eq!(
            bar,
            Some(100 + 1500),
            "the bar rule is drawn at the paragraph origin plus the stop x"
        );
    }

    #[test]
    fn a_start_indent_shifts_the_composed_run_right() {
        let frag = BlockFragment::Paragraph {
            id: node(1),
            lines: one_run_line(Twip(500), None),
            box_metrics: BoxMetrics {
                indent_start: Twip(720),
                ..BoxMetrics::default()
            },
            break_control: crate::docs::layout::block::BreakControl::default(),
            decor: ParagraphDecor::default(),
        };
        let mut list = DisplayList::new();
        compose_fragment(&mut list, &frag, Point::new(Twip(1000), Twip(2000)));
        let glyph_x = list.items.iter().find_map(|i| match i {
            PaintItem::Glyphs { run } => Some(run.origin.x.raw()),
            _ => None,
        });
        assert_eq!(
            glyph_x,
            Some(1000 + 720),
            "the run starts at the page origin plus the start indent"
        );
    }

    #[test]
    fn a_highlighted_run_emits_a_fill_rect_behind_the_glyphs() {
        let layout = one_run_line(Twip(600), Some([255, 255, 0, 255]));
        let list = compose_paragraph(&layout, Point::new(Twip(100), Twip(200)));
        let fill_idx = list.items.iter().position(|i| {
            matches!(
                i,
                PaintItem::Rect {
                    fill: Some(c),
                    stroke: None,
                    ..
                } if *c == Color { r: 255, g: 255, b: 0, a: 255 }
            )
        });
        let glyph_idx = list
            .items
            .iter()
            .position(|i| matches!(i, PaintItem::Glyphs { .. }));
        let fill_idx = fill_idx.expect("a highlight fill rect is emitted");
        assert!(
            fill_idx < glyph_idx.expect("the glyphs are emitted"),
            "the highlight is painted behind (before) the glyphs"
        );
        let PaintItem::Rect { rect, .. } = &list.items[fill_idx] else {
            unreachable!()
        };
        assert_eq!(rect.size.width, Twip(600));
        assert_eq!(rect.size.height, Twip(250));
    }

    #[test]
    fn a_shaded_paragraph_emits_a_background_rect_covering_its_box() {
        let frag = BlockFragment::Paragraph {
            id: node(1),
            lines: one_run_line(Twip(500), None),
            box_metrics: BoxMetrics::default(),
            break_control: crate::docs::layout::block::BreakControl::default(),
            decor: ParagraphDecor {
                shading: Some([220, 230, 240, 255]),
                borders: BlockBorders::default(),
                space: BlockBorderSpace::default(),
                width: Twip(6000),
            },
        };
        let mut list = DisplayList::new();
        compose_fragment(&mut list, &frag, Point::new(Twip(0), Twip(0)));
        let shade = list.items.iter().find_map(|i| match i {
            PaintItem::Rect {
                rect,
                fill: Some(c),
                stroke: None,
            } if *c
                == (Color {
                    r: 220,
                    g: 230,
                    b: 240,
                    a: 255,
                }) =>
            {
                Some(*rect)
            }
            _ => None,
        });
        let rect = shade.expect("the shaded paragraph emits a background fill");
        assert_eq!(rect.size.width, Twip(6000), "the fill spans the box width");
        assert_eq!(rect.size.height, Twip(250), "and the lines' height");
    }

    #[test]
    fn a_bordered_paragraph_emits_border_edge_rects() {
        let edge = ResolvedEdge {
            color: [10, 20, 30, 255],
            width: Twip(40),
            pattern: BorderPattern::Solid,
        };
        let frag = BlockFragment::Paragraph {
            id: node(1),
            lines: one_run_line(Twip(500), None),
            box_metrics: BoxMetrics::default(),
            break_control: crate::docs::layout::block::BreakControl::default(),
            decor: ParagraphDecor {
                shading: None,
                borders: BlockBorders {
                    top: Some(edge),
                    bottom: Some(edge),
                    start: Some(edge),
                    end: Some(edge),
                },
                space: BlockBorderSpace::default(),
                width: Twip(6000),
            },
        };
        let mut list = DisplayList::new();
        compose_fragment(&mut list, &frag, Point::new(Twip(0), Twip(0)));
        let border_rects = list
            .items
            .iter()
            .filter(|i| {
                matches!(
                    i,
                    PaintItem::Rect {
                        fill: Some(c),
                        stroke: None,
                        ..
                    } if *c == (Color { r: 10, g: 20, b: 30, a: 255 })
                )
            })
            .count();
        assert_eq!(
            border_rects, 4,
            "all four paragraph border edges are stroked"
        );
    }

    fn highlighted_bordered_paragraph(space: BlockBorderSpace) -> BlockFragment {
        let edge = ResolvedEdge {
            color: [192, 0, 0, 255],
            width: Twip(30),
            pattern: BorderPattern::Solid,
        };
        let decor = ParagraphDecor {
            shading: None,
            borders: BlockBorders {
                top: Some(edge),
                bottom: Some(edge),
                start: Some(edge),
                end: Some(edge),
            },
            space,
            width: Twip(6000),
        };
        BlockFragment::Paragraph {
            id: node(1),
            lines: one_run_line(Twip(6000), Some([255, 255, 0, 255])),
            box_metrics: BoxMetrics {
                space_before: decor.band_before(),
                space_after: decor.band_after(),
                ..BoxMetrics::default()
            },
            break_control: crate::docs::layout::block::BreakControl::default(),
            decor,
        }
    }

    fn rects_filled(list: &DisplayList, color: Color) -> Vec<Rect> {
        list.items
            .iter()
            .filter_map(|item| match item {
                PaintItem::Rect {
                    rect,
                    fill: Some(c),
                    stroke: None,
                } if *c == color => Some(*rect),
                _ => None,
            })
            .collect()
    }

    fn overlaps(a: Rect, b: Rect) -> bool {
        a.origin.x < b.right()
            && b.origin.x < a.right()
            && a.origin.y < b.bottom()
            && b.origin.y < a.bottom()
    }

    #[test]
    fn a_run_highlight_never_covers_its_paragraph_border() {
        for space in [
            BlockBorderSpace::default(),
            BlockBorderSpace {
                top: Twip(20),
                bottom: Twip(20),
                start: Twip(80),
                end: Twip(80),
            },
        ] {
            let mut list = DisplayList::new();
            compose_fragment(
                &mut list,
                &highlighted_bordered_paragraph(space),
                Point::new(Twip(1000), Twip(2000)),
            );
            let borders = rects_filled(
                &list,
                Color {
                    r: 192,
                    g: 0,
                    b: 0,
                    a: 255,
                },
            );
            let highlights = rects_filled(
                &list,
                Color {
                    r: 255,
                    g: 255,
                    b: 0,
                    a: 255,
                },
            );
            assert_eq!(borders.len(), 4, "all four border edges paint ({space:?})");
            assert_eq!(highlights.len(), 1, "the run highlight paints ({space:?})");
            for border in &borders {
                assert!(
                    !overlaps(*border, highlights[0]),
                    "border {border:?} shares pixels with highlight {:?} ({space:?})",
                    highlights[0]
                );
            }
        }
    }

    #[test]
    fn a_paragraph_border_stays_inside_the_space_its_box_reserves() {
        let space = BlockBorderSpace {
            top: Twip(20),
            bottom: Twip(20),
            start: Twip(80),
            end: Twip(80),
        };
        let fragment = highlighted_bordered_paragraph(space);
        let top = Twip(2000);
        let bottom = top + fragment.height();
        let mut list = DisplayList::new();
        compose_fragment(&mut list, &fragment, Point::new(Twip(1000), top));
        let borders = rects_filled(
            &list,
            Color {
                r: 192,
                g: 0,
                b: 0,
                a: 255,
            },
        );
        assert_eq!(borders.len(), 4);
        for border in &borders {
            assert!(
                border.origin.y >= top && border.bottom() <= bottom,
                "border {border:?} escapes the fragment's box {top:?}..{bottom:?}"
            );
        }
    }

    #[test]
    fn separated_cell_paints_table_perimeter_and_cell_border_at_distinct_x_positions() {
        use crate::docs::layout::block::{
            BlockFragment, CellBorders, CellBoxSpacing, CellContentMargins, CellFragment,
            CellVAlign, CellVerticalMerge, ResolvedEdge,
        };
        let border = |color| ResolvedEdge {
            color,
            width: Twip(20),
            pattern: BorderPattern::Solid,
        };
        let cell = CellFragment {
            rotation: None,
            id: node(501),
            grid_span: 1,
            x: Twip(120),
            width: Twip(1760),
            cell_spacing: CellBoxSpacing {
                top: Twip(120),
                start: Twip(120),
                bottom: Twip(120),
                end: Twip(120),
            },
            blocks: Vec::new(),
            margins: CellContentMargins::default(),
            vertical_alignment: CellVAlign::Top,
            vertical_merge: CellVerticalMerge::None,
            borders: CellBorders {
                start: Some(border([0, 0, 255, 255])),
                ..CellBorders::default()
            },
            border_reserve: crate::docs::layout::block::CellBorderReserve::default(),
            table_borders: CellBorders {
                start: Some(border([255, 0, 0, 255])),
                ..CellBorders::default()
            },
            shading: None,
        };
        let row = BlockFragment::TableRow {
            id: node(502),
            table: node(503),
            cells: vec![cell],
            height: Twip(600),
            can_split: false,
            header: false,
            merge_keep_next: false,
            clip: false,
        };
        let mut list = DisplayList::new();
        compose_fragment(&mut list, &row, Point::new(Twip(100), Twip(200)));

        let vertical_bands: Vec<_> = list
            .items
            .iter()
            .filter_map(|item| match item {
                PaintItem::Rect {
                    rect,
                    fill: Some(fill),
                    stroke: None,
                } if rect.size.width == Twip(20) => Some((rect.origin.x, *fill)),
                _ => None,
            })
            .collect();
        assert!(vertical_bands.contains(&(Twip(100), rgba([255, 0, 0, 255]))));
        assert!(vertical_bands.contains(&(Twip(220), rgba([0, 0, 255, 255]))));
    }

    #[test]
    fn a_shaded_cell_emits_a_fill_behind_its_content() {
        use crate::docs::layout::block::{
            CellBorders, CellContentMargins, CellFragment, CellVAlign, CellVerticalMerge,
        };
        let cell = CellFragment {
            rotation: None,
            id: node(1),
            grid_span: 1,
            x: Twip::ZERO,
            width: Twip(3000),
            cell_spacing: Default::default(),
            blocks: Vec::new(),
            margins: CellContentMargins::default(),
            vertical_alignment: CellVAlign::default(),
            vertical_merge: CellVerticalMerge::None,
            borders: CellBorders::default(),
            border_reserve: crate::docs::layout::block::CellBorderReserve::default(),
            table_borders: CellBorders::default(),
            shading: Some([200, 100, 50, 255]),
        };
        let row = BlockFragment::TableRow {
            id: node(2),
            table: node(3),
            cells: vec![cell],
            height: Twip(500),
            can_split: true,
            header: false,
            merge_keep_next: false,
            clip: false,
        };
        let mut list = DisplayList::new();
        compose_fragment(&mut list, &row, Point::new(Twip(100), Twip(200)));
        let first_fill = list.items.iter().find_map(|i| match i {
            PaintItem::Rect {
                rect,
                fill: Some(c),
                stroke: None,
            } => Some((*rect, *c)),
            _ => None,
        });
        let (rect, color) = first_fill.expect("the shaded cell emits a fill");
        assert_eq!(
            color,
            Color {
                r: 200,
                g: 100,
                b: 50,
                a: 255
            }
        );
        assert_eq!(rect.origin, Point::new(Twip(100), Twip(200)));
        assert_eq!(rect.size, Size::new(Twip(3000), Twip(500)));
    }

    #[test]
    fn a_vertical_merge_paints_one_box_and_skips_its_continuation() {
        use crate::docs::layout::block::{
            CellBorders, CellContentMargins, CellFragment, CellVAlign, CellVerticalMerge,
        };
        let cell = |id, vertical_merge, shading| CellFragment {
            rotation: None,
            id: node(id),
            grid_span: 1,
            x: Twip::ZERO,
            width: Twip(3000),
            cell_spacing: Default::default(),
            blocks: Vec::new(),
            margins: CellContentMargins::default(),
            vertical_alignment: CellVAlign::default(),
            vertical_merge,
            borders: CellBorders::default(),
            border_reserve: crate::docs::layout::block::CellBorderReserve::default(),
            table_borders: CellBorders::default(),
            shading,
        };
        let restart = BlockFragment::TableRow {
            id: node(10),
            table: node(20),
            cells: vec![cell(
                11,
                CellVerticalMerge::Restart { height: Twip(1000) },
                Some([200, 100, 50, 255]),
            )],
            height: Twip(500),
            can_split: true,
            header: false,
            merge_keep_next: true,
            clip: false,
        };
        let continuation = BlockFragment::TableRow {
            id: node(12),
            table: node(20),
            cells: vec![cell(
                13,
                CellVerticalMerge::Continue,
                Some([10, 20, 30, 255]),
            )],
            height: Twip(500),
            can_split: true,
            header: false,
            merge_keep_next: false,
            clip: false,
        };
        let mut list = DisplayList::new();
        compose_fragment(&mut list, &restart, Point::new(Twip(100), Twip(200)));
        compose_fragment(&mut list, &continuation, Point::new(Twip(100), Twip(700)));

        let fills: Vec<_> = list
            .items
            .iter()
            .filter_map(|item| match item {
                PaintItem::Rect {
                    rect,
                    fill: Some(fill),
                    ..
                } => Some((*rect, *fill)),
                _ => None,
            })
            .collect();
        assert_eq!(fills.len(), 1, "the continuation emits no duplicate box");
        assert_eq!(fills[0].0.size.height, Twip(1000));
        assert_eq!(
            fills[0].1,
            Color {
                r: 200,
                g: 100,
                b: 50,
                a: 255
            }
        );
    }

    #[test]
    fn an_inline_text_box_paints_its_fill_border_and_content() {
        use crate::docs::layout::text::{InlineTextBox, TextBoxContentLayout, TextBoxStroke};

        let inner = BlockFragment::Paragraph {
            id: node(2),
            lines: one_run_line(Twip(400), None),
            box_metrics: BoxMetrics::default(),
            break_control: crate::docs::layout::block::BreakControl::default(),
            decor: ParagraphDecor::default(),
        };
        let text_box = InlineTextBox {
            origin: Point::new(Twip(500), Twip(600)),
            size: Size::new(Twip(3000), Twip(1000)),
            blocks: vec![inner],
            border: Some(TextBoxStroke {
                color: [10, 20, 30, 255],
                width: Twip(30),
            }),
            fill: Some([200, 210, 220, 255]),
            content_layout: TextBoxContentLayout {
                origin: Point::new(Twip(72), Twip(72)),
                clip_horizontal: false,
                clip_vertical: false,
            },
        };
        let mut layout = one_run_line(Twip(0), None);
        layout.lines[0].runs.clear();
        layout.lines[0].text_boxes = vec![text_box];

        let origin = Point::new(Twip(100), Twip(200));
        let list = compose_paragraph(&layout, origin);

        let fill = list.items.iter().find_map(|i| match i {
            PaintItem::Rect {
                rect,
                fill: Some(c),
                stroke: None,
            } if *c
                == (Color {
                    r: 200,
                    g: 210,
                    b: 220,
                    a: 255,
                }) =>
            {
                Some(*rect)
            }
            _ => None,
        });
        let fill_rect = fill.expect("the box fill paints");
        assert_eq!(fill_rect.origin, Point::new(Twip(600), Twip(800)));
        assert_eq!(fill_rect.size, Size::new(Twip(3000), Twip(1000)));

        assert!(
            list.items.iter().any(|i| matches!(
                i,
                PaintItem::Rect {
                    stroke: Some(s),
                    fill: None,
                    ..
                } if s.color == (Color { r: 10, g: 20, b: 30, a: 255 })
                    && (s.width - 2.0).abs() < f32::EPSILON
            )),
            "the box border paints as a stroked rect"
        );

        let glyph_x = list.items.iter().find_map(|i| match i {
            PaintItem::Glyphs { run } => Some(run.origin.x.raw()),
            _ => None,
        });
        assert_eq!(
            glyph_x,
            Some(672),
            "the box content is inset from the box's left edge by the margin"
        );
    }

    #[test]
    fn a_text_box_clips_content_to_its_horizontal_bounds_as_a_backstop() {
        use crate::docs::layout::text::TextBoxContentLayout;

        let rect = Rect::new(
            Point::new(Twip(1000), Twip(2000)),
            Size::new(Twip(800), Twip(400)),
        );
        let anchor = anchor_at(
            AnchorContent::TextBox {
                blocks: Vec::new(),
                fill: None,
                border: None,
                content_layout: TextBoxContentLayout {
                    origin: Point::new(Twip(72), Twip(72)),
                    clip_horizontal: false,
                    clip_vertical: false,
                },
                backdrop: None,
                orientation: crate::docs::layout::page::TextOrientation::default(),
            },
            rect,
        );
        let mut list = DisplayList::new();
        compose_anchor(&mut list, &anchor);

        let clip = list
            .items
            .iter()
            .find_map(|item| match item {
                PaintItem::PushClip(clip) => Some(*clip),
                _ => None,
            })
            .expect("the text box clips its content as a backstop");
        assert_eq!(clip.origin.x, rect.origin.x);
        assert_eq!(clip.size.width, rect.size.width);
        assert_eq!(
            clip.origin.x.raw() + clip.size.width.raw(),
            1800,
            "the clip ends exactly at the box's right edge"
        );
        assert!(
            clip.size.height.raw() > rect.size.height.raw(),
            "vertical extent stays unclipped per the authored policy"
        );
        assert!(matches!(list.items.last(), Some(PaintItem::PopClip)));
    }

    fn anchor_at(content: AnchorContent, rect: Rect) -> PlacedAnchor {
        use crate::docs::layout::page::AnchorZ;
        PlacedAnchor {
            node: None,
            content,
            rect,
            behind_doc: false,
            z: AnchorZ {
                relative_height: 0,
                order: 0,
            },
            descr: None,
            transform: None,
            shadow: None,
        }
    }

    #[test]
    fn a_bordered_picture_composes_an_image_then_a_stroked_frame() {
        let rect = Rect::new(
            Point::new(Twip(100), Twip(200)),
            Size::new(Twip(500), Twip(400)),
        );
        let anchor = anchor_at(
            AnchorContent::Image {
                opacity: None,
                media: "word/media/image1.png".to_owned(),
                crop: None,
                border: Some(AnchorStroke {
                    color: [10, 20, 30, 255],
                    width: Twip(20),
                    dash: DashStyle::Solid,
                }),
            },
            rect,
        );
        let mut list = DisplayList::new();
        compose_anchor(&mut list, &anchor);

        assert!(
            matches!(&list.items[0], PaintItem::Image { rect: r, .. } if *r == rect),
            "the picture blits first"
        );
        assert!(
            matches!(
                &list.items[1],
                PaintItem::Shape {
                    geometry: ShapeGeometry::Rect { rect: r },
                    fill: None,
                    stroke: Some(s),
                    ..
                }
                    if *r == rect
                        && s.color == Color { r: 10, g: 20, b: 30, a: 255 }
                        && matches!(s.dash, DashStyle::Solid)
            ),
            "the frame paints as a stroked rect shape over the picture box"
        );
    }

    #[test]
    fn a_dashed_picture_frame_carries_its_dash_onto_the_stroked_shape() {
        let rect = Rect::new(
            Point::new(Twip(100), Twip(200)),
            Size::new(Twip(500), Twip(400)),
        );
        let frame = |dash| {
            let anchor = anchor_at(
                AnchorContent::Image {
                    opacity: None,
                    media: "word/media/image1.png".to_owned(),
                    crop: None,
                    border: Some(AnchorStroke {
                        color: [10, 20, 30, 255],
                        width: Twip(20),
                        dash,
                    }),
                },
                rect,
            );
            let mut list = DisplayList::new();
            compose_anchor(&mut list, &anchor);
            let PaintItem::Shape {
                stroke: Some(outline),
                ..
            } = &list.items[1]
            else {
                panic!("the frame paints as a stroked shape");
            };
            outline.dash
        };

        assert!(
            matches!(frame(DashStyle::Dash), DashStyle::Dash),
            "a dashed frame carries its dash onto the stroke"
        );
        assert!(
            matches!(frame(DashStyle::Solid), DashStyle::Solid),
            "a solid frame stays solid"
        );
    }

    #[test]
    fn an_inline_pictures_rotation_reaches_its_composed_blit() {
        use crate::docs::layout::text::{
            InlineImage, InlineTransform, Line, LineBreak, LineLayout,
        };
        let node = NodeId::from_parts(9, 1).unwrap();
        let upright = InlineImage {
            media: "m".to_owned(),
            origin: Point::new(Twip(10), Twip(20)),
            size: Size::new(Twip(100), Twip(60)),
            crop: None,
            opacity: None,
            transform: InlineTransform::default(),
        };
        let line = |image: InlineImage| LineLayout {
            lines: vec![Line {
                runs: Vec::new(),
                ascent: Twip(60),
                descent: Twip::ZERO,
                height: Twip(60),
                clip: false,
                range: ModelRange::new(ModelPos::new(node, 0), ModelPos::new(node, 0)),
                line_break: LineBreak::Wrap,
                page_break_after: false,
                bars: Vec::new(),
                images: vec![image],
                fields: Vec::new(),
                notes: Vec::new(),
                text_boxes: Vec::new(),
                rules: Vec::new(),
                tab_extents: Vec::new(),
                charts: Vec::new(),
            }],
        };
        let origin = Point::new(Twip(200), Twip(300));

        let list = compose_paragraph(&line(upright.clone()), origin);
        assert!(
            matches!(
                &list.items[0],
                PaintItem::Image {
                    transform: None,
                    ..
                }
            ),
            "an unrotated inline picture emits no transform"
        );

        let rotated = InlineImage {
            transform: InlineTransform {
                rotation: 30 * 60_000,
                flip_h: true,
                flip_v: false,
            },
            ..upright
        };
        let list = compose_paragraph(&line(rotated), origin);
        let PaintItem::Image {
            transform: Some(applied),
            rect,
            ..
        } = &list.items[0]
        else {
            panic!("a rotated inline picture must carry a transform onto its blit");
        };
        assert_eq!(
            applied.rotation,
            30 * 60_000,
            "the authored angle, verbatim"
        );
        assert!(applied.flip_h && !applied.flip_v, "and the authored flips");
        assert_eq!(
            applied.center,
            Point::new(
                Twip(rect.origin.x.raw() + rect.size.width.raw() / 2),
                Twip(rect.origin.y.raw() + rect.size.height.raw() / 2),
            ),
            "turned about the PLACED box's centre, in page space — a centre in \
             paragraph-relative coordinates would swing the picture off the page"
        );
    }

    #[test]
    fn a_floats_transform_rides_onto_its_composed_shape_and_image() {
        use crate::docs::layout::display::ShapeTransform;
        let rect = Rect::new(
            Point::new(Twip(0), Twip(0)),
            Size::new(Twip(100), Twip(100)),
        );
        let xform = ShapeTransform {
            rotation: 90 * 60_000,
            flip_h: false,
            flip_v: true,
            center: Point::new(Twip(50), Twip(50)),
        };

        let mut anchor = anchor_at(
            AnchorContent::Image {
                opacity: None,
                media: "m".to_owned(),
                crop: None,
                border: None,
            },
            rect,
        );
        anchor.transform = Some(xform);
        let mut list = DisplayList::new();
        compose_anchor(&mut list, &anchor);
        assert!(
            matches!(&list.items[0], PaintItem::Image { transform: Some(t), .. } if *t == xform),
            "the image blit carries the float transform"
        );

        let mut anchor = anchor_at(
            AnchorContent::Rectangle {
                fill: None,
                stroke: None,
            },
            rect,
        );
        anchor.transform = Some(xform);
        let mut list = DisplayList::new();
        compose_anchor(&mut list, &anchor);
        assert!(
            matches!(&list.items[0], PaintItem::Shape { transform: Some(t), .. } if *t == xform),
            "the shape carries the float transform"
        );
    }

    #[test]
    fn a_gradient_dashed_shape_composes_to_a_shape_paint_item() {
        use crate::docs::model::v1::{
            Fill as ModelFill, GradientKind as ModelGradientKind,
            GradientStop as ModelGradientStop, Rgba,
        };

        let rect = Rect::new(
            Point::new(Twip::ZERO, Twip::ZERO),
            Size::new(Twip(200), Twip(100)),
        );
        let anchor = anchor_at(
            AnchorContent::Rectangle {
                fill: Some(ModelFill::Gradient {
                    stops: vec![
                        ModelGradientStop {
                            position: 0,
                            color: Rgba {
                                r: 255,
                                g: 0,
                                b: 0,
                                a: 255,
                            },
                        },
                        ModelGradientStop {
                            position: 100_000,
                            color: Rgba {
                                r: 0,
                                g: 0,
                                b: 255,
                                a: 255,
                            },
                        },
                    ],
                    kind: ModelGradientKind::Linear { angle: 5_400_000 },
                }),
                stroke: Some(AnchorStroke {
                    color: [0, 0, 0, 255],
                    width: Twip(30),
                    dash: DashStyle::DashDot,
                }),
            },
            rect,
        );
        let mut list = DisplayList::new();
        compose_anchor(&mut list, &anchor);

        let PaintItem::Shape {
            geometry: ShapeGeometry::Rect { .. },
            fill: Some(Fill::Gradient(gradient)),
            stroke: Some(outline),
            ..
        } = &list.items[0]
        else {
            panic!("expected a gradient-filled shape, got {:?}", list.items[0]);
        };
        assert_eq!(gradient.stops.len(), 2);
        assert!(matches!(
            gradient.kind,
            GradientKind::Linear { angle_deg } if (angle_deg - 90.0).abs() < 0.01
        ));
        assert!(matches!(outline.dash, DashStyle::DashDot));
    }

    fn compose_decorated(text: &str, decoration: Decoration) -> (DisplayList, Point) {
        let shaper = ParleyShaper::new();
        let node = NodeId::from_parts(7, 1).unwrap();
        let layout = shaper.shape_paragraph(
            &[StyledRun {
                text: text.into(),
                requested_family: None,
                requested_family_kind: None,
                font: FontId(0),
                size: Twip::from_points(11),
                character_scale_percent: 100,
                bold: false,
                italic: false,
                letter_spacing: Twip::ZERO,
                color: [0, 0, 0, 255],
                decoration,
                highlight: None,
                shading: None,
                baseline_shift: Twip::ZERO,
            }],
            LineConstraints {
                max_width: Twip::from_points(500),
                ..LineConstraints::default()
            },
            ModelRange::new(ModelPos::new(node, 0), ModelPos::new(node, 0)),
        );
        let origin = Point::new(Twip::from_points(72), Twip::from_points(72));
        (compose_paragraph(&layout, origin), origin)
    }

    fn ellipses(list: &DisplayList) -> Vec<(Rect, bool, bool)> {
        list.items
            .iter()
            .filter_map(|item| match item {
                PaintItem::Ellipse { rect, fill, stroke } => {
                    Some((*rect, fill.is_some(), stroke.is_some()))
                }
                _ => None,
            })
            .collect()
    }

    fn first_baseline(list: &DisplayList) -> Twip {
        list.items
            .iter()
            .find_map(|item| match item {
                PaintItem::Glyphs { run } => Some(run.origin.y),
                _ => None,
            })
            .expect("the text composed to at least one glyph run")
    }

    #[test]
    fn a_dot_emphasis_mark_paints_once_per_non_blank_cluster_above_the_text() {
        let (list, _) = compose_decorated(
            "ab c",
            Decoration {
                emphasis: Some(crate::docs::model::v1::EmphasisMark::Dot),
                ..Decoration::default()
            },
        );
        let marks = ellipses(&list);
        assert_eq!(
            marks.len(),
            3,
            "one mark over each of a, b and c — the space carries none (got {marks:?})"
        );
        let baseline = first_baseline(&list);
        for (rect, filled, stroked) in &marks {
            assert!(*filled && !*stroked, "a `dot` mark is a filled circle");
            assert!(
                rect.bottom() < baseline,
                "the mark sits entirely above the baseline ({:?} vs {baseline:?})",
                rect.bottom()
            );
            assert!(rect.size.width > Twip::ZERO && rect.size.height > Twip::ZERO);
        }
        for pair in marks.windows(2) {
            assert!(
                pair[0].0.right() <= pair[1].0.origin.x,
                "marks advance with their clusters and do not overlap: {:?}",
                (pair[0].0, pair[1].0)
            );
        }
    }

    #[test]
    fn an_under_dot_emphasis_mark_paints_below_the_baseline_and_a_circle_is_hollow() {
        let (below, _) = compose_decorated(
            "ab",
            Decoration {
                emphasis: Some(crate::docs::model::v1::EmphasisMark::UnderDot),
                ..Decoration::default()
            },
        );
        let baseline = first_baseline(&below);
        let marks = ellipses(&below);
        assert_eq!(marks.len(), 2);
        for (rect, filled, _) in &marks {
            assert!(*filled);
            assert!(
                rect.origin.y > baseline,
                "`underDot` sits below the baseline ({:?} vs {baseline:?})",
                rect.origin.y
            );
        }

        let (hollow, _) = compose_decorated(
            "ab",
            Decoration {
                emphasis: Some(crate::docs::model::v1::EmphasisMark::Circle),
                ..Decoration::default()
            },
        );
        let marks = ellipses(&hollow);
        assert_eq!(marks.len(), 2);
        for (_, filled, stroked) in &marks {
            assert!(
                !*filled && *stroked,
                "a `circle` mark is an outline, not a filled dot"
            );
        }
    }

    #[test]
    fn an_explicit_emphasis_clear_and_an_unmarked_run_paint_no_marks() {
        for decoration in [
            Decoration::default(),
            Decoration {
                emphasis: Some(crate::docs::model::v1::EmphasisMark::None),
                ..Decoration::default()
            },
        ] {
            let (list, _) = compose_decorated("ab", decoration);
            assert!(
                ellipses(&list).is_empty(),
                "no emphasis mark is painted for {decoration:?}"
            );
        }
    }

    #[test]
    fn a_run_border_paints_a_four_sided_box_around_the_runs_glyph_box() {
        let edge = ResolvedEdge {
            color: [0x33, 0x55, 0xC4, 255],
            width: Twip(20),
            pattern: BorderPattern::Solid,
        };
        let (list, origin) = compose_decorated(
            "boxed",
            Decoration {
                border: Some(edge),
                ..Decoration::default()
            },
        );
        let rects: Vec<Rect> = list
            .items
            .iter()
            .filter_map(|item| match item {
                PaintItem::Rect { rect, fill, .. } if *fill == Some(rgba(edge.color)) => {
                    Some(*rect)
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            rects.len(),
            4,
            "a solid `w:bdr` paints one band per side (got {rects:?})"
        );
        let horizontal = rects.iter().filter(|r| r.size.height == edge.width).count();
        let vertical = rects.iter().filter(|r| r.size.width == edge.width).count();
        assert_eq!((horizontal, vertical), (2, 2), "{rects:?}");
        let left = rects.iter().map(|r| r.origin.x).min().unwrap();
        let right = rects.iter().map(Rect::right).max().unwrap();
        assert_eq!(left, origin.x, "the box hugs the run's leading edge");
        assert!(
            right > left,
            "the box spans the run's advance: {left:?}..{right:?}"
        );
        let baseline = first_baseline(&list);
        assert!(rects.iter().map(|r| r.origin.y).min().unwrap() < baseline);
        assert!(rects.iter().map(Rect::bottom).max().unwrap() > baseline);
    }

    #[test]
    fn a_nil_run_border_paints_nothing() {
        let (plain, _) = compose_decorated("boxed", Decoration::default());
        let plain_rects = plain
            .items
            .iter()
            .filter(|item| matches!(item, PaintItem::Rect { .. }))
            .count();
        assert_eq!(plain_rects, 0, "an unbordered run paints no border bands");
    }

    fn chart_run(x: i32) -> GlyphRun {
        GlyphRun {
            is_marker: false,
            is_leader: false,
            node: None,
            font: FontId(0),
            size: Twip(180),
            ascent: Twip(144),
            descent: Twip(36),
            character_scale_percent: 100,
            color: [0, 0, 0, 255],
            origin: Point::new(Twip(x), Twip(500)),
            bidi_level: 0,
            decoration: Decoration::default(),
            highlight: None,
            shading: None,
            glyphs: Vec::new(),
        }
    }

    #[test]
    fn a_rotated_chart_title_lowers_to_a_turned_layer_around_its_glyphs() {
        let mut list = DisplayList::new();
        compose_chart_primitive(
            &mut list,
            &ChartPrimitive::RotatedText {
                runs: vec![chart_run(100)],
                center: Point::new(Twip(300), Twip(400)),
                quarter_turns: -1,
            },
            Point::new(Twip(1_000), Twip(2_000)),
        );
        let [
            PaintItem::PushLayer {
                transform: Some(transform),
                blend: LayerBlend::Normal,
            },
            PaintItem::Glyphs { run },
            PaintItem::PopLayer,
        ] = list.items.as_slice()
        else {
            panic!("a layer bracket around the glyphs, got {:?}", list.items);
        };
        assert_eq!(
            transform.rotation,
            -90 * 60_000,
            "a quarter turn anticlockwise"
        );
        assert_eq!(transform.center, Point::new(Twip(1_300), Twip(2_400)));
        assert_eq!(run.origin, Point::new(Twip(1_100), Twip(2_500)));
    }

    #[test]
    fn a_dashed_chart_stroke_reaches_the_display_outline() {
        let mut list = DisplayList::new();
        compose_chart_primitive(
            &mut list,
            &ChartPrimitive::polyline(
                &[Point::new(Twip(0), Twip(0)), Point::new(Twip(100), Twip(0))],
                false,
                None,
                Some(ChartStroke {
                    color: [1, 2, 3, 255],
                    width: Twip(30),
                    dash: DashStyle::LargeDashDot,
                }),
            ),
            Point::new(Twip::ZERO, Twip::ZERO),
        );
        let [
            PaintItem::Shape {
                stroke: Some(outline),
                ..
            },
        ] = list.items.as_slice()
        else {
            panic!("one stroked shape, got {:?}", list.items);
        };
        assert_eq!(outline.dash, DashStyle::LargeDashDot);
    }
}
