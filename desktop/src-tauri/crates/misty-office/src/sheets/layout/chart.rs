use crate::sheets::model::{ChartGrouping, ChartKind, ChartView, Workbook};

use crate::sheets::layout::chart_data::{ref_strip, ref_text, strip_numbers};
use crate::sheets::layout::display::{Align, DisplayList, PaintItem, Point, Rect};

pub const PX: f64 = 15.0;

fn pt(px: f64) -> f32 {
    (px * 72.0 / 96.0) as f32
}

const CHART_BG: &str = "FFFFFF";
const CHART_BORDER: &str = "888888";
const CHART_FG: &str = "000000";
const CHART_MUTED: &str = "888888";
const CHART_AXIS: &str = "666666";

const ACCENT_SLOTS: [usize; 6] = [4, 5, 6, 7, 8, 9];

const ACCENT_VARIANTS: [f64; 5] = [-0.25, 0.40, -0.50, 0.60, 0.80];

#[must_use]
pub fn series_colors(workbook: &Workbook, n: usize) -> Vec<String> {
    (0..n).map(|i| series_color(workbook, i)).collect()
}

#[must_use]
pub fn series_color(workbook: &Workbook, i: usize) -> String {
    let slots = ACCENT_SLOTS.len();
    let accent = workbook.theme_slot(ACCENT_SLOTS[i % slots]);
    match (i / slots).checked_sub(1) {
        None => accent.to_owned(),
        Some(round) => vary(accent, ACCENT_VARIANTS[round % ACCENT_VARIANTS.len()]),
    }
}

fn vary(color: &str, amount: f64) -> String {
    let hex = color.strip_prefix('#').unwrap_or(color);
    if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return color.to_owned();
    }
    let mut out = String::with_capacity(6);
    for i in 0..3 {
        let Ok(channel) = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16) else {
            return color.to_owned();
        };
        let v = f64::from(channel);
        let moved = if amount >= 0.0 {
            v + (255.0 - v) * amount
        } else {
            v * (1.0 + amount)
        };
        out.push_str(&format!("{:02X}", moved.round().clamp(0.0, 255.0) as u8));
    }
    out
}

#[derive(Debug, Clone)]
pub struct ResolvedSeries {
    pub name: String,
    pub values: Vec<Option<f64>>,
    pub broken: bool,
    pub truncated: usize,
    pub kind: ChartKind,
    pub secondary_axis: bool,
    pub data_labels: bool,
    pub slot: usize,
}

#[must_use]
pub fn resolve(
    workbook: &Workbook,
    sheet_index: usize,
    chart: &ChartView,
) -> (Vec<String>, Vec<ResolvedSeries>) {
    let cats = chart
        .series
        .first()
        .and_then(|s| s.categories.as_deref())
        .map(|r| ref_text(workbook, sheet_index, r))
        .unwrap_or_default();
    let mut series: Vec<ResolvedSeries> = chart
        .series
        .iter()
        .map(|se| {
            let strip = ref_strip(workbook, sheet_index, &se.values);
            ResolvedSeries {
                name: se.name.clone(),
                values: strip
                    .map(|s| strip_numbers(workbook, s))
                    .unwrap_or_default(),
                broken: strip.is_none(),
                truncated: strip.map_or(0, |s| s.truncated),
                kind: match se.kind {
                    Some(k) if combinable(k) && combinable(chart.kind) => k,
                    _ => chart.kind,
                },
                secondary_axis: se.secondary_axis,
                data_labels: se.data_labels,
                slot: 0,
            }
        })
        .filter(|s| s.broken || s.values.iter().any(Option::is_some))
        .collect();
    for (i, s) in series.iter_mut().enumerate() {
        s.slot = i;
    }
    (cats, series)
}

fn combinable(kind: ChartKind) -> bool {
    matches!(
        kind,
        ChartKind::Bar | ChartKind::Column | ChartKind::Line | ChartKind::Area
    )
}

#[must_use]
pub fn value_extent(series: &[ResolvedSeries]) -> (f64, f64) {
    extent_of(&series.iter().collect::<Vec<_>>(), None)
}

const PERCENT_FULL: f64 = 100.0;

fn extent_of(series: &[&ResolvedSeries], grouping: Option<ChartGrouping>) -> (f64, f64) {
    let (mut lo, mut hi) = (0.0f64, 0.0f64);
    match grouping {
        Some(ChartGrouping::PercentStacked) => hi = PERCENT_FULL,
        Some(ChartGrouping::Stacked) => {
            let points = series.iter().map(|s| s.values.len()).max().unwrap_or(0);
            for i in 0..points {
                let (mut up, mut down) = (0.0f64, 0.0f64);
                for v in series.iter().filter_map(|s| s.values.get(i)).flatten() {
                    if *v >= 0.0 { up += *v } else { down += *v }
                }
                lo = lo.min(down);
                hi = hi.max(up);
            }
        }
        _ => {
            for s in series {
                for v in s.values.iter().flatten() {
                    lo = lo.min(*v);
                    hi = hi.max(*v);
                }
            }
        }
    }
    if lo == hi {
        hi = lo + 1.0;
    }
    (lo, hi)
}

fn grouping_for(kind: ChartKind, grouping: Option<ChartGrouping>) -> Option<ChartGrouping> {
    let g = grouping?;
    match kind {
        ChartKind::Bar | ChartKind::Column | ChartKind::Line | ChartKind::Area
            if g.is_stacked() =>
        {
            Some(g)
        }
        _ => None,
    }
}

#[derive(Debug, Clone, Copy)]
struct Plot {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

const MIN_PLOT: f64 = 20.0 * PX;

fn round(v: f64) -> i64 {
    if v.is_finite() { v.round() as i64 } else { 0 }
}

fn point(x: f64, y: f64) -> Point {
    Point {
        x: round(x),
        y: round(y),
    }
}

#[derive(Debug, Clone, Copy)]
struct Line {
    x: f64,
    y: f64,
    w: f64,
    size_px: f64,
    bold: bool,
}

fn line(x: f64, y: f64, w: f64, size_px: f64) -> Line {
    Line {
        x,
        y,
        w,
        size_px,
        bold: false,
    }
}

fn text_at(at: Line, content: String, align: Align, color: &str) -> PaintItem {
    PaintItem::Text {
        rect: Rect {
            x: round(at.x),
            y: round(at.y),
            w: round(at.w),
            h: round(at.size_px),
        },
        content,
        align,
        color: Some(color.to_owned()),
        bold: at.bold,
        italic: false,
        font_name: None,
        font_pt: Some(pt(at.size_px)),
    }
}

#[derive(Debug, Clone, Copy)]
struct LegendBox {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    rows: bool,
}

const LEGEND_PT: f64 = 10.0;

const BROKEN_SUFFIX: &str = " (#REF!)";

const TRUNCATED_SUFFIX: &str = " (truncated)";

fn legend_label(series: &ResolvedSeries, index: usize) -> String {
    let mut label = if series.name.is_empty() {
        format!("Series {}", index + 1)
    } else {
        series.name.clone()
    };
    if series.broken {
        label.push_str(BROKEN_SUFFIX);
    }
    if series.truncated > 0 {
        label.push_str(TRUNCATED_SUFFIX);
    }
    label
}

fn label_width(label: &str) -> f64 {
    f64::from(crate::fonts::advance_width(
        label,
        LEGEND_PT as f32,
        false,
        false,
        None,
    )) * PX
}

fn legend_box(side: &str, series: &[ResolvedSeries], w: f64, plot: &mut Plot) -> Option<LegendBox> {
    let widest = series
        .iter()
        .enumerate()
        .map(|(i, s)| label_width(&legend_label(s, i)))
        .fold(24.0 * PX, f64::max);

    if side == "r" || side == "l" || side == "tr" {
        let cap = (w / PX * 0.4).floor() * PX;
        let width = (widest + 22.0 * PX).min(cap);
        if plot.w - width < 40.0 * PX {
            return None;
        }
        plot.w -= width;
        let left = if side == "l" {
            plot.x
        } else {
            plot.x + plot.w + 6.0 * PX
        };
        if side == "l" {
            plot.x += width;
        }
        return Some(LegendBox {
            x: left,
            y: plot.y,
            w: width,
            h: plot.h,
            rows: true,
        });
    }

    let height = 14.0 * PX;
    if plot.h - height < 40.0 * PX {
        return None;
    }
    plot.h -= height;
    let top_edge = if side == "t" {
        plot.y
    } else {
        plot.y + plot.h + 2.0 * PX
    };
    if side == "t" {
        plot.y += height;
    }
    Some(LegendBox {
        x: plot.x,
        y: top_edge,
        w: plot.w,
        h: height,
        rows: false,
    })
}

fn draw_legend(
    list: &mut DisplayList,
    workbook: &Workbook,
    series: &[ResolvedSeries],
    at: LegendBox,
) {
    let palette = series_colors(workbook, series.len());
    let mut cursor_x = at.x;
    for (i, s) in series.iter().enumerate() {
        let label = legend_label(s, i);
        let cy = if at.rows {
            at.y + 8.0 * PX + (i as f64) * 14.0 * PX
        } else {
            at.y + at.h / 2.0
        };
        let cx = if at.rows { at.x } else { cursor_x };
        if at.rows && cy > at.y + at.h {
            return;
        }
        let swatch = 8.0 * PX;
        list.items.push(PaintItem::Polygon {
            points: vec![
                point(cx, cy - 4.0 * PX),
                point(cx + swatch, cy - 4.0 * PX),
                point(cx + swatch, cy + 4.0 * PX),
                point(cx, cy + 4.0 * PX),
            ],
            fill: palette
                .get(i)
                .cloned()
                .unwrap_or_else(|| CHART_MUTED.to_owned()),
        });
        let width = label_width(&label);
        let room = (at.x + at.w - (cx + 12.0 * PX)).max(1.0);
        list.items.push(text_at(
            line(
                cx + 12.0 * PX,
                cy - LEGEND_PT * PX / 2.0,
                width.max(1.0).min(room),
                LEGEND_PT * PX,
            ),
            label,
            Align::Left,
            CHART_FG,
        ));
        cursor_x = cx + 12.0 * PX + width + 10.0 * PX;
    }
}

pub fn push_chart(
    list: &mut DisplayList,
    workbook: &Workbook,
    sheet_index: usize,
    chart: &ChartView,
    frame: Rect,
) {
    if frame.w <= 0 || frame.h <= 0 {
        return;
    }
    let (x, y, w, h) = (
        frame.x as f64,
        frame.y as f64,
        frame.w as f64,
        frame.h as f64,
    );

    list.items.push(PaintItem::Polygon {
        points: vec![
            point(x, y),
            point(x + w, y),
            point(x + w, y + h),
            point(x, y + h),
        ],
        fill: CHART_BG.to_owned(),
    });
    let half = PX / 2.0;
    list.items.push(PaintItem::Polyline {
        points: vec![
            point(x + half, y + half),
            point(x + w - half, y + half),
            point(x + w - half, y + h - half),
            point(x + half, y + h - half),
            point(x + half, y + half),
        ],
        width: round(PX),
        color: CHART_BORDER.to_owned(),
    });

    let mut top = y + 6.0 * PX;
    if !chart.title.is_empty() {
        list.items.push(text_at(
            Line {
                bold: true,
                ..line(x, top, w, 12.0 * PX)
            },
            chart.title.clone(),
            Align::Center,
            CHART_FG,
        ));
        top += 18.0 * PX;
    }

    let (cats, series) = resolve(workbook, sheet_index, chart);
    if series.is_empty() || series.iter().all(|s| s.broken) {
        let note = if series.is_empty() {
            "no data"
        } else {
            "series reference broken (#REF!)"
        };
        list.items.push(text_at(
            line(x + 8.0 * PX, top, w - 8.0 * PX, 11.0 * PX),
            note.to_owned(),
            Align::Left,
            CHART_MUTED,
        ));
        return;
    }

    let mut plot = Plot {
        x: x + 34.0 * PX,
        y: top,
        w: w - 44.0 * PX,
        h: y + h - top - 18.0 * PX,
    };
    let legend = chart
        .legend
        .as_deref()
        .and_then(|side| legend_box(side, &series, w, &mut plot));
    if plot.w < MIN_PLOT || plot.h < MIN_PLOT {
        return;
    }
    if let Some(at) = legend {
        draw_legend(list, workbook, &series, at);
    }
    if !chart.x_title.is_empty() {
        list.items.push(text_at(
            line(plot.x, y + h - 11.0 * PX - 5.0 * PX, plot.w, 10.0 * PX),
            chart.x_title.clone(),
            Align::Center,
            CHART_MUTED,
        ));
        plot.h -= 11.0 * PX;
    }
    if !chart.y_title.is_empty() {
        plot.x += 10.0 * PX;
        plot.w -= 10.0 * PX;
    }
    if plot.w < MIN_PLOT || plot.h < MIN_PLOT {
        return;
    }

    match chart.kind {
        ChartKind::Pie | ChartKind::Doughnut => push_pie(list, workbook, chart, &series, plot),
        ChartKind::Line
        | ChartKind::Area
        | ChartKind::Scatter
        | ChartKind::Bar
        | ChartKind::Column => {
            push_xy(list, workbook, chart, &cats, &series, plot);
        }
        ChartKind::Unsupported => {
            list.items.push(text_at(
                line(plot.x, plot.y, plot.w, 11.0 * PX),
                "unsupported chart not drawn".to_owned(),
                Align::Left,
                CHART_MUTED,
            ));
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Scaled<'a> {
    series: &'a ResolvedSeries,
    lo: f64,
    hi: f64,
    zero_y: f64,
}

impl Scaled<'_> {
    fn y(&self, plot: Plot, v: f64) -> f64 {
        plot.y + plot.h * ((self.hi - v) / (self.hi - self.lo))
    }
}

pub const MAX_LABEL_POINTS: usize = 200;

fn push_xy(
    list: &mut DisplayList,
    workbook: &Workbook,
    chart: &ChartView,
    cats: &[String],
    series: &[ResolvedSeries],
    plot: Plot,
) {
    let primary: Vec<&ResolvedSeries> = series.iter().filter(|s| !s.secondary_axis).collect();
    let secondary: Vec<&ResolvedSeries> = series.iter().filter(|s| s.secondary_axis).collect();
    let (primary, secondary) = if primary.is_empty() {
        (secondary, Vec::new())
    } else {
        (primary, secondary)
    };

    let grouping = grouping_for(chart.kind, chart.grouping);
    let (lo, hi) = extent_of(&primary, grouping);
    let zero_y = push_axes(list, plot, lo, hi);
    let mut scaled: Vec<Scaled> = primary
        .iter()
        .map(|s| Scaled {
            series: s,
            lo,
            hi,
            zero_y,
        })
        .collect();
    if !secondary.is_empty() {
        let (lo2, hi2) = extent_of(&secondary, grouping);
        let zero2 = push_secondary_axis(list, plot, lo2, hi2);
        scaled.extend(secondary.iter().map(|s| Scaled {
            series: s,
            lo: lo2,
            hi: hi2,
            zero_y: zero2,
        }));
    }
    scaled.sort_by_key(|s| s.series.slot);

    let points = series.iter().map(|s| s.values.len()).max().unwrap_or(0);
    let bars: Vec<Scaled> = scaled
        .iter()
        .filter(|s| matches!(s.series.kind, ChartKind::Bar | ChartKind::Column))
        .copied()
        .collect();
    let lines: Vec<Scaled> = scaled
        .iter()
        .filter(|s| !matches!(s.series.kind, ChartKind::Bar | ChartKind::Column))
        .copied()
        .collect();

    if !bars.is_empty() {
        push_bars(list, workbook, &bars, plot, grouping, points, series.len());
    }
    if !lines.is_empty() {
        push_line(list, workbook, &lines, plot, points, series.len());
    }
    push_category_labels(list, chart.kind, cats, plot, points);
}

fn push_secondary_axis(list: &mut DisplayList, plot: Plot, lo: f64, hi: f64) -> f64 {
    list.items.push(PaintItem::Polyline {
        points: vec![
            point(plot.x + plot.w, plot.y),
            point(plot.x + plot.w, plot.y + plot.h),
        ],
        width: round(PX),
        color: CHART_AXIS.to_owned(),
    });
    let label_w = 34.0 * PX;
    for (value, cy) in [(hi, plot.y + 4.0 * PX), (lo, plot.y + plot.h - 4.0 * PX)] {
        list.items.push(text_at(
            line(plot.x + plot.w + 3.0 * PX, cy - 4.5 * PX, label_w, 9.0 * PX),
            axis_label(value),
            Align::Left,
            CHART_MUTED,
        ));
    }
    plot.y + plot.h * (hi / (hi - lo))
}

fn push_label(list: &mut DisplayList, x: f64, y: f64, value: f64) {
    let width = 40.0 * PX;
    list.items.push(text_at(
        line(x - width / 2.0, y - 11.0 * PX, width, 9.0 * PX),
        axis_label(value),
        Align::Center,
        CHART_FG,
    ));
}

fn push_axes(list: &mut DisplayList, plot: Plot, lo: f64, hi: f64) -> f64 {
    let zero_y = plot.y + plot.h * (hi / (hi - lo));
    list.items.push(PaintItem::Polyline {
        points: vec![point(plot.x, plot.y), point(plot.x, plot.y + plot.h)],
        width: round(PX),
        color: CHART_AXIS.to_owned(),
    });
    list.items.push(PaintItem::Polyline {
        points: vec![point(plot.x, zero_y), point(plot.x + plot.w, zero_y)],
        width: round(PX),
        color: CHART_AXIS.to_owned(),
    });
    let label_w = 34.0 * PX;
    for (value, cy) in [(hi, plot.y + 4.0 * PX), (lo, plot.y + plot.h - 4.0 * PX)] {
        list.items.push(text_at(
            line(
                plot.x - 3.0 * PX - label_w,
                cy - 4.5 * PX,
                label_w,
                9.0 * PX,
            ),
            axis_label(value),
            Align::Right,
            CHART_MUTED,
        ));
    }
    zero_y
}

fn axis_label(v: f64) -> String {
    let rounded = (v * 100.0).round() / 100.0;
    let mut s = format!("{rounded}");
    if s.ends_with(".0") {
        s.truncate(s.len() - 2);
    }
    s
}

pub const MAX_BAR_POLYGONS: usize = 2048;

fn bar_groups(plot_w: f64, series: usize, points: usize) -> usize {
    let series = series.max(1);
    let resolvable = plot_w * 0.7 / (2.0 * series as f64 * PX);
    let resolvable = if resolvable.is_finite() && resolvable >= 1.0 {
        resolvable.floor() as usize
    } else {
        1
    };
    points.min(resolvable).min(MAX_BAR_POLYGONS / series).max(1)
}

fn bucket(g: usize, groups: usize, points: usize) -> (usize, usize) {
    (g * points / groups, (g + 1) * points / groups)
}

fn push_bars(
    list: &mut DisplayList,
    workbook: &Workbook,
    series: &[Scaled],
    plot: Plot,
    grouping: Option<ChartGrouping>,
    points: usize,
    plot_series: usize,
) {
    let stacked = grouping.is_some_and(ChartGrouping::is_stacked);
    let percent = grouping == Some(ChartGrouping::PercentStacked);
    if points == 0 {
        return;
    }
    let label = series.iter().any(|s| s.series.data_labels) && points <= MAX_LABEL_POINTS;
    let groups = bar_groups(plot.w, plot_series, points);
    let group_w = plot.w / groups as f64;
    let lanes = if stacked { 1 } else { series.len() };
    let bar_w = (group_w * 0.7 / lanes as f64).max(PX);
    for g in 0..groups {
        let (from, to) = bucket(g, groups, points);
        let (mut up_lo, mut up_hi, mut down_lo, mut down_hi) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
        let total: f64 = if percent {
            series
                .iter()
                .filter_map(|s| bucket_span(s.series, from, to))
                .map(|(min, max)| (min.abs()).max(max.abs()))
                .sum()
        } else {
            0.0
        };
        for (si, s) in series.iter().enumerate() {
            let Some((min, max)) = bucket_span(s.series, from, to) else {
                continue;
            };
            let (min, max) = if percent {
                if total <= 0.0 {
                    continue;
                }
                (min / total * PERCENT_FULL, max / total * PERCENT_FULL)
            } else {
                (min, max)
            };
            let (base_lo, base_hi) = if !stacked {
                (0.0, 0.0)
            } else if max >= 0.0 {
                (up_lo, up_hi)
            } else {
                (down_lo, down_hi)
            };
            let (from_v, to_v) = if stacked {
                let edges = [base_lo, base_hi, base_lo + min, base_hi + max];
                (
                    edges.iter().copied().fold(f64::INFINITY, f64::min),
                    edges.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                )
            } else {
                (min, max)
            };
            if stacked {
                if max >= 0.0 {
                    up_lo = base_lo + min;
                    up_hi = base_hi + max;
                } else {
                    down_lo = base_lo + min;
                    down_hi = base_hi + max;
                }
            }
            let lane = if stacked { 0 } else { si };
            let bx = plot.x + g as f64 * group_w + group_w * 0.15 + lane as f64 * bar_w;
            let edges = [s.y(plot, from_v), s.y(plot, to_v), s.zero_y];
            let (y0, y1) = if stacked {
                let a = edges[0].min(edges[1]);
                let b = edges[0].max(edges[1]);
                (a, b)
            } else {
                (
                    edges[0].min(edges[1]).min(s.zero_y),
                    edges[0].max(edges[1]).max(s.zero_y),
                )
            };
            let bh = {
                let d = y1 - y0;
                if d == 0.0 { PX } else { d }
            };
            let bw = bar_w - PX;
            list.items.push(PaintItem::Polygon {
                points: vec![
                    point(bx, y0),
                    point(bx + bw, y0),
                    point(bx + bw, y0 + bh),
                    point(bx, y0 + bh),
                ],
                fill: series_color(workbook, s.series.slot),
            });
            if label && s.series.data_labels {
                push_label(list, bx + bw / 2.0, y0, max);
            }
        }
    }
}

fn bucket_span(series: &ResolvedSeries, from: usize, to: usize) -> Option<(f64, f64)> {
    let end = to.min(series.values.len());
    let mut span: Option<(f64, f64)> = None;
    for v in series.values[from.min(end)..end].iter().flatten() {
        span = Some(match span {
            None => (*v, *v),
            Some((min, max)) => (min.min(*v), max.max(*v)),
        });
    }
    span
}

pub const MAX_LINE_POINTS: usize = 4096;

pub const MAX_SCATTER_MARKERS: usize = 4096;

pub const MAX_PIE_WEDGES: usize = 1024;

const MARKER_PX: f64 = 4.0;

fn push_line(
    list: &mut DisplayList,
    workbook: &Workbook,
    series: &[Scaled],
    plot: Plot,
    points: usize,
    plot_series: usize,
) {
    let step = if points > 1 {
        plot.w / (points - 1) as f64
    } else {
        0.0
    };
    let label = series.iter().any(|s| s.series.data_labels) && points <= MAX_LABEL_POINTS;
    for s in series {
        let frame = Frame {
            plot,
            step,
            lo: s.lo,
            hi: s.hi,
            series: plot_series.max(1),
        };
        let color = series_color(workbook, s.series.slot);
        if s.series.kind == ChartKind::Scatter {
            push_markers(list, s.series, &color, frame);
        } else {
            push_polyline(list, s.series, &color, frame);
        }
        if label && s.series.data_labels {
            for (i, v) in s.series.values.iter().enumerate() {
                if let Some(v) = v {
                    push_label(list, frame.x(i), frame.y(*v), *v);
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Frame {
    plot: Plot,
    step: f64,
    lo: f64,
    hi: f64,
    series: usize,
}

impl Frame {
    fn y(&self, v: f64) -> f64 {
        self.plot.y + self.plot.h * ((self.hi - v) / (self.hi - self.lo))
    }

    fn x(&self, i: usize) -> f64 {
        self.plot.x + i as f64 * self.step
    }
}

#[derive(Debug, Clone, Copy)]
struct Column {
    at: i64,
    top: (usize, f64),
    bottom: (usize, f64),
}

fn push_polyline(list: &mut DisplayList, series: &ResolvedSeries, color: &str, frame: Frame) {
    let allowance = (MAX_LINE_POINTS / frame.series / 2).max(1);
    let pitch = (frame.plot.w / allowance as f64).max(PX);
    let mut run: Vec<Point> = Vec::new();
    let mut open: Option<Column> = None;
    for (i, v) in series.values.iter().enumerate() {
        let Some(v) = v else {
            flush_column(&mut run, open.take(), frame);
            flush_run(list, &mut run, color);
            continue;
        };
        let y = frame.y(*v);
        let at = ((i as f64 * frame.step / pitch) as i64).min(allowance as i64 - 1);
        match &mut open {
            Some(c) if c.at == at => {
                if y < c.top.1 {
                    c.top = (i, y);
                }
                if y > c.bottom.1 {
                    c.bottom = (i, y);
                }
            }
            _ => {
                flush_column(&mut run, open.take(), frame);
                open = Some(Column {
                    at,
                    top: (i, y),
                    bottom: (i, y),
                });
            }
        }
    }
    flush_column(&mut run, open.take(), frame);
    flush_run(list, &mut run, color);
}

fn flush_column(run: &mut Vec<Point>, column: Option<Column>, frame: Frame) {
    let Some(c) = column else {
        return;
    };
    let at = |(i, y): (usize, f64)| point(frame.x(i), y);
    if c.top.0 == c.bottom.0 {
        run.push(at(c.top));
        return;
    }
    let (first, second) = if c.top.0 < c.bottom.0 {
        (c.top, c.bottom)
    } else {
        (c.bottom, c.top)
    };
    run.push(at(first));
    run.push(at(second));
}

fn push_markers(list: &mut DisplayList, series: &ResolvedSeries, color: &str, frame: Frame) {
    let plot = frame.plot;
    let area = (plot.w / PX) * (plot.h / PX);
    let allowance = (MAX_SCATTER_MARKERS / frame.series).max(1);
    let ceiling = (area / allowance as f64).sqrt().ceil();
    let mut pitch = MARKER_PX.max(if ceiling.is_finite() {
        ceiling
    } else {
        MARKER_PX
    }) * PX;
    let cells = |extent: f64, pitch: f64| ((extent / pitch).ceil() as usize).max(1);
    let (mut nx, mut ny) = (cells(plot.w, pitch), cells(plot.h, pitch));
    while nx.saturating_mul(ny) > allowance && (nx > 1 || ny > 1) {
        pitch *= 2.0;
        nx = cells(plot.w, pitch);
        ny = cells(plot.h, pitch);
    }
    let mut drawn = vec![false; nx.saturating_mul(ny)];
    for v in series.values.iter().enumerate() {
        let (i, Some(v)) = v else {
            continue;
        };
        let px = frame.x(i);
        let py = frame.y(*v);
        let cx = (((px - plot.x) / pitch) as usize).min(nx - 1);
        let cy = (((py - plot.y) / pitch) as usize).min(ny - 1);
        let cell = cy * nx + cx;
        if drawn[cell] {
            continue;
        }
        drawn[cell] = true;
        let half = MARKER_PX / 2.0 * PX;
        list.items.push(PaintItem::Polygon {
            points: vec![
                point(px - half, py - half),
                point(px + half, py - half),
                point(px + half, py + half),
                point(px - half, py + half),
            ],
            fill: color.to_owned(),
        });
    }
}

fn flush_run(list: &mut DisplayList, run: &mut Vec<Point>, color: &str) {
    if run.len() >= 2 {
        list.items.push(PaintItem::Polyline {
            points: core::mem::take(run),
            width: round(1.8 * PX),
            color: color.to_owned(),
        });
    } else {
        run.clear();
    }
}

fn push_pie(
    list: &mut DisplayList,
    workbook: &Workbook,
    chart: &ChartView,
    series: &[ResolvedSeries],
    plot: Plot,
) {
    let values: Vec<f64> = series[0]
        .values
        .iter()
        .flatten()
        .copied()
        .filter(|v| *v > 0.0)
        .collect();
    let total: f64 = values.iter().sum();
    if total <= 0.0 {
        return;
    }
    let cx = plot.x + plot.w / 2.0;
    let cy = plot.y + plot.h / 2.0;
    let r = (plot.w.min(plot.h) / 2.0 - 4.0 * PX).max(6.0 * PX);
    let inner = if chart.kind == ChartKind::Doughnut {
        r * 0.55
    } else {
        0.0
    };
    let least = min_sweep(r);
    let mut from = 0.0f64;
    let (mut held, mut lead, mut lead_v) = (0.0f64, 0usize, f64::NEG_INFINITY);
    let mut last: Option<usize> = None;
    for (i, v) in values.iter().enumerate() {
        held += v;
        if *v > lead_v {
            (lead, lead_v) = (i, *v);
        }
        let sweep = held / total * 360.0;
        if sweep < least {
            continue;
        }
        last = Some(list.items.len());
        list.items.push(PaintItem::Wedge {
            center: point(cx, cy),
            radius: round(r),
            inner_radius: round(inner),
            from,
            sweep,
            fill: series_color(workbook, lead),
        });
        from += sweep;
        (held, lead, lead_v) = (0.0, i + 1, f64::NEG_INFINITY);
    }
    if held > 0.0 {
        match last.and_then(|at| list.items.get_mut(at)) {
            Some(PaintItem::Wedge {
                from: at, sweep, ..
            }) => *sweep = 360.0 - *at,
            _ => list.items.push(PaintItem::Wedge {
                center: point(cx, cy),
                radius: round(r),
                inner_radius: round(inner),
                from: 0.0,
                sweep: 360.0,
                fill: series_color(workbook, lead),
            }),
        }
    }
}

fn min_sweep(r: f64) -> f64 {
    let circumference = 2.0 * core::f64::consts::PI * r;
    let by_pixel = if circumference > 0.0 {
        360.0 * (2.0 * PX) / circumference
    } else {
        360.0
    };
    by_pixel.max(360.0 / MAX_PIE_WEDGES as f64)
}

fn push_category_labels(
    list: &mut DisplayList,
    kind: ChartKind,
    cats: &[String],
    plot: Plot,
    points: usize,
) {
    if cats.is_empty() || kind == ChartKind::Scatter || points == 0 {
        return;
    }
    let every = (((points as f64 * 34.0 * PX) / plot.w).ceil() as usize).max(1);
    let mut i = 0;
    while i < points {
        let Some(label) = cats.get(i).filter(|l| !l.is_empty()) else {
            i += every;
            continue;
        };
        let px = if points > 1 && kind != ChartKind::Column && kind != ChartKind::Bar {
            plot.x + (i as f64 * plot.w) / (points - 1) as f64
        } else {
            plot.x + (i as f64 + 0.5) * (plot.w / points as f64)
        };
        let shown = if label.chars().count() > 10 {
            let mut t: String = label.chars().take(9).collect();
            t.push('…');
            t
        } else {
            label.clone()
        };
        let box_w = (plot.w / points as f64).max(34.0 * PX);
        list.items.push(text_at(
            line(
                px - box_w / 2.0,
                plot.y + plot.h + 3.0 * PX,
                box_w,
                9.0 * PX,
            ),
            shown,
            Align::Center,
            CHART_MUTED,
        ));
        i += every;
    }
}
