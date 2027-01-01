// SPDX-License-Identifier: Apache-2.0

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::docs::edit::refused;
use crate::docs::edit::table_structure::MintId;
use crate::docs::edit::{Operation, Pos, body_field_range_blocks};
use crate::docs::model::NodeId;
use crate::docs::model::v1::{
    BlockNode, BookmarkId, Color, Document, FieldKind, FieldRange, FieldRangeEnd, FieldRangeId,
    FieldRangeStart, FieldUpdateState, Hyperlink, HyperlinkTarget, Indentation, InlineNode,
    InternalTarget, Paragraph, ParagraphProperties, Run, RunProperties, Spacing, Style, StyleId,
    StyleKind, Tab, TabAlignment, TabLeader, TabStop, ThemeColor, ThemeColorRef, node_plain_text,
    visit_paragraphs,
};

use super::{
    LayoutFacts, Placed, display_text, next, paragraph_offsets, paragraph_style_named, sequence_of,
};

pub const MAX_TOC_LEVEL: u8 = 9;

pub const DEFAULT_TOC_LEVEL: u8 = 3;

const TOC_LEVEL_INDENT_TWIPS: i32 = 220;

pub const TOC_BOOKMARK_PREFIX: &str = "_Toc";

pub const TABLE_OF_FIGURES_STYLE_NAME: &str = "table of figures";

#[must_use]
pub fn toc_level(requested: u32) -> u8 {
    if requested == 0 {
        DEFAULT_TOC_LEVEL
    } else {
        (requested.min(u32::from(MAX_TOC_LEVEL)) as u8).max(1)
    }
}

fn toc_style_name(level: u8) -> String {
    format!("TOC {level}")
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TocSource {
    OutlineLevels,
    Styles(Vec<(String, u8)>),
    Captions { label: String, include_label: bool },
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum TocStyle {
    #[default]
    Current,
    Simple,
    Standard,
    Modern,
    Classic,
    Online,
}

impl TocStyle {
    pub const ALL: [Self; 6] = [
        Self::Current,
        Self::Simple,
        Self::Standard,
        Self::Modern,
        Self::Classic,
        Self::Online,
    ];

    #[must_use]
    pub const fn token(self) -> &'static str {
        match self {
            Self::Current => "current",
            Self::Simple => "simple",
            Self::Standard => "standard",
            Self::Modern => "modern",
            Self::Classic => "classic",
            Self::Online => "online",
        }
    }

    #[must_use]
    pub fn parse(token: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|style| style.token() == token)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TocOptions {
    pub max_level: u8,
    pub page_numbers: bool,
    pub right_align: bool,
    pub leader: Option<TabLeader>,
    pub hyperlinks: bool,
    pub source: TocSource,
    pub style: TocStyle,
}

impl Default for TocOptions {
    fn default() -> Self {
        Self {
            max_level: DEFAULT_TOC_LEVEL,
            page_numbers: true,
            right_align: true,
            leader: Some(TabLeader::Dot),
            hyperlinks: false,
            source: TocSource::OutlineLevels,
            style: TocStyle::Current,
        }
    }
}

impl TocOptions {
    #[must_use]
    pub fn from_instruction(instruction: &str) -> Self {
        let tokens = switch_tokens(instruction);
        let mut options = Self::default();
        let argument = |switch: &str| {
            tokens
                .iter()
                .position(|token| token.eq_ignore_ascii_case(switch))
                .and_then(|index| tokens.get(index + 1))
                .filter(|value| !value.starts_with('\\'))
                .cloned()
        };
        let has = |switch: &str| {
            tokens
                .iter()
                .any(|token| token.eq_ignore_ascii_case(switch))
        };
        options.hyperlinks = has("\\h");
        options.page_numbers = !has("\\n");
        if let Some(range) = argument("\\o") {
            options.max_level = range
                .split('-')
                .nth(1)
                .and_then(|value| value.trim().parse::<u8>().ok())
                .map_or(DEFAULT_TOC_LEVEL, |level| level.clamp(1, MAX_TOC_LEVEL));
        }
        if let Some(label) = argument("\\c") {
            options.source = TocSource::Captions {
                label,
                include_label: true,
            };
        } else if let Some(label) = argument("\\a") {
            options.source = TocSource::Captions {
                label,
                include_label: false,
            };
        } else if !has("\\o")
            && let Some(list) = argument("\\t")
        {
            options.source = TocSource::Styles(parse_style_list(&list));
        }
        options
    }

    #[must_use]
    pub fn instruction(&self) -> String {
        let mut out = String::from(" TOC");
        match &self.source {
            TocSource::OutlineLevels => {
                out.push_str(&format!(" \\o \"1-{}\"", self.max_level));
            }
            TocSource::Styles(styles) => {
                let list: Vec<String> = styles
                    .iter()
                    .map(|(name, level)| format!("{name},{level}"))
                    .collect();
                out.push_str(&format!(" \\t \"{}\"", list.join(",")));
            }
            TocSource::Captions {
                label,
                include_label,
            } => {
                let switch = if *include_label { "\\c" } else { "\\a" };
                out.push_str(&format!(" {switch} \"{label}\""));
            }
        }
        if self.hyperlinks {
            out.push_str(" \\h");
        }
        out.push_str(" \\z");
        if matches!(self.source, TocSource::OutlineLevels) {
            out.push_str(" \\u");
        }
        if !self.page_numbers {
            out.push_str(" \\n");
        }
        out.push(' ');
        out
    }

    #[must_use]
    pub const fn is_table_of_figures(&self) -> bool {
        matches!(self.source, TocSource::Captions { .. })
    }
}

fn switch_tokens(instruction: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for ch in instruction.chars() {
        match ch {
            '"' => {
                if quoted {
                    tokens.push(std::mem::take(&mut current));
                }
                quoted = !quoted;
            }
            c if c.is_whitespace() && !quoted => {
                if !current.is_empty() {
                    tokens.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    tokens
}

fn parse_style_list(list: &str) -> Vec<(String, u8)> {
    let parts: Vec<&str> = list.split(',').collect();
    parts
        .chunks(2)
        .filter_map(|pair| {
            let name = pair.first()?.trim();
            let level = pair.get(1)?.trim().parse::<u8>().ok()?;
            (!name.is_empty() && (1..=MAX_TOC_LEVEL).contains(&level))
                .then(|| (name.to_owned(), level))
        })
        .collect()
}

#[must_use]
pub fn toc_levels_of(instruction: &str) -> u8 {
    TocOptions::from_instruction(instruction).max_level
}

#[must_use]
pub fn entry_format_of(blocks: &[BlockNode]) -> Option<(bool, Option<TabLeader>)> {
    blocks.iter().find_map(|block| match block {
        BlockNode::Paragraph(paragraph) if has_tab(&paragraph.inlines) => {
            let properties = paragraph.properties.get();
            Some(
                match properties
                    .tabs
                    .iter()
                    .find(|stop| stop.alignment == TabAlignment::End)
                {
                    Some(stop) => (true, stop.leader),
                    None => (false, None),
                },
            )
        }
        _ => None,
    })
}

pub fn toc_options(document: &Document, field: Option<FieldRangeId>) -> Result<TocOptions, String> {
    let (field, instruction) = toc_field(document, field)?;
    let (first, last) = body_field_range_blocks(document.body(), field)
        .map_err(|_| "the contents field's markers are not at body top level".to_owned())?;
    let mut options = TocOptions::from_instruction(&instruction);
    if let Some((right_align, leader)) = entry_format_of(&document.body()[first..=last]) {
        options.right_align = right_align;
        options.leader = leader;
    }
    Ok(options)
}

struct Entry {
    level: u8,
    text: String,
    page: String,
    node: NodeId,
    length: u32,
    bookmark: Option<String>,
}

fn toc_bookmark_in(document: &Document, inlines: &[InlineNode]) -> Option<String> {
    inlines.iter().find_map(|inline| match inline {
        InlineNode::BookmarkStart(marker) => document
            .definitions()
            .bookmarks
            .get(&marker.bookmark)
            .filter(|bookmark| bookmark.name.starts_with(TOC_BOOKMARK_PREFIX))
            .map(|bookmark| bookmark.name.clone()),
        _ => None,
    })
}

fn caption_text_alone(paragraph: &Paragraph) -> String {
    let Some(index) = paragraph.inlines.iter().position(
        |inline| matches!(inline, InlineNode::Field(field) if matches!(field.kind, FieldKind::Seq { .. })),
    ) else {
        return display_text(paragraph);
    };
    node_plain_text(&paragraph.inlines[index + 1..])
        .trim_start_matches(|c: char| {
            c.is_whitespace() || matches!(c, ':' | '.' | '-' | '\u{2013}' | '\u{2014}')
        })
        .trim_end()
        .replace('\t', " ")
}

fn toc_entries(
    document: &Document,
    facts: &impl LayoutFacts,
    options: &TocOptions,
) -> Result<Vec<Entry>, String> {
    if options.page_numbers {
        facts.whole_pagination()?;
    }
    let by_style: HashMap<StyleId, u8> = match &options.source {
        TocSource::Styles(styles) => document
            .definitions()
            .styles
            .iter()
            .filter_map(|(id, style)| {
                let name = style.name.as_deref()?;
                styles
                    .iter()
                    .find(|(wanted, _)| wanted.eq_ignore_ascii_case(name))
                    .map(|(_, level)| (*id, *level))
            })
            .collect(),
        _ => HashMap::new(),
    };
    let bookmarks = &document.definitions().bookmarks;
    let mut entries = Vec::new();
    visit_paragraphs(document.body(), &mut |paragraph| {
        let listed = match &options.source {
            TocSource::OutlineLevels => facts
                .heading_level(paragraph)
                .filter(|level| *level <= options.max_level)
                .map(|level| (level, display_text(paragraph))),
            TocSource::Styles(_) => paragraph
                .properties
                .get()
                .style_ref
                .and_then(|id| by_style.get(&id).copied())
                .map(|level| (level, display_text(paragraph))),
            TocSource::Captions {
                label,
                include_label,
            } => sequence_of(&paragraph.inlines)
                .filter(|(name, _)| name.eq_ignore_ascii_case(label))
                .map(|_| {
                    let text = if *include_label {
                        display_text(paragraph)
                    } else {
                        caption_text_alone(paragraph)
                    };
                    (1, text)
                }),
        };
        let Some((level, text)) = listed else {
            return;
        };
        if text.is_empty() {
            return;
        }
        let page = if options.page_numbers {
            facts.page_label(paragraph.id).unwrap_or_default()
        } else {
            String::new()
        };
        let (length, bookmark) = if options.hyperlinks {
            (
                paragraph_offsets(paragraph, bookmarks).0,
                toc_bookmark_in(document, &paragraph.inlines),
            )
        } else {
            (0, None)
        };
        entries.push(Entry {
            level,
            text,
            page,
            node: paragraph.id,
            length,
            bookmark,
        });
    });
    Ok(entries)
}

fn plant_bookmarks(
    document: &Document,
    entries: &mut [Entry],
    ids: MintId<'_>,
) -> Result<Vec<Operation>, String> {
    let taken: BTreeSet<&str> = document
        .definitions()
        .bookmarks
        .iter()
        .map(|(_, bookmark)| bookmark.name.as_str())
        .collect();
    let mut serial: u64 = 1;
    let mut operations = Vec::new();
    for entry in entries.iter_mut().filter(|entry| entry.bookmark.is_none()) {
        let name = loop {
            let candidate = format!("{TOC_BOOKMARK_PREFIX}{serial:09}");
            serial += 1;
            if !taken.contains(candidate.as_str()) {
                break candidate;
            }
        };
        operations.push(Operation::CreateBookmark {
            bookmark: BookmarkId::new(next(ids)?),
            name: name.clone(),
            start: Pos::new(entry.node, 0),
            start_id: next(ids)?,
            end: Pos::new(entry.node, entry.length),
            end_id: next(ids)?,
        });
        entry.bookmark = Some(name);
    }
    Ok(operations)
}

fn style_format(style: TocStyle, level: u8) -> (ParagraphProperties, Option<RunProperties>) {
    const STEP: i32 = 283;
    const AFTER: i32 = 57;
    const AFTER_TOP: i32 = 170;
    let depth = i32::from(level.saturating_sub(1));
    let spaced = |after: i32| {
        Some(Spacing {
            after_twips: Some(after),
            ..Spacing::default()
        })
    };
    let indent = |start: i32, first_line: i32| {
        Some(Indentation {
            start_twips: Some(start),
            first_line_twips: (first_line != 0).then_some(first_line),
            ..Indentation::default()
        })
    };
    let run = |bold: bool, points: u32| {
        Some(RunProperties {
            bold: bold.then_some(true),
            size_half_points: Some(points * 2),
            ..RunProperties::default()
        })
    };
    let ranked = |level: u8| match level {
        1 => run(true, 14),
        2 => run(true, 13),
        3 => run(false, 13),
        _ => run(false, 11),
    };
    match style {
        TocStyle::Current => (
            ParagraphProperties {
                indentation: indent(depth * TOC_LEVEL_INDENT_TWIPS, 0),
                ..ParagraphProperties::default()
            },
            None,
        ),
        TocStyle::Simple => (
            ParagraphProperties {
                indentation: indent(depth * STEP, 0),
                spacing: spaced(AFTER),
                ..ParagraphProperties::default()
            },
            None,
        ),
        TocStyle::Standard => (
            ParagraphProperties {
                indentation: indent(depth * STEP, 0),
                spacing: spaced(AFTER),
                ..ParagraphProperties::default()
            },
            ranked(level),
        ),
        TocStyle::Modern => (
            ParagraphProperties {
                indentation: indent(0, 0),
                spacing: spaced(if level == 1 { AFTER_TOP } else { AFTER }),
                ..ParagraphProperties::default()
            },
            ranked(level),
        ),
        TocStyle::Classic => (
            ParagraphProperties {
                indentation: indent(0, (depth - 1).max(0) * STEP),
                spacing: spaced(if level == 1 { AFTER_TOP } else { AFTER }),
                ..ParagraphProperties::default()
            },
            ranked(level),
        ),
        TocStyle::Online => (
            ParagraphProperties {
                indentation: indent(depth * TOC_LEVEL_INDENT_TWIPS, 0),
                spacing: spaced(100),
                ..ParagraphProperties::default()
            },
            Some(RunProperties {
                underline: Some(true),
                color: Some(Color::Theme(ThemeColor {
                    slot: ThemeColorRef::Hyperlink,
                    theme_tint: None,
                    theme_shade: None,
                })),
                ..RunProperties::default()
            }),
        ),
    }
}

fn new_entry_style(name: String, format: (ParagraphProperties, Option<RunProperties>)) -> Style {
    Style {
        kind: StyleKind::Paragraph,
        is_default: false,
        name: Some(name),
        aliases: None,
        based_on: None,
        next: None,
        link: None,
        hidden: false,
        ui_priority: Some(39),
        semi_hidden: false,
        unhide_when_used: true,
        q_format: false,
        locked: false,
        paragraph: Some(format.0),
        run: format.1,
        table: None,
        table_row: None,
        table_cell: None,
        conditional: Vec::new(),
        custom_style: false,
    }
}

fn entry_style(
    document: &Document,
    name: String,
    level: u8,
    style: TocStyle,
    ids: MintId<'_>,
) -> Result<(StyleId, Option<Operation>), String> {
    let format = style_format(style, level);
    if let Some(id) = paragraph_style_named(document, &name) {
        if style == TocStyle::Current {
            return Ok((id, None));
        }
        let mut restyled = document
            .definitions()
            .styles
            .get(&id)
            .cloned()
            .unwrap_or_else(|| new_entry_style(name, format.clone()));
        restyled.paragraph = Some(format.0);
        restyled.run = format.1;
        return Ok((
            id,
            Some(Operation::SetStyleDefinition {
                id,
                style: Some(Box::new(restyled)),
            }),
        ));
    }
    let id = StyleId::new(next(ids)?);
    Ok((
        id,
        Some(Operation::SetStyleDefinition {
            id,
            style: Some(Box::new(new_entry_style(name, format))),
        }),
    ))
}

type EntryStyles = (Vec<Operation>, BTreeMap<u8, StyleId>);

fn entry_styles(
    document: &Document,
    entries: &[Entry],
    options: &TocOptions,
    ids: MintId<'_>,
) -> Result<EntryStyles, String> {
    let mut levels: BTreeSet<u8> = entries.iter().map(|entry| entry.level).collect();
    if options.style != TocStyle::Current && !options.is_table_of_figures() {
        levels.extend(1..=options.max_level);
    }
    let mut operations = Vec::new();
    let mut styles = BTreeMap::new();
    for level in levels {
        let name = if options.is_table_of_figures() {
            TABLE_OF_FIGURES_STYLE_NAME.to_owned()
        } else {
            toc_style_name(level)
        };
        let (id, op) = entry_style(document, name, level, options.style, ids)?;
        styles.insert(level, id);
        operations.extend(op);
    }
    Ok((operations, styles))
}

fn toc_blocks(
    document: &Document,
    entries: &mut [Entry],
    field: FieldRangeId,
    options: &TocOptions,
    tab_position_twips: i32,
    ids: MintId<'_>,
) -> Result<(Vec<Operation>, Vec<BlockNode>), String> {
    let (mut operations, styles) = entry_styles(document, entries, options, ids)?;
    if options.hyperlinks {
        operations.extend(plant_bookmarks(document, entries, ids)?);
    }
    let tabs = if options.page_numbers && options.right_align {
        vec![TabStop {
            position_twips: tab_position_twips.max(0),
            alignment: TabAlignment::End,
            leader: options.leader,
        }]
    } else {
        Vec::new()
    };

    let count = entries.len();
    let mut blocks = Vec::with_capacity(count);
    for (index, entry) in entries.iter().enumerate() {
        let mut content = Vec::with_capacity(3);
        content.push(InlineNode::Run(Run {
            id: next(ids)?,
            properties: RunProperties::default().into(),
            text: entry.text.clone(),
        }));
        if options.page_numbers {
            content.push(InlineNode::Tab(Tab { id: next(ids)? }));
            if !entry.page.is_empty() {
                content.push(InlineNode::Run(Run {
                    id: next(ids)?,
                    properties: RunProperties::default().into(),
                    text: entry.page.clone(),
                }));
            }
        }
        let content = match (&entry.bookmark, options.hyperlinks) {
            (Some(anchor), true) => vec![InlineNode::Hyperlink(Box::new(Hyperlink {
                id: next(ids)?,
                target: HyperlinkTarget::Internal(InternalTarget {
                    anchor: anchor.clone(),
                }),
                tooltip: None,
                inlines: content,
                history: true,
            }))],
            _ => content,
        };
        let mut inlines = Vec::with_capacity(content.len() + 2);
        if index == 0 {
            inlines.push(InlineNode::FieldRangeStart(FieldRangeStart {
                id: next(ids)?,
                field,
            }));
        }
        inlines.extend(content);
        if index + 1 == count {
            inlines.push(InlineNode::FieldRangeEnd(FieldRangeEnd {
                id: next(ids)?,
                field,
            }));
        }
        blocks.push(BlockNode::Paragraph(Paragraph {
            id: next(ids)?,
            properties: ParagraphProperties {
                style_ref: styles.get(&entry.level).copied(),
                tabs: tabs.clone(),
                ..ParagraphProperties::default()
            }
            .into(),
            inlines,
        }));
    }
    Ok((operations, blocks))
}

fn nothing_to_list(options: &TocOptions) -> String {
    match &options.source {
        TocSource::Captions { .. } => refused!(
            "toc.no-captions",
            "This document has no captions with that label to list. Insert a caption first."
        )
        .to_owned(),
        TocSource::Styles(_) => refused!(
            "toc.no-styled",
            "No paragraph uses any of the chosen styles, so there is nothing to list."
        )
        .to_owned(),
        TocSource::OutlineLevels => format!(
            "the document has no headings at level {} or above to list",
            options.max_level
        ),
    }
}

pub fn insert_table_of_contents_with(
    document: &Document,
    facts: &impl LayoutFacts,
    before: NodeId,
    options: &TocOptions,
    tab_position_twips: i32,
    ids: MintId<'_>,
) -> Result<Placed, String> {
    insert_contents(document, facts, before, options, tab_position_twips, ids)
}

fn insert_contents(
    document: &Document,
    facts: &impl LayoutFacts,
    before: NodeId,
    options: &TocOptions,
    tab_position_twips: i32,
    ids: MintId<'_>,
) -> Result<Placed, String> {
    let index = document
        .body()
        .iter()
        .position(|block| crate::docs::command::table::holds_paragraph(block, before))
        .ok_or_else(|| {
            refused!(
                "toc.body-only",
                "A table of contents goes in the document body, not in a header, footer or note."
            )
            .to_owned()
        })?;
    let replacing = contents_field_covering(document, index);
    let (index, mut operations) = match replacing {
        Some((field, first)) => (first, vec![Operation::RemoveFieldRange { field }]),
        None => (index, Vec::new()),
    };
    let mut entries = toc_entries(document, facts, options)?;
    if entries.is_empty() {
        return Err(nothing_to_list(options));
    }
    let field = FieldRangeId::new(next(ids)?);
    let (prelude, blocks) = toc_blocks(
        document,
        &mut entries,
        field,
        options,
        tab_position_twips,
        ids,
    )?;
    operations.extend(prelude);
    let caret = blocks
        .first()
        .and_then(|block| match block {
            BlockNode::Paragraph(paragraph) => Some(Pos::new(paragraph.id, 0)),
            _ => None,
        })
        .ok_or_else(|| {
            refused!(
                "toc.empty",
                "This table of contents has no entries to go to."
            )
            .to_owned()
        })?;
    let instruction = options.instruction();
    operations.push(Operation::InsertFieldRange {
        field,
        definition: Box::new(FieldRange {
            kind: FieldKind::parse(&instruction),
            instruction,
            update: FieldUpdateState::default(),
        }),
        index: index as u32,
        blocks,
    });
    Ok(Placed { operations, caret })
}

fn contents_field_covering(document: &Document, index: usize) -> Option<(FieldRangeId, usize)> {
    document
        .definitions()
        .field_ranges
        .iter()
        .filter(|(_, range)| range.kind == FieldKind::Toc)
        .find_map(|(id, _)| {
            let (first, last) = body_field_range_blocks(document.body(), *id).ok()?;
            (first..=last).contains(&index).then_some((*id, first))
        })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TocUpdate {
    PageNumbers,
    Entire,
}

pub fn toc_field(
    document: &Document,
    field: Option<FieldRangeId>,
) -> Result<(FieldRangeId, String), String> {
    let ranges = &document.definitions().field_ranges;
    if let Some(field) = field {
        let range = ranges
            .get(&field)
            .ok_or_else(|| "no such field range".to_owned())?;
        return Ok((field, range.instruction.clone()));
    }
    let mut found = ranges
        .iter()
        .filter(|(_, range)| range.kind == FieldKind::Toc)
        .map(|(id, range)| (*id, range.instruction.clone()));
    let first = found.next().ok_or_else(|| {
        refused!(
            "toc.none",
            "This document has no table of contents to update."
        )
        .to_owned()
    })?;
    if found.next().is_some() {
        return Err(
            "this document holds more than one table of contents; name the one to update"
                .to_owned(),
        );
    }
    Ok(first)
}

pub fn update_table_of_contents(
    document: &Document,
    facts: &impl LayoutFacts,
    field: Option<FieldRangeId>,
    mode: TocUpdate,
    tab_position_twips: i32,
    ids: MintId<'_>,
) -> Result<Vec<Operation>, String> {
    if field.is_none()
        && !document
            .definitions()
            .field_ranges
            .iter()
            .any(|(_, range)| range.kind == FieldKind::Toc)
        && let Some((index, instruction)) = inline_toc(document)
    {
        return update_inline_toc(
            document,
            facts,
            index,
            &instruction,
            mode,
            tab_position_twips,
            ids,
        );
    }
    let (field, _) = toc_field(document, field)?;
    let (first, last) = body_field_range_blocks(document.body(), field)
        .map_err(|_| "the contents field's markers are not at body top level".to_owned())?;
    let count = (last - first + 1) as u32;
    let options = toc_options(document, Some(field))?;
    let mut entries = toc_entries(document, facts, &options)?;

    let mode = if options.page_numbers {
        mode
    } else {
        TocUpdate::Entire
    };
    let (mut operations, blocks) = match mode {
        TocUpdate::Entire => {
            if entries.is_empty() {
                return Err(match options.source {
                    TocSource::OutlineLevels => refused!(
                        "toc.no-headings",
                        "This document has no headings to list. Apply a heading style to the \
                         text you want listed."
                    )
                    .to_owned(),
                    _ => nothing_to_list(&options),
                });
            }
            toc_blocks(
                document,
                &mut entries,
                field,
                &options,
                tab_position_twips,
                ids,
            )?
        }
        TocUpdate::PageNumbers => (
            Vec::new(),
            toc_renumbered_blocks(document, first, last, &entries, ids)?,
        ),
    };
    operations.push(Operation::DeleteBlocks {
        container: None,
        index: first as u32,
        count,
    });
    operations.push(Operation::InsertBlocks {
        container: None,
        index: first as u32,
        blocks,
    });
    Ok(operations)
}

fn inline_toc(document: &Document) -> Option<(usize, String)> {
    fn find(inlines: &[InlineNode]) -> Option<String> {
        inlines.iter().find_map(|inline| match inline {
            InlineNode::Field(field) if FieldKind::parse(&field.instruction) == FieldKind::Toc => {
                Some(field.instruction.clone())
            }
            InlineNode::Hyperlink(link) => find(&link.inlines),
            InlineNode::Sdt(sdt) => find(&sdt.inlines),
            _ => None,
        })
    }
    let mut found = document
        .body()
        .iter()
        .enumerate()
        .filter_map(|(index, block)| match block {
            BlockNode::Paragraph(paragraph) => find(&paragraph.inlines).map(|i| (index, i)),
            _ => None,
        });
    let first = found.next()?;
    found.next().is_none().then_some(first)
}

fn update_inline_toc(
    document: &Document,
    facts: &impl LayoutFacts,
    index: usize,
    instruction: &str,
    mode: TocUpdate,
    tab_position_twips: i32,
    ids: MintId<'_>,
) -> Result<Vec<Operation>, String> {
    let mut options = TocOptions::from_instruction(instruction);
    if let Some((right_align, leader)) = entry_format_of(&document.body()[index..=index]) {
        options.right_align = right_align;
        options.leader = leader;
    }
    let mut entries = toc_entries(document, facts, &options)?;
    if entries.is_empty() {
        return Err(refused!(
            "toc.no-headings",
            "This document has no headings to list. Apply a heading style to the text \
             you want listed."
        )
        .to_owned());
    }
    if mode == TocUpdate::PageNumbers && options.page_numbers {
        let listed = usize::from(
            matches!(&document.body()[index], BlockNode::Paragraph(p) if has_tab(&p.inlines)),
        );
        if listed != entries.len() {
            return Err(format!(
                "this table lists {listed} entries but the document now has {} headings; \
                 update the entire table instead of only its page numbers",
                entries.len()
            ));
        }
    }
    let field = FieldRangeId::new(next(ids)?);
    let (mut operations, blocks) = toc_blocks(
        document,
        &mut entries,
        field,
        &options,
        tab_position_twips,
        ids,
    )?;
    operations.push(Operation::DeleteBlocks {
        container: None,
        index: index as u32,
        count: 1,
    });
    operations.push(Operation::InsertFieldRange {
        field,
        definition: Box::new(FieldRange {
            kind: FieldKind::Toc,
            instruction: instruction.to_owned(),
            update: FieldUpdateState::default(),
        }),
        index: index as u32,
        blocks,
    });
    Ok(operations)
}

fn toc_renumbered_blocks(
    document: &Document,
    first: usize,
    last: usize,
    entries: &[Entry],
    ids: MintId<'_>,
) -> Result<Vec<BlockNode>, String> {
    let blocks: Vec<BlockNode> = document.body()[first..=last].to_vec();
    let listed = blocks
        .iter()
        .filter(|block| matches!(block, BlockNode::Paragraph(p) if has_tab(&p.inlines)))
        .count();
    if listed != entries.len() {
        return Err(format!(
            "this table lists {listed} entries but the document now has {} headings; \
             update the entire table instead of only its page numbers",
            entries.len()
        ));
    }

    let mut out = Vec::with_capacity(blocks.len());
    let mut next_entry = 0_usize;
    for block in blocks {
        let BlockNode::Paragraph(mut paragraph) = block else {
            out.push(block);
            continue;
        };
        if !has_tab(&paragraph.inlines) {
            out.push(BlockNode::Paragraph(paragraph));
            continue;
        }
        let page = &entries[next_entry].page;
        let mut fresh = || {
            ids().map(|id| {
                InlineNode::Run(Run {
                    id,
                    properties: RunProperties::default().into(),
                    text: page.clone(),
                })
            })
        };
        let renumber = |inlines: &mut Vec<InlineNode>, run: Option<InlineNode>| {
            let Some(tab) = inlines
                .iter()
                .position(|inline| matches!(inline, InlineNode::Tab(_)))
            else {
                return false;
            };
            let end_marker = match inlines.last() {
                Some(InlineNode::FieldRangeEnd(marker)) => Some(InlineNode::FieldRangeEnd(*marker)),
                _ => None,
            };
            inlines.truncate(tab + 1);
            inlines.extend(run);
            inlines.extend(end_marker);
            true
        };
        let run = if page.is_empty() {
            None
        } else {
            Some(fresh().ok_or_else(|| "id space exhausted".to_owned())?)
        };
        if !renumber(&mut paragraph.inlines, run.clone()) {
            for inline in &mut paragraph.inlines {
                if let InlineNode::Hyperlink(link) = inline
                    && renumber(&mut link.inlines, run.clone())
                {
                    break;
                }
            }
        }
        next_entry += 1;
        out.push(BlockNode::Paragraph(paragraph));
    }
    Ok(out)
}

fn has_tab(inlines: &[InlineNode]) -> bool {
    inlines.iter().any(|inline| match inline {
        InlineNode::Tab(_) => true,
        InlineNode::Hyperlink(link) => has_tab(&link.inlines),
        _ => false,
    })
}

pub fn remove_table_of_contents(
    document: &Document,
    field: Option<FieldRangeId>,
) -> Result<Vec<Operation>, String> {
    if field.is_none()
        && !document
            .definitions()
            .field_ranges
            .iter()
            .any(|(_, range)| range.kind == FieldKind::Toc)
        && let Some((index, _)) = inline_toc(document)
    {
        if document.body().len() < 2 {
            return Err(refused!(
                "toc.only-block",
                "The table of contents is the whole document; delete its text instead."
            )
            .to_owned());
        }
        return Ok(vec![Operation::DeleteBlocks {
            container: None,
            index: index as u32,
            count: 1,
        }]);
    }
    let (field, _) = toc_field(document, field).map_err(|error| {
        if crate::docs::edit::refusal::split(&error).1 == Some("toc.none") {
            refused!(
                "toc.none-to-remove",
                "This document has no table of contents to remove."
            )
            .to_owned()
        } else {
            error
        }
    })?;
    Ok(vec![Operation::RemoveFieldRange { field }])
}

pub fn add_paragraphs_to_contents(
    document: &Document,
    facts: &impl LayoutFacts,
    paragraphs: &[NodeId],
    level: Option<u8>,
) -> Result<Vec<Operation>, String> {
    if level.is_some_and(|level| !(1..=MAX_TOC_LEVEL).contains(&level)) {
        return Err("a contents level is 1 to 9".to_owned());
    }
    let mut operations = Vec::with_capacity(paragraphs.len());
    let mut found = 0_usize;
    visit_paragraphs(document.body(), &mut |paragraph| {
        if !paragraphs.contains(&paragraph.id) {
            return;
        }
        found += 1;
        let direct = paragraph.properties.get();
        let outline_level = match level {
            Some(level) => Some(level - 1),
            None => {
                let mut without = paragraph.clone();
                without.properties = ParagraphProperties {
                    outline_level: None,
                    ..direct.clone()
                }
                .into();
                facts.heading_level(&without).map(|_| 9)
            }
        };
        if direct.outline_level == outline_level {
            return;
        }
        operations.push(Operation::SetParagraphProperties {
            node: paragraph.id,
            properties: Box::new(ParagraphProperties {
                outline_level,
                ..direct.clone()
            }),
        });
    });
    if found < paragraphs.len() {
        return Err(refused!(
            "toc.add-text-body-only",
            "Only a paragraph in the document body can be listed in the table of contents."
        )
        .to_owned());
    }
    Ok(operations)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_setting_the_instruction_carries_round_trips() {
        let cases = [
            TocOptions {
                max_level: 5,
                hyperlinks: true,
                page_numbers: false,
                ..TocOptions::default()
            },
            TocOptions {
                source: TocSource::Styles(vec![
                    ("Heading 1".to_owned(), 1),
                    ("Callout".to_owned(), 2),
                ]),
                ..TocOptions::default()
            },
            TocOptions {
                source: TocSource::Captions {
                    label: "Figure".to_owned(),
                    include_label: true,
                },
                hyperlinks: true,
                ..TocOptions::default()
            },
            TocOptions {
                source: TocSource::Captions {
                    label: "Table".to_owned(),
                    include_label: false,
                },
                ..TocOptions::default()
            },
        ];
        for options in cases {
            let instruction = options.instruction();
            assert_eq!(
                TocOptions::from_instruction(&instruction),
                options,
                "{instruction}"
            );
        }
    }

    #[test]
    fn word_written_instructions_read_back() {
        let word = TocOptions::from_instruction(r#" TOC \o "1-3" \h \z \u "#);
        assert!(word.hyperlinks);
        assert_eq!(word.max_level, 3);
        let figures = TocOptions::from_instruction(r#" TOC \h \z \c "Figure" "#);
        assert_eq!(
            figures.source,
            TocSource::Captions {
                label: "Figure".to_owned(),
                include_label: true
            }
        );
        assert_eq!(toc_levels_of(r#" TOC \o "1-5" \h "#), 5);
        assert_eq!(toc_levels_of(r#" TOC \o "1-99" \h "#), MAX_TOC_LEVEL);
        assert_eq!(
            parse_style_list("Heading 1,1,Bad,12,Quote,2"),
            [("Heading 1".to_owned(), 1), ("Quote".to_owned(), 2)]
        );
    }

    #[test]
    fn every_gallery_format_has_a_token() {
        for style in TocStyle::ALL {
            assert_eq!(TocStyle::parse(style.token()), Some(style));
        }
        assert_eq!(TocStyle::parse("fancy"), None);
    }
}
