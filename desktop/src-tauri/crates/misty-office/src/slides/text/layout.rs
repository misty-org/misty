use skrifa::raw::TableProvider;
use skrifa::{FontRef, MetadataProvider, instance::LocationRef, prelude::Size};

pub use crate::slides::model::text::UnderlineType;

use crate::fonts::faces::TextFaces;
use crate::slides::text::breaks::{Break, opportunities};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Frame {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const BLACK: Self = Self {
        r: 0,
        g: 0,
        b: 0,
        a: 255,
    };
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct RunStyle {
    pub family: Option<String>,
    pub size: f32,
    pub bold: bool,
    pub italic: bool,
    pub color: Rgba,
    pub underline: Option<UnderlineType>,
    pub highlight: Option<Rgba>,
    pub strike: Option<StrikeKind>,
    pub baseline: f32,
    pub spacing: f32,
    pub east_asian_family: Option<String>,
}

pub const SCRIPT_SCALE: f32 = 2.0 / 3.0;

impl RunStyle {
    #[must_use]
    pub fn drawn_size(&self) -> f32 {
        if self.baseline == 0.0 {
            self.size
        } else {
            self.size * SCRIPT_SCALE
        }
    }

    #[must_use]
    pub fn rise(&self) -> f32 {
        self.baseline * self.size
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StrikeKind {
    Single,
    Double,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct StyledText {
    pub text: String,
    pub style: RunStyle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
    Justified,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Spacing {
    Percent(f32),
    Points(f32),
}

impl Default for Spacing {
    fn default() -> Self {
        Self::Percent(1.0)
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ParagraphLayout {
    pub align: Align,
    pub margin_left: f32,
    pub margin_right: f32,
    pub indent: f32,
    pub line_spacing: Spacing,
    pub space_before: Spacing,
    pub space_after: Spacing,
    pub bullet: Option<StyledText>,
    pub runs: Vec<StyledText>,
    pub end: RunStyle,
    pub rtl: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Anchor {
    #[default]
    Top,
    Middle,
    Bottom,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Insets {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct BodyLayout {
    pub insets: Insets,
    pub wrap: bool,
    pub anchor: Anchor,
    pub space_first_last: bool,
    pub paragraphs: Vec<ParagraphLayout>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glyph {
    pub id: u16,
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GlyphRun {
    pub face: &'static [u8],
    pub face_key: String,
    pub size: f32,
    pub color: Rgba,
    pub synthetic_bold: bool,
    pub glyphs: Vec<Glyph>,
    pub text: String,
    pub underline: Option<Underline>,
    pub highlight: Option<Highlight>,
    pub strike: Option<Strikethrough>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Strikethrough {
    pub kind: StrikeKind,
    pub x0: f32,
    pub x1: f32,
    pub y: f32,
    pub thickness: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Highlight {
    pub color: Rgba,
    pub x0: f32,
    pub x1: f32,
    pub top: f32,
    pub bottom: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Underline {
    pub kind: UnderlineType,
    pub x0: f32,
    pub x1: f32,
    pub y: f32,
    pub thickness: f32,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct TextLayout {
    pub runs: Vec<GlyphRun>,
    pub content_height: f32,
    pub lines: usize,
    pub substitutions: Vec<FontSubstitution>,
    pub missing_scripts: Vec<crate::fonts::faces::MissingScript>,
    pub carets: Vec<CaretLine>,
    pub cjk_wanted: std::collections::BTreeSet<(crate::fonts::cjk::Variant, char)>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct CaretLine {
    pub paragraph: usize,
    pub top: f32,
    pub bottom: f32,
    pub stops: Vec<(usize, f32)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontSubstitution {
    pub requested: String,
    pub used: &'static str,
    pub kind: crate::fonts::substitution::SubstituteKind,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Metrics {
    ascent: f32,
    descent: f32,
}

fn style_metrics(style: &RunStyle) -> Metrics {
    let face =
        crate::fonts::faces::face_bytes_for(style.family.as_deref(), style.bold, style.italic);
    let own = metrics(face, style.size);
    let Some(ea) = style.east_asian_family.as_deref() else {
        return own;
    };
    let other = metrics(
        crate::fonts::faces::face_bytes_for(Some(ea), style.bold, style.italic),
        style.size,
    );
    Metrics {
        ascent: own.ascent.max(other.ascent),
        descent: own.descent.max(other.descent),
    }
}

fn metrics(face: &[u8], size: f32) -> Metrics {
    let fallback = Metrics {
        ascent: size * 0.9,
        descent: size * 0.25,
    };
    let Ok(font) = FontRef::new(face) else {
        return fallback;
    };
    let upem = font
        .head()
        .map(|h| f32::from(h.units_per_em()))
        .unwrap_or(0.0);
    if let (Ok(os2), true) = (font.os2(), upem > 0.0) {
        let ascent = f32::from(os2.us_win_ascent());
        let descent = f32::from(os2.us_win_descent());
        if ascent + descent > 0.0 {
            return Metrics {
                ascent: ascent * size / upem,
                descent: descent * size / upem,
            };
        }
    }
    let m = font.metrics(Size::new(size), LocationRef::default());
    if m.ascent - m.descent > 0.0 {
        Metrics {
            ascent: m.ascent,
            descent: -m.descent,
        }
    } else {
        fallback
    }
}

fn underline_metrics(face: &[u8], size: f32) -> (f32, f32) {
    let fallback = (size * 0.1, size * 0.05);
    let Ok(font) = FontRef::new(face) else {
        return fallback;
    };
    match font
        .metrics(Size::new(size), LocationRef::default())
        .underline
    {
        Some(d) if d.thickness > 0.0 && d.thickness.is_finite() && d.offset.is_finite() => {
            (-d.offset + d.thickness / 2.0, d.thickness)
        }
        _ => fallback,
    }
}

fn strike_metrics(face: &[u8], size: f32) -> (f32, f32) {
    let fallback = (size * 0.3, size * 0.05);
    let Ok(font) = FontRef::new(face) else {
        return fallback;
    };
    match font
        .metrics(Size::new(size), LocationRef::default())
        .strikeout
    {
        Some(d) if d.thickness > 0.0 && d.thickness.is_finite() && d.offset.is_finite() => {
            (d.offset - d.thickness / 2.0, d.thickness)
        }
        _ => fallback,
    }
}

#[derive(Debug, Clone, Copy)]
struct Shaped {
    id: u16,
    cluster: usize,
    advance: f32,
    x_offset: f32,
    y_offset: f32,
}

#[derive(Debug, Clone)]
struct Item {
    start: usize,
    end: usize,
    face: Option<&'static [u8]>,
    style: usize,
    synthetic_bold: bool,
    level: u8,
    glyphs: Vec<Shaped>,
}

struct Prepared<'a> {
    text: String,
    styles: Vec<&'a RunStyle>,
    items: Vec<Item>,
    bullet_len: usize,
    wanted: std::collections::BTreeSet<(crate::fonts::cjk::Variant, char)>,
}

fn same_face(a: Option<&'static [u8]>, b: Option<&'static [u8]>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => core::ptr::eq(a, b),
        (None, None) => true,
        _ => false,
    }
}

fn prepare(paragraph: &ParagraphLayout) -> Prepared<'_> {
    let mut prepared = Prepared {
        text: String::new(),
        styles: Vec::new(),
        items: Vec::new(),
        bullet_len: 0,
        wanted: std::collections::BTreeSet::new(),
    };
    let bullet = paragraph.bullet.iter().filter(|b| !b.text.is_empty());
    let has_text = paragraph.runs.iter().any(|r| !r.text.is_empty());
    let runs = bullet
        .clone()
        .filter(|_| has_text)
        .chain(paragraph.runs.iter());
    let whole: String = runs.clone().map(|r| r.text.as_str()).collect();
    let byte_levels: Vec<u8> = if paragraph.rtl || crate::slides::text::bidi::has_rtl(&whole) {
        let levels = crate::slides::text::bidi::levels(&whole, paragraph.rtl);
        let mut out = vec![0u8; whole.len()];
        for ((offset, ch), level) in whole.char_indices().zip(levels) {
            if let Some(slots) = out.get_mut(offset..offset + ch.len_utf8()) {
                slots.fill(level);
            }
        }
        out
    } else {
        Vec::new()
    };
    let level_at = |offset: usize| byte_levels.get(offset).copied().unwrap_or(0);
    for (index, run) in runs.enumerate() {
        let base = prepared.text.len();
        prepared.text.push_str(&run.text);
        if index == 0
            && has_text
            && paragraph
                .bullet
                .as_ref()
                .is_some_and(|b| !b.text.is_empty())
        {
            prepared.bullet_len = run.text.len();
        }
        let style = prepared.styles.len();
        prepared.styles.push(&run.style);
        let faces = TextFaces::new(
            run.style.family.as_deref(),
            run.style.bold,
            run.style.italic,
            &run.text,
        );
        let mut segment: Option<(usize, Option<&'static [u8]>, bool)> = None;
        let mut close = |from: usize, to: usize, face: Option<&'static [u8]>, synth: bool| {
            if to > from {
                prepared.items.push(Item {
                    start: base + from,
                    end: base + to,
                    face,
                    style,
                    synthetic_bold: synth,
                    level: level_at(base + from),
                    glyphs: Vec::new(),
                });
            }
        };
        for (offset, ch) in run.text.char_indices() {
            let resolved = faces.resolve(ch);
            if let Some(variant) = resolved.wanted.filter(|_| crate::fonts::cjk::is_cjk(ch)) {
                prepared.wanted.insert((variant, ch));
            }
            let face = if ch == '\n' { None } else { resolved.face };
            let breaks_segment = ch == '\n'
                || segment.is_some_and(|(from, f, _)| {
                    !same_face(f, face) || level_at(base + from) != level_at(base + offset)
                });
            if breaks_segment && let Some((from, f, s)) = segment.take() {
                close(from, offset, f, s);
            }
            if segment.is_none() {
                segment = Some((offset, face, resolved.synthetic_bold));
            }
            if ch == '\n'
                && let Some((from, f, s)) = segment.take()
            {
                close(from, offset + ch.len_utf8(), f, s);
            }
        }
        if let Some((from, f, s)) = segment.take() {
            close(from, run.text.len(), f, s);
        }
    }
    for item in &mut prepared.items {
        let Some(style) = prepared.styles.get(item.style) else {
            continue;
        };
        let Some(text) = prepared.text.get(item.start..item.end) else {
            continue;
        };
        let size = style.drawn_size();
        item.glyphs = match item.face {
            Some(face) => crate::fonts::shape::run_directed(
                face,
                text,
                size,
                (!byte_levels.is_empty()).then_some(item.level % 2 == 1),
            )
            .unwrap_or_default()
            .into_iter()
            .map(|g| Shaped {
                id: g.id,
                cluster: item.start.saturating_add(g.cluster as usize),
                advance: g.advance,
                x_offset: g.x_offset,
                y_offset: g.y_offset,
            })
            .collect(),
            None => text
                .char_indices()
                .filter(|&(_, ch)| ch != '\n')
                .map(|(offset, ch)| Shaped {
                    id: 0,
                    cluster: item.start.saturating_add(offset),
                    advance: crate::fonts::char_advance(
                        &TextFaces::new(style.family.as_deref(), style.bold, style.italic, text)
                            .resolve(ch),
                        ch,
                        size,
                    ),
                    x_offset: 0.0,
                    y_offset: 0.0,
                })
                .collect(),
        };
        if style.spacing != 0.0 {
            let clusters: Vec<usize> = item.glyphs.iter().map(|g| g.cluster).collect();
            for (i, glyph) in item.glyphs.iter_mut().enumerate() {
                if clusters.get(i + 1) != Some(&glyph.cluster) {
                    glyph.advance += style.spacing;
                }
            }
        }
    }
    prepared
}

fn prefix_widths(prepared: &Prepared<'_>) -> Vec<f32> {
    let len = prepared.text.len();
    let mut at = vec![0.0f32; len.saturating_add(1)];
    for glyph in prepared.items.iter().flat_map(|i| i.glyphs.iter()) {
        if let Some(slot) = at.get_mut(glyph.cluster.saturating_add(1)) {
            *slot += glyph.advance;
        }
    }
    let mut total = 0.0;
    for slot in &mut at {
        total += *slot;
        *slot = total;
    }
    at
}

fn width(prefix: &[f32], from: usize, to: usize) -> f32 {
    let a = prefix.get(from).copied().unwrap_or(0.0);
    let b = prefix.get(to).copied().unwrap_or(a);
    (b - a).max(0.0)
}

fn trim_end(text: &str, from: usize, to: usize) -> usize {
    text.get(from..to)
        .map_or(to, |s| from + s.trim_end_matches(char::is_whitespace).len())
}

fn break_lines(
    text: &str,
    prefix: &[f32],
    skip: usize,
    first: Option<f32>,
    rest: Option<f32>,
) -> Vec<(usize, usize)> {
    const EPS: f32 = 0.01;
    let mut lines = Vec::new();
    let mut start = skip;
    let mut candidate: Option<usize> = None;
    let avail = |lines: &Vec<(usize, usize)>| if lines.is_empty() { first } else { rest };
    let fits = |lines: &Vec<(usize, usize)>, from: usize, to: usize| {
        avail(lines).is_none_or(|w| width(prefix, from, trim_end(text, from, to)) <= w + EPS)
    };
    for Break { at, mandatory } in opportunities(text) {
        if at <= start {
            continue;
        }
        if !fits(&lines, start, at) {
            if let Some(c) = candidate.take() {
                lines.push((start, c));
                start = c;
            }
            while !fits(&lines, start, at) {
                let limit = avail(&lines).unwrap_or(f32::INFINITY);
                let mut end = start;
                for (offset, ch) in text.get(start..at).unwrap_or("").char_indices() {
                    let next = start + offset + ch.len_utf8();
                    if end > start
                        && width(prefix, start, trim_end(text, start, next)) > limit + EPS
                    {
                        break;
                    }
                    end = next;
                }
                if end >= at || end <= start {
                    break;
                }
                lines.push((start, end));
                start = end;
            }
        }
        if mandatory {
            lines.push((start, at));
            start = at;
            candidate = None;
        } else {
            candidate = Some(at);
        }
    }
    if lines.is_empty() {
        lines.push((skip, text.len()));
    } else if start == text.len() && text.ends_with('\n') {
        lines.push((start, start));
    }
    lines
}

#[must_use]
pub fn layout_body(body: &BodyLayout, frame: Frame) -> TextLayout {
    let insets = body.insets;
    let left = frame.x + insets.left;
    let inner_width = (frame.width - insets.left - insets.right).max(0.0);
    let content_height = (frame.height - insets.top - insets.bottom).max(0.0);
    let top = frame.y + insets.top;

    let mut runs: Vec<GlyphRun> = Vec::new();
    let mut carets: Vec<CaretLine> = Vec::new();
    let mut y = 0.0f32;
    let mut lines_total = 0usize;
    let count = body.paragraphs.len();

    let mut cjk_wanted = std::collections::BTreeSet::new();
    for (index, paragraph) in body.paragraphs.iter().enumerate() {
        let mut prepared = prepare(paragraph);
        cjk_wanted.append(&mut prepared.wanted);
        let prefix = prefix_widths(&prepared);
        let bullet_width = width(&prefix, 0, prepared.bullet_len);
        let first_x = paragraph.margin_left + paragraph.indent;
        let text_first_x = if prepared.bullet_len > 0 {
            if paragraph.indent < 0.0 && first_x + bullet_width <= paragraph.margin_left {
                paragraph.margin_left
            } else {
                first_x + bullet_width
            }
        } else {
            first_x
        };
        let right = inner_width - paragraph.margin_right;
        let (first_w, rest_w) = if body.wrap {
            (
                Some((right - text_first_x).max(0.0)),
                Some((right - paragraph.margin_left).max(0.0)),
            )
        } else {
            (None, None)
        };
        let spans = break_lines(
            &prepared.text,
            &prefix,
            prepared.bullet_len,
            first_w,
            rest_w,
        );

        let end_metrics = style_metrics(&paragraph.end);
        let mut first_single = None;
        let mut lines_y = Vec::with_capacity(spans.len());
        let mut lines_m = Vec::with_capacity(spans.len());
        let mut height = 0.0f32;
        for (line_index, &(start, end)) in spans.iter().enumerate() {
            let from = if line_index == 0 { 0 } else { start };
            let mut m: Option<Metrics> = None;
            for item in &prepared.items {
                if item.end <= from || item.start >= end.max(from + 1) {
                    continue;
                }
                let Some(style) = prepared.styles.get(item.style) else {
                    continue;
                };
                let im = style_metrics(style);
                m = Some(m.map_or(im, |m| Metrics {
                    ascent: m.ascent.max(im.ascent),
                    descent: m.descent.max(im.descent),
                }));
            }
            let m = m.unwrap_or(end_metrics);
            let single = m.ascent + m.descent;
            first_single.get_or_insert(single);
            let line_height = match paragraph.line_spacing {
                Spacing::Percent(p) => single * p,
                Spacing::Points(p) => p,
            };
            height += line_height;
            lines_y.push((height - m.descent, line_index));
            lines_m.push(m);
        }
        let single = first_single.unwrap_or(end_metrics.ascent + end_metrics.descent);
        let amount = |s: Spacing| match s {
            Spacing::Percent(p) => single * p,
            Spacing::Points(p) => p,
        };
        if index > 0 || body.space_first_last {
            y += amount(paragraph.space_before);
        }

        for ((&(start, end), &(baseline, line_index)), m) in
            spans.iter().zip(&lines_y).zip(&lines_m)
        {
            let baseline = y + baseline;
            let trimmed = trim_end(&prepared.text, start, end);
            let line_w = width(&prefix, start, trimmed);
            let (line_x, avail) = if line_index == 0 {
                (text_first_x, right - text_first_x)
            } else {
                (paragraph.margin_left, right - paragraph.margin_left)
            };
            let is_last = line_index + 1 == spans.len();
            let slack = avail - line_w;
            let align = match (paragraph.rtl, paragraph.align) {
                (true, Align::Left) => Align::Right,
                (true, Align::Right) => Align::Left,
                (_, a) => a,
            };
            let (mut pen, gap_extra) = match align {
                Align::Left => (line_x, 0.0),
                Align::Center => (line_x + slack / 2.0, 0.0),
                Align::Right => (line_x + slack, 0.0),
                Align::Justified => {
                    let gaps = prepared
                        .text
                        .get(start..trimmed)
                        .map_or(0, |s| s.chars().filter(|c| *c == ' ').count());
                    if is_last || gaps == 0 || !body.wrap || slack <= 0.0 {
                        (line_x, 0.0)
                    } else {
                        (line_x, slack / gaps as f32)
                    }
                }
            };
            let baseline = top + baseline;
            if line_index == 0 && prepared.bullet_len > 0 {
                let mut bullet_pen = if paragraph.rtl {
                    inner_width - first_x - bullet_width
                } else {
                    first_x
                };
                let at = LinePlace {
                    origin_x: left,
                    baseline,
                    gap_extra: 0.0,
                };
                emit(
                    &prepared,
                    (0, prepared.bullet_len),
                    at,
                    &mut bullet_pen,
                    &mut runs,
                );
            }
            let line_end =
                if prepared.text.get(..end).is_some_and(|t| t.ends_with('\n')) && end > start {
                    end - 1
                } else {
                    end
                };
            let caret_from = start.max(prepared.bullet_len);
            let text_tail = prepared.text.get(caret_from..line_end).unwrap_or("");
            let mut chars_before = prepared
                .text
                .get(prepared.bullet_len..caret_from)
                .map_or(0, |t| t.chars().count());
            let mut stops = Vec::with_capacity(text_tail.len().saturating_add(1));
            let (pen_x, sign) = if paragraph.rtl {
                (left + inner_width - pen, -1.0)
            } else {
                (left + pen, 1.0)
            };
            stops.push((chars_before, pen_x));
            for (offset, ch) in text_tail.char_indices() {
                let after = caret_from + offset + ch.len_utf8();
                chars_before += 1;
                stops.push((
                    chars_before,
                    pen_x + sign * width(&prefix, caret_from, after),
                ));
            }
            if paragraph.rtl {
                let gaps = if gap_extra == 0.0 {
                    0.0
                } else {
                    prepared
                        .text
                        .get(start..trimmed)
                        .map_or(0, |s| s.chars().filter(|c| *c == ' ').count())
                        as f32
                };
                pen = inner_width - pen - line_w - gap_extra * gaps;
            }
            carets.push(CaretLine {
                paragraph: index,
                top: baseline - m.ascent,
                bottom: baseline + m.descent,
                stops,
            });
            let at = LinePlace {
                origin_x: left,
                baseline,
                gap_extra,
            };
            emit(&prepared, (start, trimmed), at, &mut pen, &mut runs);
            lines_total += 1;
        }
        y += height;
        if index + 1 < count || body.space_first_last {
            y += amount(paragraph.space_after);
        }
    }

    let offset = match body.anchor {
        Anchor::Top => 0.0,
        Anchor::Middle => (content_height - y) / 2.0,
        Anchor::Bottom => content_height - y,
    };
    if offset != 0.0 {
        for glyph in runs.iter_mut().flat_map(|r| r.glyphs.iter_mut()) {
            glyph.y += offset;
        }
        for line in runs.iter_mut().filter_map(|r| r.underline.as_mut()) {
            line.y += offset;
        }
        for line in runs.iter_mut().filter_map(|r| r.strike.as_mut()) {
            line.y += offset;
        }
        for mark in runs.iter_mut().filter_map(|r| r.highlight.as_mut()) {
            mark.top += offset;
            mark.bottom += offset;
        }
        for line in &mut carets {
            line.top += offset;
            line.bottom += offset;
        }
    }

    TextLayout {
        runs,
        content_height: y,
        lines: lines_total,
        substitutions: Vec::new(),
        missing_scripts: Vec::new(),
        carets,
        cjk_wanted,
    }
}

#[derive(Debug, Clone, Copy)]
struct LinePlace {
    origin_x: f32,
    baseline: f32,
    gap_extra: f32,
}

fn emit(
    prepared: &Prepared<'_>,
    span: (usize, usize),
    at: LinePlace,
    pen: &mut f32,
    out: &mut Vec<GlyphRun>,
) {
    let (from, to) = span;
    let pieces: Vec<&Item> = prepared
        .items
        .iter()
        .filter(|item| item.end > from && item.start < to)
        .collect();
    let levels: Vec<u8> = pieces.iter().map(|item| item.level).collect();
    let order = crate::slides::text::bidi::visual_order(&levels);
    for item in order.iter().filter_map(|&i| pieces.get(i).copied()) {
        let Some(style) = prepared.styles.get(item.style) else {
            continue;
        };
        let mut glyphs = Vec::new();
        let x_start = at.origin_x + *pen;
        let run_baseline = at.baseline - style.rise();
        let size = style.drawn_size();
        for g in item
            .glyphs
            .iter()
            .filter(|g| g.cluster >= from && g.cluster < to)
        {
            if item.face.is_some() {
                glyphs.push(Glyph {
                    id: g.id,
                    x: at.origin_x + *pen + g.x_offset,
                    y: run_baseline - g.y_offset,
                });
            }
            *pen += g.advance;
            if at.gap_extra != 0.0
                && prepared
                    .text
                    .get(g.cluster..)
                    .is_some_and(|s| s.starts_with(' '))
            {
                *pen += at.gap_extra;
            }
        }
        if let (Some(face), false) = (item.face, glyphs.is_empty()) {
            let underline = style.underline.map(|kind| {
                let (below, thickness) = underline_metrics(face, size);
                Underline {
                    kind,
                    x0: x_start,
                    x1: at.origin_x + *pen,
                    y: run_baseline + below,
                    thickness,
                }
            });
            let strike = style.strike.map(|kind| {
                let (above, thickness) = strike_metrics(face, size);
                Strikethrough {
                    kind,
                    x0: x_start,
                    x1: at.origin_x + *pen,
                    y: run_baseline - above,
                    thickness,
                }
            });
            let highlight = style.highlight.map(|color| {
                let m = metrics(face, style.size);
                Highlight {
                    color,
                    x0: x_start,
                    x1: at.origin_x + *pen,
                    top: at.baseline - m.ascent,
                    bottom: at.baseline + m.descent,
                }
            });
            out.push(GlyphRun {
                face,
                face_key: crate::slides::text::outline::face_key(face),
                size,
                color: style.color,
                synthetic_bold: item.synthetic_bold,
                glyphs,
                text: prepared
                    .text
                    .get(item.start.max(from)..item.end.min(to))
                    .unwrap_or_default()
                    .to_owned(),
                underline,
                highlight,
                strike,
            });
        }
    }
}

#[cfg(test)]
mod tests;
