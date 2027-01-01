use crate::slides::model::shape::ObjectId;
use crate::slides::model::text::{
    CharacterProperties, ParagraphProperties, StrikeType, TextBody, TextItem, UnderlineType,
};
use crate::slides::render::display::Affine;
use crate::slides::style::text::TextChain;
use crate::slides::text::CaretLine;
use crate::slides::transaction::{Attribute, Operation, body_length, locate, paragraph_start};

use crate::slides::wasm::{BridgeError, Viewer};

const EMU_PER_POINT: f64 = 12_700.0;

const SUPERSCRIPT: i32 = 30_000;
const SUBSCRIPT: i32 = -25_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Toggle {
    Bold,
    Italic,
    Underline,
    Strike,
    Superscript,
    Subscript,
}

impl Toggle {
    pub fn from_code(code: u32) -> Option<Self> {
        match code {
            0 => Some(Self::Bold),
            1 => Some(Self::Italic),
            2 => Some(Self::Underline),
            3 => Some(Self::Strike),
            4 => Some(Self::Superscript),
            5 => Some(Self::Subscript),
            _ => None,
        }
    }

    fn is_on(
        self,
        chain: Option<&TextChain<'_>>,
        run: Option<&CharacterProperties>,
        paragraph: Option<&ParagraphProperties>,
    ) -> bool {
        let own = run.and_then(|p| self.own(p));
        if let Some(v) = own {
            return v;
        }
        chain
            .and_then(|c| c.run(None, paragraph, |p| self.own(p)))
            .is_some_and(|r| r.value)
    }

    fn own(self, p: &CharacterProperties) -> Option<bool> {
        match self {
            Self::Bold => p.bold,
            Self::Italic => p.italic,
            Self::Underline => p.underline.map(|u| u != UnderlineType::None),
            Self::Strike => p.strike.map(|s| s != StrikeType::NoStrike),
            Self::Superscript => p.baseline.as_ref().map(|b| b.value().0 > 0),
            Self::Subscript => p.baseline.as_ref().map(|b| b.value().0 < 0),
        }
    }

    fn attribute(self, on: bool) -> Attribute {
        match self {
            Self::Bold => Attribute::Bold(Some(on)),
            Self::Italic => Attribute::Italic(Some(on)),
            Self::Underline => Attribute::Underline(Some(if on {
                UnderlineType::Sng
            } else {
                UnderlineType::None
            })),
            Self::Strike => Attribute::Strike(Some(if on {
                StrikeType::SngStrike
            } else {
                StrikeType::NoStrike
            })),
            Self::Superscript => Attribute::Baseline(Some(if on { SUPERSCRIPT } else { 0 })),
            Self::Subscript => Attribute::Baseline(Some(if on { SUBSCRIPT } else { 0 })),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    Home,
    End,
    Up,
    Down,
}

impl Move {
    pub fn from_code(code: u32) -> Option<Self> {
        match code {
            0 => Some(Self::Home),
            1 => Some(Self::End),
            2 => Some(Self::Up),
            3 => Some(Self::Down),
            _ => None,
        }
    }
}

fn invert(m: &Affine, x: f64, y: f64) -> Option<(f64, f64)> {
    let det = m.a * m.d - m.b * m.c;
    if !det.is_finite() || det.abs() < 1e-12 {
        return None;
    }
    let (x, y) = (x - m.e, y - m.f);
    Some(((m.d * x - m.c * y) / det, (m.a * y - m.b * x) / det))
}

fn body_stops(body: &TextBody, line: &CaretLine) -> Vec<(usize, f64)> {
    let base = paragraph_start(body, line.paragraph);
    line.stops
        .iter()
        .map(|&(o, x)| (base.saturating_add(o), f64::from(x)))
        .collect()
}

fn line_of(body: &TextBody, lines: &[CaretLine], offset: usize) -> Option<usize> {
    let (p, _) = locate(body, offset).ok()?;
    let mut found = None;
    for (index, line) in lines.iter().enumerate() {
        if line.paragraph != p {
            continue;
        }
        let stops = body_stops(body, line);
        if stops.first().is_some_and(|s| s.0 <= offset) {
            found = Some(index);
        }
    }
    found
}

fn x_at(stops: &[(usize, f64)], offset: usize) -> f64 {
    stops
        .iter()
        .find(|s| s.0 >= offset)
        .or(stops.last())
        .map_or(0.0, |s| s.1)
}

fn nearest(stops: &[(usize, f64)], x: f64) -> Option<usize> {
    stops
        .iter()
        .min_by(|a, b| (a.1 - x).abs().total_cmp(&(b.1 - x).abs()))
        .map(|s| s.0)
}

fn item_props(item: &TextItem) -> Option<&CharacterProperties> {
    match item {
        TextItem::Run(r) => r.properties.as_deref(),
        TextItem::Break(b) => b.properties.as_deref(),
        TextItem::Field(f) => f.properties.as_deref(),
        TextItem::Math(_) | TextItem::Retained(_) => None,
    }
}

pub(crate) fn paragraph_at(body: &TextBody, offset: usize) -> Option<&ParagraphProperties> {
    let (p, _) = locate(body, offset).ok()?;
    body.paragraphs.get(p)?.properties.as_deref()
}

pub(crate) fn props_at(body: &TextBody, offset: usize) -> Option<&CharacterProperties> {
    let (p, c) = locate(body, offset).ok()?;
    let paragraph = body.paragraphs.get(p)?;
    let mut acc = 0usize;
    let mut last = None;
    for item in &paragraph.items {
        let len = crate::slides::transaction::item_length(item);
        if len > 0 {
            if c < acc + len {
                return item_props(item);
            }
            last = Some(item);
        }
        acc += len;
    }
    match last {
        Some(item) => item_props(item),
        None => paragraph.end_properties.as_deref(),
    }
}

impl Viewer {
    pub(crate) fn body(&self, object: ObjectId) -> Result<&TextBody, BridgeError> {
        self.deck
            .parts()
            .get(object.part)
            .and_then(|p| p.node(object))
            .and_then(|n| n.text_body.as_deref())
            .ok_or(BridgeError::NoText)
    }

    fn caret_lines(
        &self,
        index: usize,
        object: ObjectId,
    ) -> Result<(Affine, Vec<CaretLine>), BridgeError> {
        self.deck
            .slide_text(index, Some(object))?
            .captured
            .ok_or(BridgeError::NoText)
    }

    pub fn text_length(&self, object: ObjectId) -> Result<usize, BridgeError> {
        Ok(body_length(self.body(object)?))
    }

    pub fn hit_text(
        &self,
        index: usize,
        x: f64,
        y: f64,
    ) -> Result<Option<(ObjectId, usize)>, BridgeError> {
        let text = self.deck.slide_text(index, None)?;
        for b in text.boxes.iter().rev() {
            let Some((lx, ly)) = invert(&b.transform, x, y) else {
                continue;
            };
            let (l, t, r, bottom) = b.rect;
            if lx < l.min(r) || lx > l.max(r) || ly < t.min(bottom) || ly > t.max(bottom) {
                continue;
            }
            return Ok(Some((b.object, self.offset_near(index, b.object, x, y)?)));
        }
        Ok(None)
    }

    pub fn offset_near(
        &self,
        index: usize,
        object: ObjectId,
        x: f64,
        y: f64,
    ) -> Result<usize, BridgeError> {
        let (m, lines) = self.caret_lines(index, object)?;
        let body = self.body(object)?;
        let Some((lx, ly)) = invert(&m, x, y) else {
            return Ok(0);
        };
        let (px, py) = (lx / EMU_PER_POINT, ly / EMU_PER_POINT);
        let distance = |l: &CaretLine| {
            let (t, b) = (f64::from(l.top), f64::from(l.bottom));
            if py < t {
                t - py
            } else if py > b {
                py - b
            } else {
                0.0
            }
        };
        let line = lines
            .iter()
            .min_by(|a, b| distance(a).total_cmp(&distance(b)));
        Ok(line
            .and_then(|l| nearest(&body_stops(body, l), px))
            .unwrap_or(0))
    }

    pub fn caret_rect(
        &self,
        index: usize,
        object: ObjectId,
        offset: usize,
    ) -> Result<[f64; 4], BridgeError> {
        let (m, lines) = self.caret_lines(index, object)?;
        let body = self.body(object)?;
        let line = line_of(body, &lines, offset)
            .and_then(|i| lines.get(i))
            .ok_or(BridgeError::NoText)?;
        let x = x_at(&body_stops(body, line), offset) * EMU_PER_POINT;
        let (x1, y1) = m.apply(x, f64::from(line.top) * EMU_PER_POINT);
        let (x2, y2) = m.apply(x, f64::from(line.bottom) * EMU_PER_POINT);
        Ok([x1, y1, x2, y2])
    }

    pub fn selection_rects(
        &self,
        index: usize,
        object: ObjectId,
        start: usize,
        end: usize,
    ) -> Result<Vec<f64>, BridgeError> {
        let (m, lines) = self.caret_lines(index, object)?;
        let body = self.body(object)?;
        let (start, end) = (start.min(end), start.max(end));
        let mut out = Vec::new();
        for line in &lines {
            let stops = body_stops(body, line);
            let (Some(first), Some(last)) = (stops.first(), stops.last()) else {
                continue;
            };
            let lo = start.max(first.0);
            let hi = end.min(last.0);
            let takes_break = end > last.0 && start <= last.0;
            if lo > hi || (lo == hi && !takes_break) {
                continue;
            }
            let x1 = x_at(&stops, lo) * EMU_PER_POINT;
            let mut x2 = x_at(&stops, hi) * EMU_PER_POINT;
            if takes_break {
                x2 += 4.0 * EMU_PER_POINT;
            }
            let (t, b) = (
                f64::from(line.top) * EMU_PER_POINT,
                f64::from(line.bottom) * EMU_PER_POINT,
            );
            for (x, y) in [(x1, t), (x2, t), (x2, b), (x1, b)] {
                let (sx, sy) = m.apply(x, y);
                out.extend([sx, sy]);
            }
        }
        Ok(out)
    }

    pub fn navigate(
        &self,
        index: usize,
        object: ObjectId,
        offset: usize,
        how: Move,
    ) -> Result<usize, BridgeError> {
        let (_, lines) = self.caret_lines(index, object)?;
        let body = self.body(object)?;
        let Some(at) = line_of(body, &lines, offset) else {
            return Ok(offset);
        };
        let stops = lines
            .get(at)
            .map(|l| body_stops(body, l))
            .unwrap_or_default();
        let target = match how {
            Move::Home => return Ok(stops.first().map_or(offset, |s| s.0)),
            Move::End => return Ok(stops.last().map_or(offset, |s| s.0)),
            Move::Up => at.checked_sub(1),
            Move::Down => Some(at + 1).filter(|&n| n < lines.len()),
        };
        let Some(line) = target.and_then(|t| lines.get(t)) else {
            return Ok(match how {
                Move::Up => 0,
                _ => body_length(body),
            });
        };
        let x = x_at(&stops, offset);
        Ok(nearest(&body_stops(body, line), x).unwrap_or(offset))
    }

    pub fn edit(&mut self, op: Operation, typing: bool) -> Result<bool, BridgeError> {
        let mark = match self.typing {
            Some(mark) if typing => mark,
            _ => self.history.undo_mark(),
        };
        let changed = self
            .history
            .apply(self.deck.parts_mut(), op)
            .map_err(BridgeError::Edit)?;
        if changed {
            self.reports.clear();
            if typing {
                self.history.group_since(mark);
                self.typing = Some(mark);
            } else {
                self.typing = None;
            }
        }
        Ok(changed)
    }

    pub fn toggle(
        &mut self,
        object: ObjectId,
        start: usize,
        end: usize,
        which: Toggle,
    ) -> Result<bool, BridgeError> {
        let (start, end) = (start.min(end), start.max(end));
        if start == end {
            return Ok(false);
        }
        let body = self.body(object)?;
        let chain = self.deck.text_chain(object);
        let on = !which.is_on(
            chain.as_ref(),
            props_at(body, start),
            paragraph_at(body, start),
        );
        self.edit(
            Operation::FormatRange {
                object,
                start,
                end,
                attribute: which.attribute(on),
            },
            false,
        )
    }

    pub fn format_state(&self, object: ObjectId, offset: usize) -> Result<u32, BridgeError> {
        let body = self.body(object)?;
        let at = offset.saturating_sub(1);
        let (p, para) = (props_at(body, at), paragraph_at(body, at));
        let chain = self.deck.text_chain(object);
        let on = |t: Toggle| u32::from(t.is_on(chain.as_ref(), p, para));
        Ok(on(Toggle::Bold)
            | on(Toggle::Italic) << 1
            | on(Toggle::Underline) << 2
            | on(Toggle::Strike) << 3
            | on(Toggle::Superscript) << 4
            | on(Toggle::Subscript) << 5)
    }

    pub fn break_typing(&mut self) {
        self.typing = None;
    }
}
