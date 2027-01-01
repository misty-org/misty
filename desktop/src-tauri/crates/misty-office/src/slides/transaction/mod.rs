use crate::slides::model::color::Color;
use crate::slides::model::drawing::ShapeProperties;
use crate::slides::model::fill::Fill;
use crate::slides::model::presentation::{Percentage, TextFont};
use crate::slides::model::shape::{ObjectId, ShapeNode, Transform};
use crate::slides::model::slide::{Background, MasterTextStyles, PartEntry, SlidePart, SlideParts};
use crate::slides::model::text::{
    Bullet, BulletFont, CharacterProperties, LineBreak, Paragraph, ParagraphProperties, StrikeType,
    TextAlign, TextBody, TextItem, TextListStyle, TextPoint, TextRun, TextSpacing, UnderlineType,
    Written,
};
use crate::slides::model::theme::{ColorScheme, FontScheme, ShapeStyle};
use crate::slides::model::timing::{SlideTiming, Slot};
use crate::slides::model::transition::SlideTransition;

mod design;
pub use design::{Document, MAX_SLIDE_SIZE, MIN_SLIDE_SIZE, SectionMark};
mod review;
pub mod rich;
pub use review::Review;

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum TxnError {
    NoSuchObject(ObjectId),
    NoParent(ObjectId),
    NoText(ObjectId),
    OutOfRange { offset: usize, length: usize },
    EmptyBody(ObjectId),
    NoDesign,
    BadSlideSize { cx: i64, cy: i64 },
    NoSuchSlide(usize),
    BadPart(u32),
    Timing(u32),
    NoTarget(u32),
    NoTable(ObjectId),
    TableShape,
    NoChart(String),
    NoReview,
}

impl TxnError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::NoSuchObject(_) => "SLIDES-TXN-0001",
            Self::NoParent(_) => "SLIDES-TXN-0002",
            Self::NoText(_) => "SLIDES-TXN-0003",
            Self::OutOfRange { .. } => "SLIDES-TXN-0004",
            Self::EmptyBody(_) => "SLIDES-TXN-0005",
            Self::NoDesign => "SLIDES-TXN-0010",
            Self::BadSlideSize { .. } => "SLIDES-TXN-0011",
            Self::NoSuchSlide(_) => "SLIDES-TXN-0006",
            Self::BadPart(_) => "SLIDES-TXN-0007",
            Self::Timing(_) => "SLIDES-TXN-0008",
            Self::NoTarget(_) => "SLIDES-TXN-0009",
            Self::NoTable(_) => "SLIDES-TXN-0012",
            Self::TableShape => "SLIDES-TXN-0013",
            Self::NoChart(_) => "SLIDES-TXN-0014",
            Self::NoReview => "SLIDES-TXN-0016",
        }
    }
}

impl core::fmt::Display for TxnError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::NoSuchObject(id) => write!(
                f,
                "[{}] no shape {} in part {}",
                self.code(),
                id.node,
                id.part
            ),
            Self::NoParent(id) => write!(
                f,
                "[{}] shape {} in part {} has no parent to change",
                self.code(),
                id.node,
                id.part
            ),
            Self::NoText(id) => write!(
                f,
                "[{}] shape {} in part {} has no text body",
                self.code(),
                id.node,
                id.part
            ),
            Self::OutOfRange { offset, length } => write!(
                f,
                "[{}] offset {offset} is past the body's {length} characters",
                self.code()
            ),
            Self::EmptyBody(id) => write!(
                f,
                "[{}] shape {} in part {} would be left with no paragraph",
                self.code(),
                id.node,
                id.part
            ),
            Self::NoDesign => write!(
                f,
                "[{}] no theme or slide size to change in this document",
                self.code()
            ),
            Self::BadSlideSize { cx, cy } => write!(
                f,
                "[{}] a slide of {cx} by {cy} EMU is outside 914400 to 51206400",
                self.code()
            ),
            Self::NoSuchSlide(index) => {
                write!(f, "[{}] no slide at place {index}", self.code())
            }
            Self::BadPart(ordinal) => write!(
                f,
                "[{}] part {ordinal} cannot be added or dropped there",
                self.code()
            ),
            Self::Timing(ordinal) => write!(
                f,
                "[{}] the animations of part {ordinal} are not in a form this build edits yet",
                self.code()
            ),
            Self::NoTarget(spid) => {
                write!(f, "[{}] no shape on the slide has id {spid}", self.code())
            }
            Self::NoTable(id) => write!(
                f,
                "[{}] shape {} in part {} holds no table",
                self.code(),
                id.node,
                id.part
            ),
            Self::TableShape => write!(
                f,
                "[{}] the table cannot take that row or column edit",
                self.code()
            ),
            Self::NoChart(_) => write!(f, "[{}] no such chart part", self.code()),
            Self::NoReview => write!(f, "[{}] this document holds no comments", self.code()),
        }
    }
}

impl std::error::Error for TxnError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Attribute {
    Bold(Option<bool>),
    Italic(Option<bool>),
    Underline(Option<UnderlineType>),
    Size(Option<i32>),
    Latin(Option<Box<TextFont>>),
    Fill(Option<Fill>),
    Highlight(Option<Color>),
    Strike(Option<StrikeType>),
    Baseline(Option<i32>),
    Spacing(Option<i32>),
    Clear,
}

impl Attribute {
    fn set(&self, p: &mut CharacterProperties) {
        match self {
            Self::Bold(v) => p.bold = *v,
            Self::Italic(v) => p.italic = *v,
            Self::Underline(v) => p.underline = *v,
            Self::Size(v) => p.size = *v,
            Self::Latin(v) => p.latin.clone_from(v),
            Self::Fill(v) => p.fill.clone_from(v),
            Self::Highlight(v) => p.highlight = v.clone().map(Some),
            Self::Strike(v) => p.strike = *v,
            Self::Baseline(v) => p.baseline = v.map(|b| Written::new(Percentage(b))),
            Self::Spacing(v) => p.spacing = v.map(|s| Written::new(TextPoint(s))),
            Self::Clear => {
                *p = CharacterProperties {
                    lang: p.lang.take(),
                    alt_lang: p.alt_lang.take(),
                    dirty: p.dirty,
                    error: p.error,
                    no_proof: p.no_proof,
                    smart_tag_clean: p.smart_tag_clean,
                    smart_tag_id: p.smart_tag_id,
                    bookmark: p.bookmark.take(),
                    hyperlink_click: p.hyperlink_click.take(),
                    hyperlink_mouse_over: p.hyperlink_mouse_over.take(),
                    ..CharacterProperties::default()
                };
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ParagraphChange {
    Align(Option<TextAlign>),
    Bullet(Option<Bullet>, Option<BulletFont>),
    Indent {
        margin_left: Option<i32>,
        indent: Option<i32>,
    },
    Level(Option<u8>),
    MarginLeft(Option<i32>),
    LineSpacing(Option<TextSpacing>),
}

impl ParagraphChange {
    fn set(&self, p: &mut ParagraphProperties) {
        match self {
            Self::Align(v) => p.align = *v,
            Self::Bullet(b, f) => {
                p.bullet.clone_from(b);
                p.bullet_font.clone_from(f);
            }
            Self::Indent {
                margin_left,
                indent,
            } => {
                p.margin_left = *margin_left;
                p.indent = *indent;
            }
            Self::Level(v) => p.level = *v,
            Self::MarginLeft(v) => p.margin_left = *v,
            Self::LineSpacing(v) => p.line_spacing.clone_from(v),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Operation {
    SetTransform {
        node: ObjectId,
        transform: Option<Transform>,
    },
    SetLook {
        node: ObjectId,
        properties: Box<ShapeProperties>,
        style: Option<Box<ShapeStyle>>,
    },
    SetSections {
        sections: Vec<design::SectionMark>,
    },
    SetLink {
        node: ObjectId,
        link: Option<Box<crate::slides::model::shape::Hyperlink>>,
    },
    DeleteNode {
        node: ObjectId,
    },
    InsertNode {
        parent: ObjectId,
        index: usize,
        node: Box<ShapeNode>,
    },
    InsertText {
        object: ObjectId,
        at: usize,
        text: String,
    },
    InsertRun {
        object: ObjectId,
        at: usize,
        text: String,
        properties: Option<Box<CharacterProperties>>,
    },
    DeleteRange {
        object: ObjectId,
        start: usize,
        end: usize,
    },
    FormatRange {
        object: ObjectId,
        start: usize,
        end: usize,
        attribute: Attribute,
    },
    FormatParagraphs {
        object: ObjectId,
        first: usize,
        count: usize,
        change: ParagraphChange,
    },
    Restore {
        object: ObjectId,
        first: usize,
        count: usize,
        paragraphs: Vec<Paragraph>,
    },
    SetColorScheme {
        master: u32,
        scheme: Option<Box<ColorScheme>>,
    },
    SetFontScheme {
        master: u32,
        scheme: Option<Box<FontScheme>>,
    },
    SetSlideSize {
        cx: i64,
        cy: i64,
    },
    SetBackground {
        part: u32,
        background: Option<Box<Background>>,
    },
    SetTextStyles {
        master: u32,
        styles: Option<Box<MasterTextStyles>>,
    },
    SetListStyle {
        object: ObjectId,
        list_style: Option<Box<TextListStyle>>,
    },
    AddPart {
        entry: Box<PartEntry>,
        part: Box<SlidePart>,
    },
    DropPart {
        ordinal: u32,
    },
    InsertSlide {
        index: usize,
        ordinal: u32,
    },
    RemoveSlide {
        index: usize,
    },
    MoveSlide {
        from: usize,
        to: usize,
    },
    SetSlideShow {
        ordinal: u32,
        show: Option<bool>,
    },
    SetSlideLayout {
        ordinal: u32,
        layout: u32,
    },
    SetTransition {
        ordinal: u32,
        transition: Option<Slot<SlideTransition>>,
    },
    SetTiming {
        ordinal: u32,
        timing: Option<Slot<SlideTiming>>,
    },
    AddEffect {
        ordinal: u32,
        index: usize,
        effect: NewEffect,
    },
    RemoveEffect {
        ordinal: u32,
        index: usize,
    },
    MoveEffect {
        ordinal: u32,
        from: usize,
        to: usize,
    },
    SetEffect {
        ordinal: u32,
        index: usize,
        effect: NewEffect,
    },
    SetEffectStart {
        ordinal: u32,
        index: usize,
        start: EffectStart,
    },
    SetTable {
        node: ObjectId,
        table: Option<Box<crate::slides::model::table::Table>>,
    },
    SetChart {
        part: String,
        chart: Box<crate::slides::model::chart::ChartPart>,
    },
    SetComments {
        ordinal: u32,
        comments: Option<Box<crate::slides::model::comment::ThreadedCommentList>>,
    },
    SetAuthors {
        authors: Option<Box<crate::slides::model::comment::AuthorList>>,
    },
    SetNotes {
        ordinal: u32,
        notes: Option<u32>,
    },
    SetNonVisual {
        node: ObjectId,
        non_visual: Option<Box<crate::slides::model::shape::NonVisualDrawing>>,
    },
    SetDocumentProperties {
        properties: Box<crate::slides::model::properties::DocumentProperties>,
    },
    Batch(Vec<Operation>),
}

impl Operation {
    pub fn object(&self) -> Option<ObjectId> {
        match self {
            Self::SetTransform { node, .. }
            | Self::SetLook { node, .. }
            | Self::SetLink { node, .. }
            | Self::DeleteNode { node } => Some(*node),
            Self::InsertNode { node, .. } => Some(node.id),
            Self::InsertText { object, .. }
            | Self::InsertRun { object, .. }
            | Self::DeleteRange { object, .. }
            | Self::FormatRange { object, .. }
            | Self::FormatParagraphs { object, .. }
            | Self::Restore { object, .. }
            | Self::SetListStyle { object, .. } => Some(*object),
            Self::SetTable { node, .. } | Self::SetNonVisual { node, .. } => Some(*node),
            Self::SetChart { .. }
            | Self::SetAuthors { .. }
            | Self::SetDocumentProperties { .. } => None,
            Self::SetComments { .. } | Self::SetNotes { .. } => None,
            Self::SetColorScheme { .. }
            | Self::SetFontScheme { .. }
            | Self::SetSlideSize { .. }
            | Self::SetSections { .. }
            | Self::SetBackground { .. }
            | Self::SetTextStyles { .. } => None,
            Self::Batch(ops) => ops.iter().find_map(Operation::object),
            Self::AddPart { .. }
            | Self::DropPart { .. }
            | Self::InsertSlide { .. }
            | Self::RemoveSlide { .. }
            | Self::MoveSlide { .. }
            | Self::SetSlideShow { .. }
            | Self::SetSlideLayout { .. }
            | Self::SetTransition { .. }
            | Self::SetTiming { .. }
            | Self::AddEffect { .. }
            | Self::RemoveEffect { .. }
            | Self::MoveEffect { .. }
            | Self::SetEffect { .. }
            | Self::SetEffectStart { .. } => None,
        }
    }

    pub fn part(&self) -> Option<u32> {
        match self {
            Self::SetBackground { part, .. } => Some(*part),
            Self::SetTextStyles { master, .. } => Some(*master),
            Self::SetSlideShow { ordinal, .. }
            | Self::SetSlideLayout { ordinal, .. }
            | Self::InsertSlide { ordinal, .. }
            | Self::SetTransition { ordinal, .. }
            | Self::SetTiming { ordinal, .. }
            | Self::AddEffect { ordinal, .. }
            | Self::RemoveEffect { ordinal, .. }
            | Self::MoveEffect { ordinal, .. }
            | Self::SetEffect { ordinal, .. }
            | Self::SetEffectStart { ordinal, .. }
            | Self::SetComments { ordinal, .. }
            | Self::SetNotes { ordinal, .. } => Some(*ordinal),
            Self::Batch(ops) => ops.iter().find_map(Operation::part),
            _ => self.object().map(|o| o.part),
        }
    }

    pub fn is_deck_wide(&self) -> bool {
        match self {
            Self::SetColorScheme { .. }
            | Self::SetFontScheme { .. }
            | Self::SetSlideSize { .. }
            | Self::SetTextStyles { .. } => true,
            Self::Batch(ops) => ops.iter().any(Operation::is_deck_wide),
            _ => false,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::SetTransform { .. } => "Move",
            Self::SetLook { .. } => "Format Shape",
            Self::SetLink { .. } => "Link",
            Self::DeleteNode { .. } => "Delete",
            Self::InsertNode { .. } => "Insert",
            Self::InsertText { .. } | Self::InsertRun { .. } => "Typing",
            Self::DeleteRange { .. } => "Delete",
            Self::FormatRange { .. } | Self::FormatParagraphs { .. } => "Format",
            Self::Restore { .. } => "Edit",
            Self::SetTable { .. } => "Table",
            Self::SetChart { .. } => "Chart Data",
            Self::SetDocumentProperties { .. } => "Properties",
            Self::SetColorScheme { .. } | Self::SetFontScheme { .. } => "Theme",
            Self::SetSlideSize { .. } => "Slide Size",
            Self::SetSections { .. } => "Section",
            Self::SetBackground { .. } => "Background",
            Self::SetTextStyles { .. } | Self::SetListStyle { .. } => "Format",
            Self::AddPart { .. } | Self::InsertSlide { .. } => "New Slide",
            Self::DropPart { .. } | Self::RemoveSlide { .. } => "Delete Slide",
            Self::MoveSlide { .. } => "Move Slide",
            Self::SetSlideShow { .. } => "Hide Slide",
            Self::SetSlideLayout { .. } => "Layout",
            Self::SetTransition { .. } => "Transition",
            Self::SetTiming { .. }
            | Self::AddEffect { .. }
            | Self::SetEffect { .. }
            | Self::SetEffectStart { .. } => "Animation",
            Self::RemoveEffect { .. } => "Remove Animation",
            Self::MoveEffect { .. } => "Reorder Animations",
            Self::SetComments { .. } | Self::SetAuthors { .. } => "Comment",
            Self::SetNotes { .. } => "Notes",
            Self::SetNonVisual { .. } => "Selection Pane",
            Self::Batch(ops) => ops.first().map_or("Edit", Operation::label),
        }
    }
}

pub fn item_length(item: &TextItem) -> usize {
    match item {
        TextItem::Run(r) => r.text.as_deref().map_or(0, |t| t.chars().count()),
        TextItem::Break(_) => 1,
        TextItem::Field(f) => f.text.as_deref().map_or(0, |t| t.chars().count()),
        TextItem::Math(_) | TextItem::Retained(_) => 0,
    }
}

pub fn paragraph_length(p: &Paragraph) -> usize {
    p.items
        .iter()
        .map(item_length)
        .fold(0, usize::saturating_add)
}

pub fn body_length(body: &TextBody) -> usize {
    body.paragraphs
        .iter()
        .map(paragraph_length)
        .fold(0usize, usize::saturating_add)
        .saturating_add(body.paragraphs.len().saturating_sub(1))
}

pub fn locate(body: &TextBody, offset: usize) -> Result<(usize, usize), TxnError> {
    let mut left = offset;
    for (index, p) in body.paragraphs.iter().enumerate() {
        let len = paragraph_length(p);
        if left <= len {
            return Ok((index, left));
        }
        left = left.saturating_sub(len.saturating_add(1));
    }
    Err(TxnError::OutOfRange {
        offset,
        length: body_length(body),
    })
}

pub fn paragraph_start(body: &TextBody, index: usize) -> usize {
    body.paragraphs
        .iter()
        .take(index)
        .map(|p| paragraph_length(p).saturating_add(1))
        .fold(0, usize::saturating_add)
}

fn body_mut(parts: &mut SlideParts, object: ObjectId) -> Result<&mut TextBody, TxnError> {
    let node = parts
        .get_mut(object.part)
        .and_then(|p| p.node_mut(object))
        .ok_or(TxnError::NoSuchObject(object))?;
    node.text_body
        .as_deref_mut()
        .ok_or(TxnError::NoText(object))
}

pub(crate) fn properties_of(item: &TextItem) -> Option<&CharacterProperties> {
    match item {
        TextItem::Run(r) => r.properties.as_deref(),
        TextItem::Break(b) => b.properties.as_deref(),
        TextItem::Field(f) => f.properties.as_deref(),
        TextItem::Math(_) | TextItem::Retained(_) => None,
    }
}

fn split_chars(text: &str, at: usize) -> (String, String) {
    let byte = text.char_indices().nth(at).map_or(text.len(), |(b, _)| b);
    let (a, b) = text.split_at(byte);
    (a.to_owned(), b.to_owned())
}

fn split_at(items: &mut Vec<TextItem>, c: usize) -> usize {
    let mut acc = 0usize;
    for index in 0..items.len() {
        if acc == c {
            return index;
        }
        let Some(item) = items.get(index) else { break };
        let len = item_length(item);
        let end = acc.saturating_add(len);
        if c < end {
            if let Some(TextItem::Run(run)) = items.get(index) {
                let (left, right) = split_chars(run.text.as_deref().unwrap_or(""), c - acc);
                let mut tail = run.clone();
                tail.text = Some(right);
                if let Some(TextItem::Run(run)) = items.get_mut(index) {
                    run.text = Some(left);
                }
                items.insert(index.saturating_add(1), TextItem::Run(tail));
            }
            return index.saturating_add(1);
        }
        acc = end;
    }
    items.len()
}

fn typing_properties(p: &Paragraph, c: usize) -> Option<Box<CharacterProperties>> {
    let mut acc = 0usize;
    let mut before = None;
    let mut after = None;
    for item in &p.items {
        let len = item_length(item);
        let has = matches!(
            item,
            TextItem::Run(_) | TextItem::Break(_) | TextItem::Field(_)
        );
        if has && acc < c {
            before = Some(properties_of(item).cloned());
        }
        if has && acc >= c && after.is_none() {
            after = Some(properties_of(item).cloned());
        }
        acc = acc.saturating_add(len);
    }
    before
        .or(after)
        .unwrap_or_else(|| p.end_properties.as_deref().cloned())
        .map(Box::new)
}

fn insert_plain(p: &mut Paragraph, c: usize, text: &str) {
    if text.is_empty() {
        return;
    }
    let mut acc = 0usize;
    let mut target: Option<(usize, usize)> = None;
    for (index, item) in p.items.iter().enumerate() {
        let len = item_length(item);
        if let TextItem::Run(_) = item {
            if acc < c && c <= acc.saturating_add(len) {
                target = Some((index, c - acc));
                break;
            }
            if acc == c && target.is_none() {
                target = Some((index, 0));
            }
        }
        acc = acc.saturating_add(len);
        if acc > c {
            break;
        }
    }
    if let Some((index, at)) = target
        && let Some(TextItem::Run(run)) = p.items.get_mut(index)
    {
        let (left, right) = split_chars(run.text.as_deref().unwrap_or(""), at);
        run.text = Some(format!("{left}{text}{right}"));
        return;
    }
    let properties = typing_properties(p, c);
    let index = split_at(&mut p.items, c);
    p.items.insert(
        index,
        TextItem::Run(TextRun {
            properties,
            text: Some(text.to_owned()),
        }),
    );
}

fn insert_plain_as(
    p: &mut Paragraph,
    c: usize,
    text: &str,
    properties: &Option<Box<CharacterProperties>>,
) {
    if text.is_empty() {
        return;
    }
    let mut acc = 0usize;
    let mut target: Option<(usize, usize)> = None;
    for (index, item) in p.items.iter().enumerate() {
        let len = item_length(item);
        if let TextItem::Run(run) = item
            && run.properties == *properties
        {
            if acc < c && c <= acc.saturating_add(len) {
                target = Some((index, c - acc));
                break;
            }
            if acc == c && target.is_none() {
                target = Some((index, 0));
            }
        }
        acc = acc.saturating_add(len);
        if acc > c {
            break;
        }
    }
    if let Some((index, at)) = target
        && let Some(TextItem::Run(run)) = p.items.get_mut(index)
    {
        let (left, right) = split_chars(run.text.as_deref().unwrap_or(""), at);
        run.text = Some(format!("{left}{text}{right}"));
        return;
    }
    let index = split_at(&mut p.items, c);
    p.items.insert(
        index,
        TextItem::Run(TextRun {
            properties: properties.clone(),
            text: Some(text.to_owned()),
        }),
    );
}

fn insert_break(p: &mut Paragraph, c: usize, given: Option<&Option<Box<CharacterProperties>>>) {
    let properties = match given {
        Some(p) => p.clone(),
        None => typing_properties(p, c),
    };
    let index = split_at(&mut p.items, c);
    p.items
        .insert(index, TextItem::Break(LineBreak { properties }));
}

fn split_paragraph(p: &mut Paragraph, c: usize) -> Paragraph {
    let index = split_at(&mut p.items, c);
    let tail = p.items.split_off(index);
    Paragraph {
        properties: p.properties.clone(),
        items: tail,
        end_properties: p.end_properties.clone(),
    }
}

pub(crate) fn keep_char(ch: char) -> bool {
    !(ch.is_control() && ch != '\t' || matches!(ch, '\u{FFFE}' | '\u{FFFF}'))
}

type Place = (usize, usize);

type Applied = (Operation, bool);

fn apply_insert(
    body: &mut TextBody,
    object: ObjectId,
    at: usize,
    text: &str,
    given: Option<&Option<Box<CharacterProperties>>>,
) -> Result<Applied, TxnError> {
    let (first, c) = locate(body, at)?;
    let Some(before) = body.paragraphs.get(first).cloned() else {
        return Err(TxnError::OutOfRange {
            offset: at,
            length: body_length(body),
        });
    };
    let mut current = first;
    let mut c = c;
    let mut pending = String::new();
    let flush = |body: &mut TextBody, current: usize, c: &mut usize, pending: &mut String| {
        if let Some(p) = body.paragraphs.get_mut(current) {
            match given {
                Some(properties) => insert_plain_as(p, *c, pending, properties),
                None => insert_plain(p, *c, pending),
            }
            *c = c.saturating_add(pending.chars().count());
        }
        pending.clear();
    };
    for ch in text.chars() {
        match ch {
            '\n' => {
                flush(body, current, &mut c, &mut pending);
                let Some(p) = body.paragraphs.get_mut(current) else {
                    break;
                };
                let tail = split_paragraph(p, c);
                current = current.saturating_add(1);
                body.paragraphs.insert(current, tail);
                c = 0;
            }
            '\u{b}' => {
                flush(body, current, &mut c, &mut pending);
                if let Some(p) = body.paragraphs.get_mut(current) {
                    insert_break(p, c, given);
                    c = c.saturating_add(1);
                }
            }
            ch if keep_char(ch) => pending.push(ch),
            _ => {}
        }
    }
    flush(body, current, &mut c, &mut pending);
    let count = current - first + 1;
    let changed = count != 1 || body.paragraphs.get(first) != Some(&before);
    Ok((
        Operation::Restore {
            object,
            first,
            count,
            paragraphs: vec![before],
        },
        changed,
    ))
}

fn bound(body: &mut TextBody, start: usize, end: usize) -> Result<(Place, Place), TxnError> {
    let length = body_length(body);
    if start > end || end > length {
        return Err(TxnError::OutOfRange {
            offset: end.max(start),
            length,
        });
    }
    let (p0, c0) = locate(body, start)?;
    let (p1, c1) = locate(body, end)?;
    let i0 = body
        .paragraphs
        .get_mut(p0)
        .map_or(0, |p| split_at(&mut p.items, c0));
    let i1 = body
        .paragraphs
        .get_mut(p1)
        .map_or(0, |p| split_at(&mut p.items, c1));
    Ok(((p0, i0), (p1, i1)))
}

fn apply_delete(
    body: &mut TextBody,
    object: ObjectId,
    start: usize,
    end: usize,
) -> Result<Applied, TxnError> {
    let length = body_length(body);
    if start > end || end > length {
        return Err(TxnError::OutOfRange {
            offset: end.max(start),
            length,
        });
    }
    let (p0, _) = locate(body, start)?;
    let (p1, _) = locate(body, end)?;
    let before: Vec<Paragraph> = body.paragraphs.get(p0..=p1).unwrap_or_default().to_vec();
    if start == end {
        return Ok((
            Operation::Restore {
                object,
                first: p0,
                count: 1,
                paragraphs: before,
            },
            false,
        ));
    }
    let ((p0, i0), (p1, i1)) = bound(body, start, end)?;
    let keep = |item: &TextItem| matches!(item, TextItem::Retained(_));
    if p0 == p1 {
        if let Some(p) = body.paragraphs.get_mut(p0) {
            let removed: Vec<TextItem> = p.items.drain(i0..i1.max(i0)).collect();
            let kept: Vec<TextItem> = removed.into_iter().filter(keep).collect();
            for (n, item) in kept.into_iter().enumerate() {
                p.items.insert(i0.saturating_add(n), item);
            }
        }
    } else {
        let last = body.paragraphs.get(p1).cloned().unwrap_or_default();
        let mut kept: Vec<TextItem> = Vec::new();
        for p in body
            .paragraphs
            .get(p0.saturating_add(1)..p1)
            .unwrap_or_default()
        {
            kept.extend(p.items.iter().filter(|i| keep(i)).cloned());
        }
        kept.extend(last.items.iter().take(i1).filter(|i| keep(i)).cloned());
        if let Some(p) = body.paragraphs.get_mut(p0) {
            let tail: Vec<TextItem> = p.items.split_off(i0.min(p.items.len()));
            p.items.extend(tail.into_iter().filter(keep));
            p.items.extend(kept);
            p.items.extend(last.items.into_iter().skip(i1));
            p.end_properties = last.end_properties;
        }
        body.paragraphs.drain(p0.saturating_add(1)..=p1);
    }
    let changed = body.paragraphs.get(p0) != before.first() || before.len() != 1;
    Ok((
        Operation::Restore {
            object,
            first: p0,
            count: 1,
            paragraphs: before,
        },
        changed,
    ))
}

fn apply_format(
    body: &mut TextBody,
    object: ObjectId,
    start: usize,
    end: usize,
    attribute: &Attribute,
) -> Result<Applied, TxnError> {
    let length = body_length(body);
    if start > end || end > length {
        return Err(TxnError::OutOfRange {
            offset: end.max(start),
            length,
        });
    }
    let (p0, _) = locate(body, start)?;
    let (p1, _) = locate(body, end)?;
    let before: Vec<Paragraph> = body.paragraphs.get(p0..=p1).unwrap_or_default().to_vec();
    if start < end {
        let ((p0, i0), (p1, i1)) = bound(body, start, end)?;
        for index in p0..=p1 {
            let Some(p) = body.paragraphs.get_mut(index) else {
                continue;
            };
            let from = if index == p0 { i0 } else { 0 };
            let to = if index == p1 { i1 } else { p.items.len() };
            for item in p.items.iter_mut().take(to).skip(from) {
                let slot = match item {
                    TextItem::Run(r) => &mut r.properties,
                    TextItem::Break(b) => &mut b.properties,
                    TextItem::Field(f) => &mut f.properties,
                    TextItem::Math(_) | TextItem::Retained(_) => continue,
                };
                attribute.set(slot.get_or_insert_with(Box::default));
            }
        }
    }
    let changed = body.paragraphs.get(p0..=p1) != Some(before.as_slice());
    Ok((
        Operation::Restore {
            object,
            first: p0,
            count: before.len(),
            paragraphs: before,
        },
        changed,
    ))
}

fn apply_paragraphs(
    body: &mut TextBody,
    object: ObjectId,
    first: usize,
    count: usize,
    change: &ParagraphChange,
) -> Result<Applied, TxnError> {
    let len = body.paragraphs.len();
    let end = first
        .checked_add(count)
        .filter(|&e| e <= len && count > 0)
        .ok_or(TxnError::OutOfRange {
            offset: first.saturating_add(count),
            length: len,
        })?;
    let before: Vec<Paragraph> = body.paragraphs.get(first..end).unwrap_or_default().to_vec();
    for p in body.paragraphs.get_mut(first..end).unwrap_or_default() {
        let had = p.properties.is_some();
        let props = p.properties.get_or_insert_with(Box::default);
        change.set(props);
        if !had && **props == ParagraphProperties::default() {
            p.properties = None;
        }
    }
    let changed = body.paragraphs.get(first..end) != Some(before.as_slice());
    Ok((
        Operation::Restore {
            object,
            first,
            count,
            paragraphs: before,
        },
        changed,
    ))
}

fn apply_restore(
    body: &mut TextBody,
    object: ObjectId,
    first: usize,
    count: usize,
    paragraphs: Vec<Paragraph>,
) -> Result<Applied, TxnError> {
    let len = body.paragraphs.len();
    let end = first
        .checked_add(count)
        .filter(|&e| e <= len)
        .ok_or(TxnError::OutOfRange {
            offset: first.saturating_add(count),
            length: len,
        })?;
    if len - count + paragraphs.len() == 0 {
        return Err(TxnError::EmptyBody(object));
    }
    let new_count = paragraphs.len();
    let old: Vec<Paragraph> = body.paragraphs.splice(first..end, paragraphs).collect();
    let changed = body.paragraphs.get(first..first + new_count) != Some(old.as_slice());
    Ok((
        Operation::Restore {
            object,
            first,
            count: new_count,
            paragraphs: old,
        },
        changed,
    ))
}

fn root_mut(parts: &mut SlideParts, part: u32) -> Option<&mut ShapeNode> {
    parts.get_mut(part)?.shape_tree_mut()
}

fn parent_of(root: &mut ShapeNode, id: ObjectId) -> Option<(&mut ShapeNode, usize)> {
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if let Some(at) = node.children.iter().position(|c| c.id == id) {
            return Some((node, at));
        }
        stack.extend(node.children.iter_mut());
    }
    None
}

pub(crate) fn apply_inner<D: Document + ?Sized>(
    doc: &mut D,
    op: Operation,
) -> Result<Applied, TxnError> {
    if let Some(applied) = design::apply_design(doc, &op)? {
        return Ok(applied);
    }
    if let Some(applied) = rich::apply_rich(doc, &op)? {
        return Ok(applied);
    }
    if let Some(applied) = review::apply_review(doc, &op)? {
        return Ok(applied);
    }
    let parts = doc.parts_mut();
    match op {
        Operation::SetTransform { node, transform } => {
            let shape = parts
                .get_mut(node.part)
                .and_then(|p| p.node_mut(node))
                .ok_or(TxnError::NoSuchObject(node))?;
            let changed = shape.transform != transform;
            let before = core::mem::replace(&mut shape.transform, transform);
            Ok((
                Operation::SetTransform {
                    node,
                    transform: before,
                },
                changed,
            ))
        }
        Operation::SetLink { node, link } => {
            let shape = parts
                .get_mut(node.part)
                .and_then(|p| p.node_mut(node))
                .ok_or(TxnError::NoSuchObject(node))?;
            let nv = shape
                .non_visual
                .as_mut()
                .ok_or(TxnError::NoSuchObject(node))?;
            let link = link.map(|l| *l);
            let changed = nv.hyperlink_click != link;
            let before = core::mem::replace(&mut nv.hyperlink_click, link);
            Ok((
                Operation::SetLink {
                    node,
                    link: before.map(Box::new),
                },
                changed,
            ))
        }
        Operation::SetLook {
            node,
            properties,
            style,
        } => {
            let shape = parts
                .get_mut(node.part)
                .and_then(|p| p.node_mut(node))
                .ok_or(TxnError::NoSuchObject(node))?;
            let changed = shape.properties != *properties || shape.style != style;
            let before = core::mem::replace(&mut shape.properties, *properties);
            let before_style = core::mem::replace(&mut shape.style, style);
            Ok((
                Operation::SetLook {
                    node,
                    properties: Box::new(before),
                    style: before_style,
                },
                changed,
            ))
        }
        Operation::DeleteNode { node } => {
            let root = root_mut(parts, node.part).ok_or(TxnError::NoSuchObject(node))?;
            if root.id == node {
                return Err(TxnError::NoParent(node));
            }
            let (parent, index) = parent_of(root, node).ok_or(TxnError::NoSuchObject(node))?;
            let removed = parent.children.remove(index);
            Ok((
                Operation::InsertNode {
                    parent: parent.id,
                    index,
                    node: Box::new(removed),
                },
                true,
            ))
        }
        Operation::InsertNode {
            parent,
            index,
            node,
        } => {
            let root = root_mut(parts, parent.part).ok_or(TxnError::NoParent(parent))?;
            let holder = root.find_mut(parent).ok_or(TxnError::NoParent(parent))?;
            let at = index.min(holder.children.len());
            let id = node.id;
            holder.children.insert(at, *node);
            Ok((Operation::DeleteNode { node: id }, true))
        }
        Operation::InsertText { object, at, text } => {
            apply_insert(body_mut(parts, object)?, object, at, &text, None)
        }
        Operation::InsertRun {
            object,
            at,
            text,
            properties,
        } => apply_insert(
            body_mut(parts, object)?,
            object,
            at,
            &text,
            Some(&properties),
        ),
        Operation::DeleteRange { object, start, end } => {
            apply_delete(body_mut(parts, object)?, object, start, end)
        }
        Operation::FormatRange {
            object,
            start,
            end,
            attribute,
        } => apply_format(body_mut(parts, object)?, object, start, end, &attribute),
        Operation::FormatParagraphs {
            object,
            first,
            count,
            change,
        } => apply_paragraphs(body_mut(parts, object)?, object, first, count, &change),
        Operation::Restore {
            object,
            first,
            count,
            paragraphs,
        } => apply_restore(body_mut(parts, object)?, object, first, count, paragraphs),
        Operation::SetColorScheme { .. }
        | Operation::SetFontScheme { .. }
        | Operation::SetSlideSize { .. }
        | Operation::SetSections { .. }
        | Operation::SetBackground { .. }
        | Operation::SetTextStyles { .. }
        | Operation::SetDocumentProperties { .. } => Err(TxnError::NoDesign),
        Operation::SetListStyle { object, list_style } => {
            let body = body_mut(parts, object)?;
            let wanted = list_style.map(|l| *l);
            let changed = body.list_style != wanted;
            let before = core::mem::replace(&mut body.list_style, wanted);
            Ok((
                Operation::SetListStyle {
                    object,
                    list_style: before.map(Box::new),
                },
                changed,
            ))
        }
        Operation::SetTable { node, .. } => Err(TxnError::NoTable(node)),
        Operation::SetChart { part, .. } => Err(TxnError::NoChart(part)),
        Operation::SetComments { .. }
        | Operation::SetAuthors { .. }
        | Operation::SetNotes { .. }
        | Operation::SetNonVisual { .. } => Err(TxnError::NoReview),
        Operation::AddPart { entry, part } => slides::add_part(parts, *entry, *part),
        Operation::DropPart { ordinal } => slides::drop_part(parts, ordinal),
        Operation::InsertSlide { index, ordinal } => slides::insert_slide(parts, index, ordinal),
        Operation::RemoveSlide { index } => slides::remove_slide(parts, index),
        Operation::MoveSlide { from, to } => slides::move_slide(parts, from, to),
        Operation::SetSlideShow { ordinal, show } => slides::set_show(parts, ordinal, show),
        Operation::SetSlideLayout { ordinal, layout } => slides::set_layout(parts, ordinal, layout),
        Operation::SetTransition {
            ordinal,
            transition,
        } => animate::set_transition(parts, ordinal, transition),
        Operation::SetTiming { ordinal, timing } => animate::set_timing(parts, ordinal, timing),
        Operation::AddEffect {
            ordinal,
            index,
            effect,
        } => animate::add_effect(parts, ordinal, index, effect),
        Operation::RemoveEffect { ordinal, index } => animate::remove_effect(parts, ordinal, index),
        Operation::MoveEffect { ordinal, from, to } => {
            animate::move_effect(parts, ordinal, from, to)
        }
        Operation::SetEffectStart {
            ordinal,
            index,
            start,
        } => animate::set_effect_start(parts, ordinal, index, start),
        Operation::SetEffect {
            ordinal,
            index,
            effect,
        } => animate::set_effect(parts, ordinal, index, effect),
        Operation::Batch(ops) => {
            let mut inverses: Vec<Operation> = Vec::with_capacity(ops.len());
            let mut changed = false;
            for op in ops {
                match apply_inner(doc, op) {
                    Ok((inverse, c)) => {
                        changed |= c;
                        inverses.push(inverse);
                    }
                    Err(e) => {
                        for inverse in inverses.into_iter().rev() {
                            let _ = apply_inner(doc, inverse);
                        }
                        return Err(e);
                    }
                }
            }
            inverses.reverse();
            Ok((Operation::Batch(inverses), changed))
        }
    }
}

pub fn apply<D: Document + ?Sized>(doc: &mut D, op: Operation) -> Result<Operation, TxnError> {
    apply_inner(doc, op).map(|(inverse, _)| inverse)
}

#[derive(Debug, Default)]
pub struct History {
    undo: Vec<Operation>,
    redo: Vec<Operation>,
    depth: Option<usize>,
    applied: u64,
    pushes: u64,
    sealed: u64,
}

impl History {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_depth(depth: Option<usize>) -> Self {
        Self {
            depth,
            ..Self::default()
        }
    }

    fn trim(&mut self) {
        if let Some(depth) = self.depth {
            let excess = self.undo.len().saturating_sub(depth);
            self.undo.drain(..excess);
        }
    }

    fn seal(&mut self) {
        self.pushes = self.pushes.saturating_add(1);
        self.sealed = self.pushes;
    }

    pub fn apply<D: Document + ?Sized>(
        &mut self,
        doc: &mut D,
        op: Operation,
    ) -> Result<bool, TxnError> {
        let (inverse, changed) = apply_inner(doc, op)?;
        if !changed {
            return Ok(false);
        }
        self.applied = self.applied.saturating_add(1);
        self.pushes = self.pushes.saturating_add(1);
        self.undo.push(inverse);
        self.trim();
        self.redo.clear();
        Ok(true)
    }

    #[must_use]
    pub fn undo_mark(&self) -> u64 {
        self.pushes
    }

    pub fn group_since(&mut self, mark: u64) -> bool {
        if self.sealed > mark || mark > self.pushes {
            return false;
        }
        let Ok(n) = usize::try_from(self.pushes - mark) else {
            return false;
        };
        if n > self.undo.len() {
            return false;
        }
        if n < 2 {
            return true;
        }
        let mut members = self.undo.split_off(self.undo.len() - n);
        members.reverse();
        self.undo.push(Operation::Batch(members));
        self.pushes -= n as u64 - 1;
        true
    }

    pub fn edits_applied(&self) -> u64 {
        self.applied
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo<D: Document + ?Sized>(
        &mut self,
        doc: &mut D,
    ) -> Result<Option<Operation>, TxnError> {
        let Some(op) = self.undo.pop() else {
            return Ok(None);
        };
        let applied = op.clone();
        let inverse = match apply(doc, op) {
            Ok(i) => i,
            Err(e) => {
                self.undo.push(applied);
                return Err(e);
            }
        };
        self.seal();
        self.applied = self.applied.saturating_add(1);
        self.redo.push(inverse);
        Ok(Some(applied))
    }

    pub fn redo<D: Document + ?Sized>(
        &mut self,
        doc: &mut D,
    ) -> Result<Option<Operation>, TxnError> {
        let Some(op) = self.redo.pop() else {
            return Ok(None);
        };
        let applied = op.clone();
        let inverse = match apply(doc, op) {
            Ok(i) => i,
            Err(e) => {
                self.redo.push(applied);
                return Err(e);
            }
        };
        self.seal();
        self.applied = self.applied.saturating_add(1);
        self.undo.push(inverse);
        Ok(Some(applied))
    }
}

pub mod animate;
mod slides;

pub use animate::{
    EffectKind, EffectOption, EffectStart, NewEffect, TransitionKind, TransitionOption,
};

#[cfg(test)]
mod animate_tests;
#[cfg(test)]
mod review_tests;
#[cfg(test)]
mod rich_tests;
#[cfg(test)]
mod shape_tests;
#[cfg(test)]
mod slide_tests;
#[cfg(test)]
mod tests;
