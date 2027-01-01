// SPDX-License-Identifier: Apache-2.0

use crate::docs::model::v1::{
    Axis, AxisKind, AxisOrientation, AxisPosition, BarDirection, BarGrouping, Chart, ChartGroup,
    ChartGroupKind, ChartValue, Color, DataLabelPosition, DataRange, DisplayBlanks, Grouping,
    LegendPosition, ScatterStyle, Series, TickLabelPosition, TickMark,
};
use crate::docs::model::v1::{CHART_FONT_SIZE_RANGE, ChartFont, ChartLine, DashStyle};

mod analysis;
#[cfg(test)]
mod tests;

use crate::docs::layout::chart_number_format::{format_chart_number, is_general};

use crate::docs::layout::arc::{FULL_TURN, sector};
use crate::docs::layout::text::{ChartPrimitive, ChartStroke, GlyphRun};
use crate::docs::layout::units::{Point, Rect, Size, Twip};

const PADDING: Twip = Twip(120);

const BAND_GAP: Twip = Twip(60);

const HAIRLINE: Twip = Twip(10);

const SERIES_LINE_WIDTH: Twip = Twip(30);

const MARKER_SIZE: Twip = Twip(100);

const TICK_LENGTH: Twip = Twip(60);

const LABEL_GAP: Twip = Twip(40);

const LEGEND_KEY: Twip = Twip(140);

const LEGEND_GAP: Twip = Twip(80);

const TARGET_INTERVALS: f64 = 5.0;

const SMOOTH_SAMPLES: usize = 10;

pub const TITLE_TEXT_SIZE: u32 = 1_400;

pub const LABEL_TEXT_SIZE: u32 = 900;

pub const AXIS_TITLE_TEXT_SIZE: u32 = 1_000;

const BACKGROUND: [u8; 4] = [255, 255, 255, 255];

const FURNITURE: [u8; 4] = [191, 191, 191, 255];

const AXIS_LINE: [u8; 4] = [137, 137, 137, 255];

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ChartLabel {
    pub runs: Vec<GlyphRun>,
    pub width: Twip,
    pub ascent: Twip,
    pub descent: Twip,
}

impl ChartLabel {
    #[must_use]
    pub fn height(&self) -> Twip {
        self.ascent + self.descent
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ChartTextStyle {
    pub size: u32,
    pub bold: bool,
    pub italic: bool,
    pub typeface: Option<String>,
    pub color: [u8; 4],
}

pub type LabelShaper<'a> = dyn FnMut(&str, &ChartTextStyle) -> Option<ChartLabel> + 'a;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ChartStyle {
    pub accents: [[u8; 4]; 6],
    pub text: [u8; 4],
}

impl Default for ChartStyle {
    fn default() -> Self {
        Self {
            accents: [
                [0x44, 0x72, 0xC4, 0xFF],
                [0xED, 0x7D, 0x31, 0xFF],
                [0xA5, 0xA5, 0xA5, 0xFF],
                [0xFF, 0xC0, 0x00, 0xFF],
                [0x5B, 0x9B, 0xD5, 0xFF],
                [0x70, 0xAD, 0x47, 0xFF],
            ],
            text: [0x59, 0x59, 0x59, 0xFF],
        }
    }
}

#[must_use]
pub fn resolve_literal_color(color: Color) -> [u8; 4] {
    match color {
        Color::Rgb(rgb) => [rgb.r, rgb.g, rgb.b, 255],
        Color::Auto | Color::Theme(_) => [0, 0, 0, 255],
    }
}

struct Paint<'a> {
    style: &'a ChartStyle,
    palette: &'a [[u8; 4]],
    colors: &'a dyn Fn(Color) -> [u8; 4],
    chart_font: Option<&'a ChartFont>,
    data_text: ChartTextStyle,
}

impl Paint<'_> {
    fn text(&self, font: Option<&ChartFont>, default_size: u32) -> ChartTextStyle {
        resolve_text(font, self.chart_font, default_size, self.style, self.colors)
    }

    fn series(&self, series: &Series, index: usize) -> [u8; 4] {
        series.fill.map_or_else(
            || self.palette[index % self.palette.len().max(1)],
            self.colors,
        )
    }

    fn point(&self, index: usize) -> [u8; 4] {
        self.style.accents[index % self.style.accents.len()]
    }

    fn line(&self, series: &Series, index: usize) -> [u8; 4] {
        series
            .line
            .and_then(|line| line.color)
            .map_or_else(|| self.series(series, index), self.colors)
    }
}

fn resolve_text(
    font: Option<&ChartFont>,
    chart_font: Option<&ChartFont>,
    default_size: u32,
    style: &ChartStyle,
    colors: &dyn Fn(Color) -> [u8; 4],
) -> ChartTextStyle {
    let resolved = match font {
        Some(font) => font.over(chart_font),
        None => chart_font.cloned().unwrap_or_default(),
    };
    ChartTextStyle {
        size: resolved
            .size
            .filter(|size| CHART_FONT_SIZE_RANGE.contains(size))
            .unwrap_or(default_size),
        bold: resolved.bold.unwrap_or(false),
        italic: resolved.italic.unwrap_or(false),
        typeface: resolved.typeface,
        color: resolved.color.map_or(style.text, colors),
    }
}

#[must_use]
pub fn is_drawable(kind: ChartGroupKind) -> bool {
    match kind {
        ChartGroupKind::Bar { .. }
        | ChartGroupKind::Line { .. }
        | ChartGroupKind::Area { .. }
        | ChartGroupKind::Scatter { .. }
        | ChartGroupKind::Pie { .. }
        | ChartGroupKind::Doughnut { .. } => true,
    }
}

fn colors_by_point(kind: ChartGroupKind) -> bool {
    matches!(
        kind,
        ChartGroupKind::Pie { .. } | ChartGroupKind::Doughnut { .. }
    )
}

#[must_use]
pub fn has_drawable_content(chart: &Chart) -> bool {
    chart
        .plot_area
        .groups
        .iter()
        .any(|group| is_drawable(group.kind) && !group.series.is_empty())
}

#[must_use]
pub fn compose_chart(
    chart: &Chart,
    size: Size,
    style: &ChartStyle,
    colors: &dyn Fn(Color) -> [u8; 4],
    shape: &mut LabelShaper<'_>,
) -> Vec<ChartPrimitive> {
    if size.width.raw() <= 0 || size.height.raw() <= 0 || !has_drawable_content(chart) {
        return Vec::new();
    }

    let mut out = Vec::new();
    let full = Rect::new(Point::new(Twip::ZERO, Twip::ZERO), size);
    out.push(ChartPrimitive::Rect {
        rect: full,
        fill: Some(BACKGROUND),
        stroke: Some(ChartStroke::solid(FURNITURE, HAIRLINE)),
    });

    let mut area = inset(full, PADDING);
    if area.size.width.raw() <= 0 || area.size.height.raw() <= 0 {
        return out;
    }

    let accents = series_colors(chart, style);
    let chart_font = chart.font.as_ref();
    let paint = Paint {
        style,
        palette: &accents,
        colors,
        chart_font,
        data_text: resolve_text(None, chart_font, LABEL_TEXT_SIZE, style, colors),
    };

    area = place_title(chart, area, &paint, shape, &mut out);
    area = place_legend(chart, area, &paint, shape, &mut out);

    let plot = reserve_axis_gutters(chart, area, &paint, shape);
    if plot.size.width.raw() <= 0 || plot.size.height.raw() <= 0 {
        return out;
    }

    let categories = category_count(chart);
    let mut color = 0usize;
    draw_gridlines(chart, plot, categories, &mut out);
    for group in &chart.plot_area.groups {
        let count = group.series.len();
        if is_drawable(group.kind) {
            let geometry = GroupGeometry {
                plot,
                categories,
                scale: group_scale(chart, group),
                first_color: color,
            };
            draw_group(group, &geometry, &paint, shape, &mut out);
            analysis::draw_series_analysis(group, &geometry, &paint, shape, &mut out);
        }
        color += count;
    }
    draw_axes(chart, plot, area, categories, &paint, shape, &mut out);
    out
}

struct GroupGeometry {
    plot: Rect,
    categories: usize,
    scale: Scale,
    first_color: usize,
}

#[derive(Clone, Copy, Debug)]
struct Scale {
    min: f64,
    max: f64,
    step: f64,
    reversed: bool,
}

impl Scale {
    fn fraction(self, value: f64) -> f64 {
        let span = self.max - self.min;
        if span.abs() < f64::EPSILON {
            return 0.0;
        }
        let raw = (value - self.min) / span;
        if self.reversed { 1.0 - raw } else { raw }
    }

    fn ticks(self) -> Vec<f64> {
        let mut ticks = Vec::new();
        if self.step <= 0.0 || !self.step.is_finite() {
            return ticks;
        }
        let count = ((self.max - self.min) / self.step).round() as i64;
        if count <= 0 {
            return ticks;
        }
        for i in 0..=count.min(64) {
            ticks.push(self.min + self.step * i as f64);
        }
        ticks
    }
}

fn inset(rect: Rect, by: Twip) -> Rect {
    Rect::new(
        Point::new(rect.origin.x + by, rect.origin.y + by),
        Size::new(
            Twip((rect.size.width.raw() - 2 * by.raw()).max(0)),
            Twip((rect.size.height.raw() - 2 * by.raw()).max(0)),
        ),
    )
}

fn place_label(label: &ChartLabel, left: Twip, baseline: Twip, out: &mut Vec<ChartPrimitive>) {
    for run in &label.runs {
        let mut placed = run.clone();
        placed.origin = Point::new(left + run.origin.x, baseline + run.origin.y);
        out.push(ChartPrimitive::Text { run: placed });
    }
}

fn place_title(
    chart: &Chart,
    area: Rect,
    paint: &Paint<'_>,
    shape: &mut LabelShaper<'_>,
    out: &mut Vec<ChartPrimitive>,
) -> Rect {
    if chart.auto_title_deleted {
        return area;
    }
    let Some(title) = chart.title.as_ref() else {
        return area;
    };
    if title.overlay {
        return area;
    }
    let Some(text) = title.text.as_ref().map(|text| text.text.as_str()) else {
        return area;
    };
    let Some(label) = shape_colored(
        text,
        &paint.text(title.font.as_ref(), TITLE_TEXT_SIZE),
        shape,
    ) else {
        return area;
    };
    let left = Twip(area.origin.x.raw() + ((area.size.width.raw() - label.width.raw()) / 2).max(0));
    place_label(&label, left, area.origin.y + label.ascent, out);
    let used = label.height() + BAND_GAP;
    Rect::new(
        Point::new(area.origin.x, area.origin.y + used),
        Size::new(
            area.size.width,
            Twip((area.size.height.raw() - used.raw()).max(0)),
        ),
    )
}

struct LegendEntry {
    label: ChartLabel,
    color: [u8; 4],
}

fn place_legend(
    chart: &Chart,
    area: Rect,
    paint: &Paint<'_>,
    shape: &mut LabelShaper<'_>,
    out: &mut Vec<ChartPrimitive>,
) -> Rect {
    let Some(legend) = chart.legend.as_ref() else {
        return area;
    };
    if legend.overlay {
        return area;
    }
    let text = paint.text(legend.font.as_ref(), LABEL_TEXT_SIZE);
    let mut entries: Vec<LegendEntry> = Vec::new();
    let mut color = 0usize;
    let by_point = chart
        .plot_area
        .groups
        .iter()
        .any(|group| colors_by_point(group.kind) && !group.series.is_empty());
    if by_point {
        for (point, name) in category_labels(chart).into_iter().enumerate() {
            if let Some(label) = shape_colored(&name, &text, shape) {
                entries.push(LegendEntry {
                    label,
                    color: paint.point(point),
                });
            }
        }
    }
    for group in &chart.plot_area.groups {
        for series in &group.series {
            if is_drawable(group.kind)
                && !colors_by_point(group.kind)
                && let Some(name) = series.name.as_ref().map(|name| name.text.as_str())
                && let Some(label) = shape_colored(name, &text, shape)
            {
                entries.push(LegendEntry {
                    label,
                    color: paint.series(series, color),
                });
            }
            color += 1;
        }
    }
    if entries.is_empty() {
        return area;
    }

    match legend.position {
        LegendPosition::Bottom | LegendPosition::Top => {
            place_horizontal_legend(&entries, area, legend.position, out)
        }
        LegendPosition::Left | LegendPosition::Right | LegendPosition::TopRight => {
            place_vertical_legend(&entries, area, legend.position, out)
        }
    }
}

fn place_horizontal_legend(
    entries: &[LegendEntry],
    area: Rect,
    position: LegendPosition,
    out: &mut Vec<ChartPrimitive>,
) -> Rect {
    let height = entries
        .iter()
        .map(|entry| entry.label.height().max(LEGEND_KEY))
        .max()
        .unwrap_or(LEGEND_KEY);
    let total: i32 = entries
        .iter()
        .map(|entry| LEGEND_KEY.raw() + LEGEND_GAP.raw() / 2 + entry.label.width.raw())
        .sum::<i32>()
        + LEGEND_GAP.raw() * (entries.len().saturating_sub(1) as i32);
    let band_top = if position == LegendPosition::Top {
        area.origin.y
    } else {
        Twip(area.bottom().raw() - height.raw())
    };
    let mut x = Twip(area.origin.x.raw() + ((area.size.width.raw() - total) / 2).max(0));
    for entry in entries {
        draw_legend_entry(entry, Point::new(x, band_top), height, out);
        x = Twip(x.raw() + LEGEND_KEY.raw() + LEGEND_GAP.raw() / 2 + entry.label.width.raw())
            + LEGEND_GAP;
    }
    let used = height + BAND_GAP;
    let remaining = Twip((area.size.height.raw() - used.raw()).max(0));
    let top = if position == LegendPosition::Top {
        area.origin.y + used
    } else {
        area.origin.y
    };
    Rect::new(
        Point::new(area.origin.x, top),
        Size::new(area.size.width, remaining),
    )
}

fn place_vertical_legend(
    entries: &[LegendEntry],
    area: Rect,
    position: LegendPosition,
    out: &mut Vec<ChartPrimitive>,
) -> Rect {
    let row = entries
        .iter()
        .map(|entry| entry.label.height().max(LEGEND_KEY))
        .max()
        .unwrap_or(LEGEND_KEY);
    let width = entries
        .iter()
        .map(|entry| Twip(LEGEND_KEY.raw() + LEGEND_GAP.raw() / 2 + entry.label.width.raw()))
        .max()
        .unwrap_or(LEGEND_KEY);
    let on_left = position == LegendPosition::Left;
    let band_left = if on_left {
        area.origin.x
    } else {
        Twip(area.right().raw() - width.raw())
    };
    let stack = Twip(row.raw() * entries.len() as i32);
    let mut y = Twip(area.origin.y.raw() + ((area.size.height.raw() - stack.raw()) / 2).max(0));
    for entry in entries {
        draw_legend_entry(entry, Point::new(band_left, y), row, out);
        y = y + row;
    }
    let used = width + BAND_GAP;
    let left = if on_left {
        area.origin.x + used
    } else {
        area.origin.x
    };
    Rect::new(
        Point::new(left, area.origin.y),
        Size::new(
            Twip((area.size.width.raw() - used.raw()).max(0)),
            area.size.height,
        ),
    )
}

fn draw_legend_entry(entry: &LegendEntry, origin: Point, row: Twip, out: &mut Vec<ChartPrimitive>) {
    let key_top = Twip(origin.y.raw() + ((row.raw() - LEGEND_KEY.raw()) / 2).max(0));
    out.push(ChartPrimitive::Rect {
        rect: Rect::new(
            Point::new(origin.x, key_top),
            Size::new(LEGEND_KEY, LEGEND_KEY),
        ),
        fill: Some(entry.color),
        stroke: None,
    });
    let baseline = Twip(origin.y.raw() + ((row.raw() - entry.label.height().raw()) / 2).max(0))
        + entry.label.ascent;
    place_label(
        &entry.label,
        Twip(origin.x.raw() + LEGEND_KEY.raw() + LEGEND_GAP.raw() / 2),
        baseline,
        out,
    );
}

fn reserve_axis_gutters(
    chart: &Chart,
    area: Rect,
    paint: &Paint<'_>,
    shape: &mut LabelShaper<'_>,
) -> Rect {
    let mut left = Twip::ZERO;
    let mut right = Twip::ZERO;
    let mut bottom = Twip::ZERO;
    let mut top = Twip::ZERO;

    for axis in &chart.plot_area.axes {
        if axis.deleted {
            continue;
        }
        let position = axis_position(axis);
        let mut gutter = Twip::ZERO;
        if axis.tick_label_position != TickLabelPosition::None {
            let text = paint.text(axis.font.as_ref(), LABEL_TEXT_SIZE);
            let extent = match axis.kind {
                AxisKind::Value => {
                    let scale = axis_scale(chart, axis);
                    let format = value_axis_format(chart, axis);
                    scale
                        .ticks()
                        .iter()
                        .filter_map(|value| shape_colored(&format.label(*value), &text, shape))
                        .map(|label| label.width)
                        .max()
                        .unwrap_or(Twip::ZERO)
                }
                AxisKind::Category | AxisKind::Date => category_labels(chart)
                    .iter()
                    .filter_map(|label| shape_colored(label, &text, shape))
                    .map(|label| label.height())
                    .max()
                    .unwrap_or(Twip::ZERO),
            };
            if extent.raw() > 0 {
                gutter = extent + LABEL_GAP + TICK_LENGTH;
            }
        }
        if let Some(title) = axis_title_label(axis, paint, shape) {
            gutter = gutter + title.height() + LABEL_GAP;
        }
        if gutter.raw() <= 0 {
            continue;
        }
        match position {
            AxisPosition::Left => left = left.max(gutter),
            AxisPosition::Right => right = right.max(gutter),
            AxisPosition::Bottom => bottom = bottom.max(gutter),
            AxisPosition::Top => top = top.max(gutter),
        }
    }

    Rect::new(
        Point::new(area.origin.x + left, area.origin.y + top),
        Size::new(
            Twip((area.size.width.raw() - left.raw() - right.raw()).max(0)),
            Twip((area.size.height.raw() - top.raw() - bottom.raw()).max(0)),
        ),
    )
}

fn axis_title_label(
    axis: &Axis,
    paint: &Paint<'_>,
    shape: &mut LabelShaper<'_>,
) -> Option<ChartLabel> {
    if axis.deleted {
        return None;
    }
    let title = axis.title.as_ref()?;
    let text = title.text.as_ref()?;
    shape_colored(
        &text.text,
        &paint.text(title.font.as_ref(), AXIS_TITLE_TEXT_SIZE),
        shape,
    )
}

struct AxisFormat<'a> {
    code: Option<&'a str>,
    percent: bool,
}

impl AxisFormat<'_> {
    fn label(&self, value: f64) -> String {
        if self.percent {
            format_chart_number(value / 100.0, Some(self.code.unwrap_or("0%")))
        } else {
            format_chart_number(value, self.code)
        }
    }
}

fn value_axis_format<'a>(chart: &'a Chart, axis: &'a Axis) -> AxisFormat<'a> {
    let own = axis
        .number_format
        .as_deref()
        .filter(|code| !is_general(Some(code)));
    let plotted = || {
        chart.plot_area.groups.iter().filter(|group| {
            is_drawable(group.kind)
                && (group.axis_ids.is_empty() || group.axis_ids.contains(&axis.id))
        })
    };
    let percent = plotted().next().is_some() && plotted().all(group_is_percent_stacked);
    if percent {
        return AxisFormat {
            code: own,
            percent: true,
        };
    }
    let code = own.or_else(|| {
        plotted()
            .flat_map(|group| group.series.iter())
            .find_map(|series| {
                series
                    .values
                    .number_format
                    .as_deref()
                    .filter(|code| !is_general(Some(code)))
            })
    });
    AxisFormat {
        code,
        percent: false,
    }
}

fn axis_position(axis: &Axis) -> AxisPosition {
    axis.position.unwrap_or(match axis.kind {
        AxisKind::Value => AxisPosition::Left,
        AxisKind::Category | AxisKind::Date => AxisPosition::Bottom,
    })
}

fn draw_gridlines(chart: &Chart, plot: Rect, categories: usize, out: &mut Vec<ChartPrimitive>) {
    let stroke = ChartStroke::solid(FURNITURE, HAIRLINE);
    for axis in &chart.plot_area.axes {
        if axis.deleted || !axis.major_gridlines {
            continue;
        }
        let vertical_axis = matches!(
            axis_position(axis),
            AxisPosition::Left | AxisPosition::Right
        );
        let fractions: Vec<f64> = match axis.kind {
            AxisKind::Value => {
                let scale = axis_scale(chart, axis);
                scale
                    .ticks()
                    .into_iter()
                    .map(|value| scale.fraction(value))
                    .collect()
            }
            AxisKind::Category | AxisKind::Date => {
                if categories == 0 {
                    continue;
                }
                (0..=categories)
                    .map(|edge| edge as f64 / categories as f64)
                    .collect()
            }
        };
        for fraction in fractions {
            let (from, to) = if vertical_axis {
                let y = along(plot.bottom(), plot.origin.y, fraction);
                (Point::new(plot.origin.x, y), Point::new(plot.right(), y))
            } else {
                let x = along(plot.origin.x, plot.right(), fraction);
                (Point::new(x, plot.origin.y), Point::new(x, plot.bottom()))
            };
            out.push(ChartPrimitive::Line { from, to, stroke });
        }
    }
}

fn draw_axes(
    chart: &Chart,
    plot: Rect,
    area: Rect,
    categories: usize,
    paint: &Paint<'_>,
    shape: &mut LabelShaper<'_>,
    out: &mut Vec<ChartPrimitive>,
) {
    let stroke = ChartStroke::solid(AXIS_LINE, HAIRLINE);
    for axis in &chart.plot_area.axes {
        if axis.deleted {
            continue;
        }
        let position = axis_position(axis);
        let (from, to) = match position {
            AxisPosition::Left => (
                Point::new(plot.origin.x, plot.origin.y),
                Point::new(plot.origin.x, plot.bottom()),
            ),
            AxisPosition::Right => (
                Point::new(plot.right(), plot.origin.y),
                Point::new(plot.right(), plot.bottom()),
            ),
            AxisPosition::Bottom => (
                Point::new(plot.origin.x, plot.bottom()),
                Point::new(plot.right(), plot.bottom()),
            ),
            AxisPosition::Top => (
                Point::new(plot.origin.x, plot.origin.y),
                Point::new(plot.right(), plot.origin.y),
            ),
        };
        out.push(ChartPrimitive::Line { from, to, stroke });
        match axis.kind {
            AxisKind::Value => {
                draw_value_axis_labels(chart, axis, plot, position, paint, shape, out);
            }
            AxisKind::Category | AxisKind::Date => {
                draw_category_axis_labels(
                    chart, axis, plot, categories, position, paint, shape, out,
                );
            }
        }
        if let Some(title) = axis_title_label(axis, paint, shape) {
            place_axis_title(&title, position, plot, area, out);
        }
    }
}

fn place_axis_title(
    title: &ChartLabel,
    position: AxisPosition,
    plot: Rect,
    area: Rect,
    out: &mut Vec<ChartPrimitive>,
) {
    let (width, height) = (title.width.raw(), title.height().raw());
    let centre_x = plot.origin.x.raw() + plot.size.width.raw() / 2;
    let centre_y = plot.origin.y.raw() + plot.size.height.raw() / 2;
    match position {
        AxisPosition::Bottom => place_label(
            title,
            Twip(centre_x - width / 2),
            Twip(area.bottom().raw() - title.descent.raw()),
            out,
        ),
        AxisPosition::Top => place_label(
            title,
            Twip(centre_x - width / 2),
            area.origin.y + title.ascent,
            out,
        ),
        AxisPosition::Left | AxisPosition::Right => {
            let on_left = position == AxisPosition::Left;
            let centre = Point::new(
                Twip(if on_left {
                    area.origin.x.raw() + height / 2
                } else {
                    area.right().raw() - height / 2
                }),
                Twip(centre_y),
            );
            let mut placed = Vec::new();
            place_label(
                title,
                Twip(centre.x.raw() - width / 2),
                Twip(centre.y.raw() - height / 2 + title.ascent.raw()),
                &mut placed,
            );
            let runs = placed
                .into_iter()
                .filter_map(|primitive| match primitive {
                    ChartPrimitive::Text { run } => Some(run),
                    _ => None,
                })
                .collect();
            out.push(ChartPrimitive::RotatedText {
                runs,
                center: centre,
                quarter_turns: if on_left { -1 } else { 1 },
            });
        }
    }
}

fn draw_value_axis_labels(
    chart: &Chart,
    axis: &Axis,
    plot: Rect,
    position: AxisPosition,
    paint: &Paint<'_>,
    shape: &mut LabelShaper<'_>,
    out: &mut Vec<ChartPrimitive>,
) {
    let scale = axis_scale(chart, axis);
    let format = value_axis_format(chart, axis);
    let text = paint.text(axis.font.as_ref(), LABEL_TEXT_SIZE);
    let on_right = position == AxisPosition::Right;
    let edge = if on_right {
        plot.right()
    } else {
        plot.origin.x
    };
    let show = axis.tick_label_position != TickLabelPosition::None;
    for value in scale.ticks() {
        let y = along(plot.bottom(), plot.origin.y, scale.fraction(value));
        if axis.major_tick_mark != TickMark::None {
            let (from, to) = tick_span(edge, on_right, axis.major_tick_mark);
            out.push(ChartPrimitive::Line {
                from: Point::new(from, y),
                to: Point::new(to, y),
                stroke: ChartStroke::solid(AXIS_LINE, HAIRLINE),
            });
        }
        if show && let Some(label) = shape_colored(&format.label(value), &text, shape) {
            let left = if on_right {
                edge + TICK_LENGTH + LABEL_GAP
            } else {
                Twip(edge.raw() - TICK_LENGTH.raw() - LABEL_GAP.raw() - label.width.raw())
            };
            place_label(
                &label,
                left,
                Twip(y.raw() + label.ascent.raw() - label.height().raw() / 2),
                out,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_category_axis_labels(
    chart: &Chart,
    axis: &Axis,
    plot: Rect,
    categories: usize,
    position: AxisPosition,
    paint: &Paint<'_>,
    shape: &mut LabelShaper<'_>,
    out: &mut Vec<ChartPrimitive>,
) {
    if axis.tick_label_position == TickLabelPosition::None || categories == 0 {
        return;
    }
    let text = paint.text(axis.font.as_ref(), LABEL_TEXT_SIZE);
    let labels = category_labels(chart);
    let slot = plot.size.width.raw() / categories.max(1) as i32;
    let baseline_top = if position == AxisPosition::Top {
        Twip(plot.origin.y.raw() - TICK_LENGTH.raw() - LABEL_GAP.raw())
    } else {
        plot.bottom() + TICK_LENGTH + LABEL_GAP
    };
    for (index, name) in labels.iter().enumerate().take(categories) {
        let Some(label) = shape_colored(name, &text, shape) else {
            continue;
        };
        let centre = plot.origin.x.raw() + slot * index as i32 + slot / 2;
        let left = Twip(centre - label.width.raw() / 2);
        let baseline = if position == AxisPosition::Top {
            Twip(baseline_top.raw() - label.descent.raw())
        } else {
            baseline_top + label.ascent
        };
        place_label(&label, left, baseline, out);
    }
}

fn tick_span(edge: Twip, outward_is_right: bool, mark: TickMark) -> (Twip, Twip) {
    let sign = if outward_is_right { 1 } else { -1 };
    let out_end = Twip(edge.raw() + sign * TICK_LENGTH.raw());
    let in_end = Twip(edge.raw() - sign * TICK_LENGTH.raw());
    match mark {
        TickMark::Inside => (edge, in_end),
        TickMark::Cross => (in_end, out_end),
        TickMark::None | TickMark::Outside => (edge, out_end),
    }
}

fn along(zero: Twip, one: Twip, fraction: f64) -> Twip {
    let span = f64::from(one.raw() - zero.raw());
    Twip(f64::from(zero.raw()).mul_add(1.0, span * fraction.clamp(-4.0, 4.0)) as i32)
}

fn draw_group(
    group: &ChartGroup,
    geometry: &GroupGeometry,
    paint: &Paint<'_>,
    shape: &mut LabelShaper<'_>,
    out: &mut Vec<ChartPrimitive>,
) {
    match group.kind {
        ChartGroupKind::Bar {
            direction,
            grouping,
            gap_width,
            overlap,
        } => draw_bars(
            group,
            geometry,
            BarShape {
                direction,
                grouping,
                gap_width,
                overlap,
            },
            paint,
            shape,
            out,
        ),
        ChartGroupKind::Line { grouping, marker } => {
            draw_lines(group, geometry, grouping, marker, paint, shape, out);
        }
        ChartGroupKind::Area { grouping } => {
            draw_areas(group, geometry, grouping, paint, out);
        }
        ChartGroupKind::Scatter { style: scatter } => {
            draw_scatter(group, geometry, scatter, paint, out);
        }
        ChartGroupKind::Pie { first_slice_angle } => draw_pie(
            group,
            geometry,
            PieShape {
                first_slice_angle,
                hole_percent: 0,
            },
            paint,
            shape,
            out,
        ),
        ChartGroupKind::Doughnut {
            first_slice_angle,
            hole_size,
        } => draw_pie(
            group,
            geometry,
            PieShape {
                first_slice_angle,
                hole_percent: hole_size,
            },
            paint,
            shape,
            out,
        ),
    }
}

#[derive(Clone, Copy)]
struct PieShape {
    first_slice_angle: u16,
    hole_percent: u8,
}

fn draw_pie(
    group: &ChartGroup,
    geometry: &GroupGeometry,
    pie: PieShape,
    paint: &Paint<'_>,
    shape: &mut LabelShaper<'_>,
    out: &mut Vec<ChartPrimitive>,
) {
    let plot = geometry.plot;
    let outer = Twip(plot.size.width.raw().min(plot.size.height.raw()) / 2);
    if outer.raw() <= 0 || group.series.is_empty() {
        return;
    }
    let centre = Point::new(
        Twip(plot.origin.x.raw() + plot.size.width.raw() / 2),
        Twip(plot.origin.y.raw() + plot.size.height.raw() / 2),
    );
    let start_angle = i32::from(pie.first_slice_angle)
        .saturating_mul(60_000)
        .saturating_sub(FULL_TURN / 4);

    let hole = Twip(outer.raw() * i32::from(pie.hole_percent.min(90)) / 100);
    let rings: &[Series] = if pie.hole_percent == 0 {
        &group.series[..1]
    } else {
        &group.series
    };
    let band = (outer.raw() - hole.raw()).max(1) / i32::try_from(rings.len()).unwrap_or(1).max(1);

    for (ring, series) in rings.iter().enumerate() {
        let index = i32::try_from(ring).unwrap_or(0);
        let ring_inner = Twip(hole.raw() + band * index);
        let ring_outer = Twip(hole.raw() + band * (index + 1));
        let count = range_len(&series.values).max(geometry.categories);
        let values = dense_numbers(&series.values, count);
        let total: f64 = values.iter().flatten().map(|value| value.abs()).sum();
        if total <= 0.0 {
            continue;
        }
        let mut running = 0.0f64;
        let mut swept = 0i32;
        for (point, value) in values.iter().enumerate() {
            let magnitude = value.unwrap_or(0.0).abs();
            running += magnitude;
            let reached = round_angle(running / total * f64::from(FULL_TURN));
            let sweep = reached - swept;
            swept = reached;
            let commands = sector(
                centre,
                ring_outer,
                ring_inner,
                start_angle.saturating_add(swept - sweep),
                sweep,
            );
            if commands.is_empty() {
                continue;
            }
            let color = paint.point(point);
            out.push(ChartPrimitive::Path {
                commands,
                closed: true,
                fill: Some(color),
                stroke: Some(ChartStroke::solid(BACKGROUND, HAIRLINE)),
            });
            if show_value(series) {
                let mid = f64::from(ring_inner.raw() + ring_outer.raw()) / 2.0;
                let bisector = f64::from(start_angle.saturating_add(swept - sweep / 2));
                let radians = bisector / 60_000.0 * core::f64::consts::PI / 180.0;
                let anchor = Rect::new(
                    Point::new(
                        Twip(centre.x.raw() + round_angle(mid * radians.cos())),
                        Twip(centre.y.raw() + round_angle(mid * radians.sin())),
                    ),
                    Size::new(Twip::ZERO, Twip::ZERO),
                );
                draw_data_label(
                    &format_chart_number(magnitude, series.values.number_format.as_deref()),
                    anchor,
                    false,
                    Some(DataLabelPosition::Center),
                    &paint.data_text,
                    shape,
                    out,
                );
            }
        }
    }
}

fn round_angle(value: f64) -> i32 {
    if value.is_nan() {
        return 0;
    }
    let rounded = value.round();
    if rounded >= f64::from(i32::MAX) {
        i32::MAX
    } else if rounded <= f64::from(i32::MIN) {
        i32::MIN
    } else {
        #[allow(clippy::cast_possible_truncation)]
        {
            rounded as i32
        }
    }
}

#[derive(Clone, Copy)]
struct BarShape {
    direction: BarDirection,
    grouping: BarGrouping,
    gap_width: u16,
    overlap: i16,
}

fn draw_bars(
    group: &ChartGroup,
    geometry: &GroupGeometry,
    bars: BarShape,
    paint: &Paint<'_>,
    shape: &mut LabelShaper<'_>,
    out: &mut Vec<ChartPrimitive>,
) {
    let plot = geometry.plot;
    let horizontal = bars.direction == BarDirection::Bar;
    let categories = geometry.categories.max(1);
    let slot = if horizontal {
        plot.size.height.raw() / categories as i32
    } else {
        plot.size.width.raw() / categories as i32
    };
    let stacked = matches!(
        bars.grouping,
        BarGrouping::Stacked | BarGrouping::PercentStacked
    );
    let series_count = group.series.len().max(1);
    let (bar_width, step) = bar_metrics(slot, series_count, &bars, stacked);
    let values: Vec<Vec<Option<f64>>> = group
        .series
        .iter()
        .map(|series| dense_numbers(&series.values, geometry.categories))
        .collect();
    let normalised = if bars.grouping == BarGrouping::PercentStacked {
        Some(percent_totals(&values, geometry.categories))
    } else {
        None
    };

    for (index, series) in group.series.iter().enumerate() {
        let color = paint.series(series, geometry.first_color + index);
        let mut stack = vec![0.0f64; geometry.categories];
        if stacked {
            for prior in values.iter().take(index) {
                accumulate(&mut stack, prior, normalised.as_deref());
            }
        }
        for category in 0..geometry.categories {
            let Some(raw) = values[index][category] else {
                continue;
            };
            let value = match normalised.as_deref() {
                Some(totals) => scale_percent(raw, totals[category]),
                None => raw,
            };
            let base = if stacked { stack[category] } else { 0.0 };
            let (lo, hi) = (
                geometry.scale.fraction(base),
                geometry.scale.fraction(base + value),
            );
            let lead = if stacked {
                slot * category as i32 + (slot - bar_width) / 2
            } else {
                slot * category as i32
                    + (slot - step * (series_count as i32 - 1) - bar_width) / 2
                    + step * index as i32
            };
            let rect = if horizontal {
                let x0 = along(plot.origin.x, plot.right(), lo);
                let x1 = along(plot.origin.x, plot.right(), hi);
                Rect::new(
                    Point::new(
                        Twip(x0.raw().min(x1.raw())),
                        Twip(plot.origin.y.raw() + lead),
                    ),
                    Size::new(Twip((x1.raw() - x0.raw()).abs().max(1)), Twip(bar_width)),
                )
            } else {
                let y0 = along(plot.bottom(), plot.origin.y, lo);
                let y1 = along(plot.bottom(), plot.origin.y, hi);
                Rect::new(
                    Point::new(
                        Twip(plot.origin.x.raw() + lead),
                        Twip(y0.raw().min(y1.raw())),
                    ),
                    Size::new(Twip(bar_width), Twip((y1.raw() - y0.raw()).abs().max(1))),
                )
            };
            out.push(ChartPrimitive::Rect {
                rect,
                fill: Some(color),
                stroke: None,
            });
            if show_value(series) {
                draw_data_label(
                    &format_chart_number(raw, series.values.number_format.as_deref()),
                    rect,
                    horizontal,
                    label_position(series),
                    &paint.data_text,
                    shape,
                    out,
                );
            }
        }
    }
}

fn bar_metrics(slot: i32, series: usize, shape: &BarShape, stacked: bool) -> (i32, i32) {
    let gap = f64::from(shape.gap_width.min(500)) / 100.0;
    if stacked {
        let width = f64::from(slot) / (1.0 + gap);
        return (width.round().max(1.0) as i32, 0);
    }
    let overlap = f64::from(shape.overlap.clamp(-100, 100)) / 100.0;
    let n = series as f64;
    let denominator = (n - (n - 1.0) * overlap + gap).max(0.5);
    let width = (f64::from(slot) / denominator).max(1.0);
    let step = width * (1.0 - overlap);
    (width.round().max(1.0) as i32, step.round() as i32)
}

#[allow(clippy::too_many_arguments)]
fn draw_lines(
    group: &ChartGroup,
    geometry: &GroupGeometry,
    grouping: Grouping,
    marker: bool,
    paint: &Paint<'_>,
    shape: &mut LabelShaper<'_>,
    out: &mut Vec<ChartPrimitive>,
) {
    let plot = geometry.plot;
    let categories = geometry.categories.max(1);
    let slot = plot.size.width.raw() / categories as i32;
    let stacked = matches!(grouping, Grouping::Stacked | Grouping::PercentStacked);
    let values: Vec<Vec<Option<f64>>> = group
        .series
        .iter()
        .map(|series| dense_numbers(&series.values, geometry.categories))
        .collect();
    let normalised = if grouping == Grouping::PercentStacked {
        Some(percent_totals(&values, geometry.categories))
    } else {
        None
    };

    for (index, series) in group.series.iter().enumerate() {
        let color = paint.line(series, geometry.first_color + index);
        if series.line.is_some_and(|line| line.no_fill) && !marker {
            continue;
        }
        let mut stack = vec![0.0f64; geometry.categories];
        if stacked {
            for prior in values.iter().take(index) {
                accumulate(&mut stack, prior, normalised.as_deref());
            }
        }
        let mut points: Vec<Point> = Vec::new();
        for category in 0..geometry.categories {
            let plotted = plotted_value(values[index][category], DisplayBlanks::Gap);
            let Some(raw) = plotted else {
                flush_polyline(&mut points, color, series, out);
                continue;
            };
            let value = match normalised.as_deref() {
                Some(totals) => scale_percent(raw, totals[category]),
                None => raw,
            };
            let base = if stacked { stack[category] } else { 0.0 };
            let x = Twip(plot.origin.x.raw() + slot * category as i32 + slot / 2);
            let y = along(
                plot.bottom(),
                plot.origin.y,
                geometry.scale.fraction(base + value),
            );
            points.push(Point::new(x, y));
            if show_value(series) {
                draw_data_label(
                    &format_chart_number(raw, series.values.number_format.as_deref()),
                    Rect::new(Point::new(x, y), Size::new(Twip::ZERO, Twip::ZERO)),
                    false,
                    label_position(series),
                    &paint.data_text,
                    shape,
                    out,
                );
            }
        }
        if series.smooth {
            points = sample_smooth(&points);
        }
        flush_polyline(&mut points, color, series, out);
        if marker {
            draw_markers(group, geometry, index, color, out);
        }
    }
}

fn flush_polyline(
    points: &mut Vec<Point>,
    color: [u8; 4],
    series: &Series,
    out: &mut Vec<ChartPrimitive>,
) {
    if points.len() >= 2 && !series.line.is_some_and(|line| line.no_fill) {
        out.push(ChartPrimitive::polyline(
            &core::mem::take(points),
            false,
            None,
            Some(series_stroke(series, color)),
        ));
    } else {
        points.clear();
    }
}

fn draw_markers(
    group: &ChartGroup,
    geometry: &GroupGeometry,
    index: usize,
    color: [u8; 4],
    out: &mut Vec<ChartPrimitive>,
) {
    let Some(series) = group.series.get(index) else {
        return;
    };
    let plot = geometry.plot;
    let categories = geometry.categories.max(1);
    let slot = plot.size.width.raw() / categories as i32;
    let values = dense_numbers(&series.values, geometry.categories);
    for (category, value) in values.iter().enumerate() {
        let Some(raw) = value else { continue };
        let x = Twip(plot.origin.x.raw() + slot * category as i32 + slot / 2);
        let y = along(plot.bottom(), plot.origin.y, geometry.scale.fraction(*raw));
        push_marker(Point::new(x, y), color, out);
    }
}

fn push_marker(centre: Point, color: [u8; 4], out: &mut Vec<ChartPrimitive>) {
    let half = Twip(MARKER_SIZE.raw() / 2);
    out.push(ChartPrimitive::Ellipse {
        rect: Rect::new(
            Point::new(centre.x - half, centre.y - half),
            Size::new(MARKER_SIZE, MARKER_SIZE),
        ),
        fill: Some(color),
        stroke: Some(ChartStroke::solid(BACKGROUND, HAIRLINE)),
    });
}

fn draw_areas(
    group: &ChartGroup,
    geometry: &GroupGeometry,
    grouping: Grouping,
    paint: &Paint<'_>,
    out: &mut Vec<ChartPrimitive>,
) {
    let plot = geometry.plot;
    let categories = geometry.categories.max(1);
    let slot = plot.size.width.raw() / categories as i32;
    let stacked = matches!(grouping, Grouping::Stacked | Grouping::PercentStacked);
    let values: Vec<Vec<Option<f64>>> = group
        .series
        .iter()
        .map(|series| dense_numbers(&series.values, geometry.categories))
        .collect();
    let normalised = if grouping == Grouping::PercentStacked {
        Some(percent_totals(&values, geometry.categories))
    } else {
        None
    };
    let baseline = along(plot.bottom(), plot.origin.y, geometry.scale.fraction(0.0));

    for (index, series) in group.series.iter().enumerate() {
        let color = paint.series(series, geometry.first_color + index);
        let mut stack = vec![0.0f64; geometry.categories];
        if stacked {
            for prior in values.iter().take(index) {
                accumulate(&mut stack, prior, normalised.as_deref());
            }
        }
        let mut upper: Vec<Point> = Vec::new();
        let mut lower: Vec<Point> = Vec::new();
        for category in 0..geometry.categories {
            let Some(raw) = values[index][category] else {
                continue;
            };
            let value = match normalised.as_deref() {
                Some(totals) => scale_percent(raw, totals[category]),
                None => raw,
            };
            let base = if stacked { stack[category] } else { 0.0 };
            let x = Twip(plot.origin.x.raw() + slot * category as i32 + slot / 2);
            upper.push(Point::new(
                x,
                along(
                    plot.bottom(),
                    plot.origin.y,
                    geometry.scale.fraction(base + value),
                ),
            ));
            lower.push(Point::new(
                x,
                if stacked {
                    along(plot.bottom(), plot.origin.y, geometry.scale.fraction(base))
                } else {
                    baseline
                },
            ));
        }
        if upper.len() < 2 {
            continue;
        }
        lower.reverse();
        upper.extend(lower);
        out.push(ChartPrimitive::polyline(&upper, true, Some(color), None));
    }
}

fn draw_scatter(
    group: &ChartGroup,
    geometry: &GroupGeometry,
    scatter: ScatterStyle,
    paint: &Paint<'_>,
    out: &mut Vec<ChartPrimitive>,
) {
    let plot = geometry.plot;
    let joined = matches!(
        scatter,
        ScatterStyle::Line
            | ScatterStyle::LineMarker
            | ScatterStyle::Smooth
            | ScatterStyle::SmoothMarker
    );
    let marked = matches!(
        scatter,
        ScatterStyle::Marker
            | ScatterStyle::LineMarker
            | ScatterStyle::SmoothMarker
            | ScatterStyle::Smooth
    );
    let x_scale = scatter_x_scale(group);
    for (index, series) in group.series.iter().enumerate() {
        let color = paint.line(series, geometry.first_color + index);
        let count = range_len(&series.values).max(series.x_values.as_ref().map_or(0, range_len));
        let ys = dense_numbers(&series.values, count);
        let xs = series
            .x_values
            .as_ref()
            .map(|range| dense_numbers(range, count));
        let mut points: Vec<Point> = Vec::new();
        for i in 0..count {
            let Some(y) = ys[i] else { continue };
            let x = match xs.as_ref() {
                Some(values) => match values[i] {
                    Some(x) => x,
                    None => continue,
                },
                None => i as f64 + 1.0,
            };
            points.push(Point::new(
                along(plot.origin.x, plot.right(), x_scale.fraction(x)),
                along(plot.bottom(), plot.origin.y, geometry.scale.fraction(y)),
            ));
        }
        let smoothed = if series.smooth
            || matches!(scatter, ScatterStyle::Smooth | ScatterStyle::SmoothMarker)
        {
            sample_smooth(&points)
        } else {
            points.clone()
        };
        if joined && smoothed.len() >= 2 && !series.line.is_some_and(|line| line.no_fill) {
            out.push(ChartPrimitive::polyline(
                &smoothed,
                false,
                None,
                Some(series_stroke(series, color)),
            ));
        }
        if marked {
            for point in &points {
                push_marker(*point, color, out);
            }
        }
    }
}

fn scatter_x_scale(group: &ChartGroup) -> Scale {
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    let mut any = false;
    for series in &group.series {
        if let Some(range) = series.x_values.as_ref() {
            for (_, value) in &range.points {
                if let Some(x) = value.as_f64() {
                    min = min.min(x);
                    max = max.max(x);
                    any = true;
                }
            }
        } else {
            min = min.min(1.0);
            max = max.max(range_len(&series.values).max(1) as f64);
            any = true;
        }
    }
    if !any {
        return Scale {
            min: 0.0,
            max: 1.0,
            step: 1.0,
            reversed: false,
        };
    }
    nice_scale(min, max, false)
}

fn draw_data_label(
    text: &str,
    anchor: Rect,
    horizontal: bool,
    position: Option<DataLabelPosition>,
    text_style: &ChartTextStyle,
    shape: &mut LabelShaper<'_>,
    out: &mut Vec<ChartPrimitive>,
) {
    let Some(label) = shape_colored(text, text_style, shape) else {
        return;
    };
    let (w, h, ascent) = (label.width.raw(), label.height().raw(), label.ascent.raw());
    let gap = LABEL_GAP.raw();
    let (x0, y0) = (anchor.origin.x.raw(), anchor.origin.y.raw());
    let (aw, ah) = (anchor.size.width.raw(), anchor.size.height.raw());
    let centre_x = x0 + aw / 2 - w / 2;
    let centre_top = y0 + ah / 2 - h / 2;
    let is_point = aw == 0 && ah == 0;
    let (left, top) = if is_point {
        match position {
            Some(DataLabelPosition::Bottom) => (centre_x, y0 + gap),
            Some(DataLabelPosition::Left) => (x0 - gap - w, centre_top),
            Some(DataLabelPosition::Right) => (x0 + gap, centre_top),
            Some(DataLabelPosition::Center) => (centre_x, centre_top),
            _ => (centre_x, y0 - gap - h),
        }
    } else if horizontal {
        let x = match position {
            Some(DataLabelPosition::InsideEnd) => x0 + aw - gap - w,
            Some(DataLabelPosition::Center) => x0 + aw / 2 - w / 2,
            Some(DataLabelPosition::InsideBase) => x0 + gap,
            _ => x0 + aw + gap,
        };
        (x, centre_top)
    } else {
        let y = match position {
            Some(DataLabelPosition::InsideEnd) => y0 + gap,
            Some(DataLabelPosition::Center) => y0 + ah / 2 - h / 2,
            Some(DataLabelPosition::InsideBase) => y0 + ah - gap - h,
            _ => y0 - gap - h,
        };
        (centre_x, y)
    };
    place_label(&label, Twip(left), Twip(top + ascent), out);
}

fn label_position(series: &Series) -> Option<DataLabelPosition> {
    series.data_labels.and_then(|labels| labels.position)
}

fn show_value(series: &Series) -> bool {
    series
        .data_labels
        .is_some_and(|labels| labels.show_value || labels.show_percent)
}

fn sample_smooth(points: &[Point]) -> Vec<Point> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let at = |i: isize| -> Point {
        let last = points.len() as isize - 1;
        points[i.clamp(0, last) as usize]
    };
    let mut out = Vec::with_capacity(points.len() * SMOOTH_SAMPLES);
    out.push(points[0]);
    for i in 0..points.len() as isize - 1 {
        let (p0, p1, p2, p3) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        for step in 1..=SMOOTH_SAMPLES {
            let t = step as f64 / SMOOTH_SAMPLES as f64;
            out.push(Point::new(
                Twip(catmull_rom(
                    f64::from(p0.x.raw()),
                    f64::from(p1.x.raw()),
                    f64::from(p2.x.raw()),
                    f64::from(p3.x.raw()),
                    t,
                ) as i32),
                Twip(catmull_rom(
                    f64::from(p0.y.raw()),
                    f64::from(p1.y.raw()),
                    f64::from(p2.y.raw()),
                    f64::from(p3.y.raw()),
                    t,
                ) as i32),
            ));
        }
    }
    out
}

fn catmull_rom(p0: f64, p1: f64, p2: f64, p3: f64, t: f64) -> f64 {
    let t2 = t * t;
    let t3 = t2 * t;
    0.5 * ((2.0 * p1)
        + (-p0 + p2) * t
        + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
        + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3)
}

fn series_line_width(series: &Series) -> Twip {
    line_width(series.line, SERIES_LINE_WIDTH)
}

fn line_width(line: Option<ChartLine>, default: Twip) -> Twip {
    line.and_then(|line| line.width_emu).map_or(default, |emu| {
        crate::docs::layout::units::emu_to_twip_extent(i64::from(emu)).max(HAIRLINE)
    })
}

fn series_stroke(series: &Series, color: [u8; 4]) -> ChartStroke {
    ChartStroke {
        color,
        width: series_line_width(series),
        dash: series
            .line
            .and_then(|line| line.dash)
            .unwrap_or(DashStyle::Solid),
    }
}

fn series_colors(chart: &Chart, style: &ChartStyle) -> Vec<[u8; 4]> {
    let total: usize = chart
        .plot_area
        .groups
        .iter()
        .map(|group| group.series.len())
        .sum();
    (0..total.max(1))
        .map(|index| style.accents[index % style.accents.len()])
        .collect()
}

fn shape_colored(
    text: &str,
    style: &ChartTextStyle,
    shape: &mut LabelShaper<'_>,
) -> Option<ChartLabel> {
    if text.is_empty() {
        return None;
    }
    let mut label = shape(text, style)?;
    if label.width.raw() <= 0 {
        return None;
    }
    for run in &mut label.runs {
        run.color = style.color;
    }
    Some(label)
}

fn range_len(range: &DataRange) -> usize {
    let declared = range.point_count as usize;
    let highest = range
        .points
        .iter()
        .map(|(index, _)| *index as usize + 1)
        .max()
        .unwrap_or(0);
    declared.max(highest)
}

fn dense_numbers(range: &DataRange, count: usize) -> Vec<Option<f64>> {
    let mut out = vec![None; count];
    for (index, value) in &range.points {
        let slot = *index as usize;
        if slot < count {
            out[slot] = value.as_f64();
        }
    }
    out
}

fn dense_labels(range: &DataRange, count: usize) -> Vec<String> {
    let mut out = vec![String::new(); count];
    for (index, value) in &range.points {
        let slot = *index as usize;
        if slot < count {
            out[slot] = match value {
                ChartValue::Text(text) | ChartValue::Number(text) => text.clone(),
                ChartValue::Blank => String::new(),
            };
        }
    }
    out
}

fn plotted_value(value: Option<f64>, blanks: DisplayBlanks) -> Option<f64> {
    match (value, blanks) {
        (Some(value), _) => Some(value),
        (None, DisplayBlanks::Zero) => Some(0.0),
        (None, DisplayBlanks::Gap | DisplayBlanks::Span) => None,
    }
}

fn accumulate(stack: &mut [f64], values: &[Option<f64>], totals: Option<&[f64]>) {
    for (index, slot) in stack.iter_mut().enumerate() {
        if let Some(Some(value)) = values.get(index) {
            *slot += match totals {
                Some(totals) => scale_percent(*value, totals[index]),
                None => *value,
            };
        }
    }
}

fn percent_totals(values: &[Vec<Option<f64>>], count: usize) -> Vec<f64> {
    let mut totals = vec![0.0f64; count];
    for series in values {
        for (index, value) in series.iter().enumerate() {
            if let Some(value) = value {
                totals[index] += value.abs();
            }
        }
    }
    totals
}

fn scale_percent(value: f64, total: f64) -> f64 {
    if total.abs() < f64::EPSILON {
        0.0
    } else {
        value / total * 100.0
    }
}

fn category_count(chart: &Chart) -> usize {
    chart
        .plot_area
        .groups
        .iter()
        .filter(|group| {
            is_drawable(group.kind) && !matches!(group.kind, ChartGroupKind::Scatter { .. })
        })
        .flat_map(|group| group.series.iter())
        .map(|series| {
            range_len(&series.values).max(series.categories.as_ref().map_or(0, range_len))
        })
        .max()
        .unwrap_or(0)
}

fn category_labels(chart: &Chart) -> Vec<String> {
    let count = category_count(chart);
    chart
        .plot_area
        .groups
        .iter()
        .filter(|group| is_drawable(group.kind))
        .flat_map(|group| group.series.iter())
        .find_map(|series| {
            series
                .categories
                .as_ref()
                .filter(|range| !range.points.is_empty())
                .map(|range| dense_labels(range, count))
        })
        .unwrap_or_else(|| (1..=count).map(|index| index.to_string()).collect())
}

fn group_scale(chart: &Chart, group: &ChartGroup) -> Scale {
    let axis = group
        .axis_ids
        .iter()
        .rev()
        .find_map(|id| {
            chart
                .plot_area
                .axes
                .iter()
                .find(|axis| axis.id == *id && axis.kind == AxisKind::Value)
        })
        .or_else(|| {
            chart
                .plot_area
                .axes
                .iter()
                .find(|axis| axis.kind == AxisKind::Value)
        });
    match axis {
        Some(axis) => axis_scale(chart, axis),
        None => derived_scale(chart, None, false),
    }
}

fn axis_scale(chart: &Chart, axis: &Axis) -> Scale {
    let reversed = axis.orientation == AxisOrientation::MaxMin;
    let mut scale = derived_scale(chart, Some(axis.id), reversed);
    if let Some(min) = axis.minimum.as_deref().and_then(parse_axis_bound) {
        scale.min = min;
    }
    if let Some(max) = axis.maximum.as_deref().and_then(parse_axis_bound) {
        scale.max = max;
    }
    if scale.max <= scale.min {
        scale.max = scale.min + 1.0;
    }
    scale.step = nice_step(scale.min, scale.max);
    scale
}

fn parse_axis_bound(text: &str) -> Option<f64> {
    ChartValue::Number(text.to_owned()).as_f64()
}

fn derived_scale(chart: &Chart, axis_id: Option<u32>, reversed: bool) -> Scale {
    let mut min = 0.0f64;
    let mut max = 0.0f64;
    let mut any = false;
    let mut percent = false;
    for group in &chart.plot_area.groups {
        if !is_drawable(group.kind) {
            continue;
        }
        if let Some(id) = axis_id
            && !group.axis_ids.is_empty()
            && !group.axis_ids.contains(&id)
        {
            continue;
        }
        if group_is_percent_stacked(group) {
            percent = true;
            continue;
        }
        let stacked = group_is_stacked(group);
        let count = group
            .series
            .iter()
            .map(|series| range_len(&series.values))
            .max()
            .unwrap_or(0);
        let mut positive = vec![0.0f64; count];
        let mut negative = vec![0.0f64; count];
        for series in &group.series {
            for (index, value) in &series.values.points {
                let Some(value) = value.as_f64() else {
                    continue;
                };
                any = true;
                let slot = *index as usize;
                if stacked && slot < count {
                    if value >= 0.0 {
                        positive[slot] += value;
                    } else {
                        negative[slot] += value;
                    }
                } else {
                    min = min.min(value);
                    max = max.max(value);
                }
            }
        }
        for slot in 0..count {
            max = max.max(positive[slot]);
            min = min.min(negative[slot]);
        }
    }
    if percent && !any {
        return Scale {
            min: 0.0,
            max: 100.0,
            step: 20.0,
            reversed,
        };
    }
    if !any {
        return Scale {
            min: 0.0,
            max: 1.0,
            step: 1.0,
            reversed,
        };
    }
    nice_scale(min, max, reversed)
}

fn group_is_stacked(group: &ChartGroup) -> bool {
    match group.kind {
        ChartGroupKind::Bar { grouping, .. } => {
            matches!(grouping, BarGrouping::Stacked | BarGrouping::PercentStacked)
        }
        ChartGroupKind::Line { grouping, .. } | ChartGroupKind::Area { grouping } => {
            matches!(grouping, Grouping::Stacked | Grouping::PercentStacked)
        }
        _ => false,
    }
}

fn group_is_percent_stacked(group: &ChartGroup) -> bool {
    match group.kind {
        ChartGroupKind::Bar { grouping, .. } => grouping == BarGrouping::PercentStacked,
        ChartGroupKind::Line { grouping, .. } | ChartGroupKind::Area { grouping } => {
            grouping == Grouping::PercentStacked
        }
        _ => false,
    }
}

fn nice_scale(min: f64, max: f64, reversed: bool) -> Scale {
    let (mut lo, mut hi) = (min.min(max), max.max(min));
    if !lo.is_finite() || !hi.is_finite() {
        return Scale {
            min: 0.0,
            max: 1.0,
            step: 1.0,
            reversed,
        };
    }
    if (hi - lo).abs() < f64::EPSILON {
        hi = lo + lo.abs().max(1.0);
    }
    let step = nice_step(lo, hi);
    lo = (lo / step).floor() * step;
    hi = (hi / step).ceil() * step;
    Scale {
        min: lo,
        max: hi,
        step,
        reversed,
    }
}

fn nice_step(min: f64, max: f64) -> f64 {
    let span = (max - min).abs();
    if span < f64::EPSILON || !span.is_finite() {
        return 1.0;
    }
    let raw = span / TARGET_INTERVALS;
    let magnitude = 10f64.powf(raw.log10().floor());
    let normalised = raw / magnitude;
    let factor = if normalised <= 1.0 {
        1.0
    } else if normalised <= 2.0 {
        2.0
    } else if normalised <= 2.5 {
        2.5
    } else if normalised <= 5.0 {
        5.0
    } else {
        10.0
    };
    (magnitude * factor).max(f64::MIN_POSITIVE)
}
