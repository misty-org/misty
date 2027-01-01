use std::collections::BTreeMap;

use crate::docs::model::IdGenerator;
use crate::docs::model::v1::AbstractNumbering;
use crate::docs::model::v1::AbstractNumberingId;
use crate::docs::model::v1::Alignment;
use crate::docs::model::v1::Break;
use crate::docs::model::v1::BreakKind;
use crate::docs::model::v1::Color;
use crate::docs::model::v1::Definitions;
use crate::docs::model::v1::Document;
use crate::docs::model::v1::DocumentProperties;
use crate::docs::model::v1::Drawing;
use crate::docs::model::v1::Extent;
use crate::docs::model::v1::FontDescriptor;
use crate::docs::model::v1::FontFamilyKind;
use crate::docs::model::v1::FontName;
use crate::docs::model::v1::FontPitch;
use crate::docs::model::v1::FontRef;
use crate::docs::model::v1::HighlightColor;
use crate::docs::model::v1::Indentation;
use crate::docs::model::v1::InlineNode;
use crate::docs::model::v1::LevelJustification;
use crate::docs::model::v1::LineRule;
use crate::docs::model::v1::MediaId;
use crate::docs::model::v1::MediaReference;
use crate::docs::model::v1::NoBreakHyphen;
use crate::docs::model::v1::NumberingInstance;
use crate::docs::model::v1::NumberingInstanceId;
use crate::docs::model::v1::NumberingLevel;
use crate::docs::model::v1::NumberingRef;
use crate::docs::model::v1::PageMargins;
use crate::docs::model::v1::PageOrientation;
use crate::docs::model::v1::PageSize;
use crate::docs::model::v1::ParagraphProperties;
use crate::docs::model::v1::RgbColor;
use crate::docs::model::v1::RunProperties;
use crate::docs::model::v1::SectionBoundary;
use crate::docs::model::v1::SectionColumns;
use crate::docs::model::v1::SectionId;
use crate::docs::model::v1::SoftHyphen;
use crate::docs::model::v1::Spacing;
use crate::docs::model::v1::Tab;
use crate::docs::model::v1::TabAlignment;
use crate::docs::model::v1::TabLeader;
use crate::docs::model::v1::TabStop;
use crate::docs::model::v1::TableCellProperties;
use crate::docs::model::v1::TableRowProperties;
use crate::docs::model::v1::UnderlineStyle;
use crate::docs::model::v1::VerticalAlignment;

use crate::docs::rtf::builder::{BodyBuilder, CellDefinition, next_id};
use crate::docs::rtf::code_page::{self, CodePage};
use crate::docs::rtf::lexer::{Lexer, Token, is_rtf};
use crate::docs::rtf::limits::enforce;
use crate::docs::rtf::report::{Losses, RtfCompatibilityReport, RtfModelOutcome};
use crate::docs::rtf::tables::{
    ColorTable, FontTable, InfoCollector, InfoField, ListTables, PictureKind, PictureState,
    level_number_format,
};
use crate::docs::rtf::{RtfError, RtfLimits};

const EMU_PER_TWIP: i64 = 635;
const EMU_PER_PIXEL_96DPI: i64 = 9_525;
const MAX_EMU: i64 = 27_273_042_316_900;

#[derive(Debug)]
pub struct RtfImport {
    pub document: Document,
    pub resources: BTreeMap<String, Vec<u8>>,
    pub report: RtfCompatibilityReport,
    pub version: i32,
}

#[must_use]
pub fn probe_rtf(bytes: &[u8]) -> bool {
    is_rtf(bytes)
}

pub fn import_rtf(bytes: &[u8], limits: RtfLimits) -> Result<RtfImport, RtfError> {
    limits.validate()?;
    enforce("rtf_input_bytes", bytes.len(), limits.max_input_bytes)?;
    if !is_rtf(bytes) {
        return Err(RtfError::NotRtf);
    }
    Importer::new(bytes, limits).run()
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Destination {
    Body,
    Discard,
    FontTable,
    ColorTable,
    Info,
    Picture,
    ListTable,
    ListEntry,
    ListLevel,
    LevelText,
    ListOverrideTable,
    ListOverrideEntry,
    Generator,
}

#[derive(Clone, Debug)]
struct State {
    destination: Destination,
    run: RunProperties,
    paragraph: ParagraphProperties,
    font_index: Option<i32>,
    unicode_skip: u32,
}

#[derive(Clone, Copy, Debug)]
struct SectionSetup {
    width_twips: i32,
    height_twips: i32,
    left_twips: i32,
    right_twips: i32,
    top_twips: i32,
    bottom_twips: i32,
    header_twips: Option<i32>,
    footer_twips: Option<i32>,
    gutter_twips: Option<i32>,
    landscape: bool,
    column_count: u16,
    column_space: Option<i32>,
    column_separator: bool,
    declared: bool,
}

impl Default for SectionSetup {
    fn default() -> Self {
        Self {
            width_twips: 12_240,
            height_twips: 15_840,
            left_twips: 1_440,
            right_twips: 1_440,
            top_twips: 1_440,
            bottom_twips: 1_440,
            header_twips: None,
            footer_twips: None,
            gutter_twips: None,
            landscape: false,
            column_count: 1,
            column_space: None,
            column_separator: false,
            declared: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum BorderEdgeSlot {
    Top,
    Start,
    Bottom,
    End,
}

use control_words::BorderTarget;

struct Importer<'a> {
    limits: RtfLimits,
    lexer: Lexer<'a>,
    ids: IdGenerator,
    losses: Losses,
    states: Vec<State>,
    body: BodyBuilder,
    fonts: FontTable,
    colors: ColorTable,
    lists: ListTables,
    info: InfoCollector,
    picture: Option<PictureState>,
    resources: BTreeMap<String, Vec<u8>>,
    media: Vec<(MediaId, MediaReference)>,
    sections: Vec<SectionBoundary>,
    setup: SectionSetup,
    default_code_page: u16,
    declared_code_page: Option<u16>,
    version: i32,
    default_font: Option<i32>,
    scalar_values: usize,
    picture_bytes_total: usize,
    picture_count: usize,
    pending_skip: u32,
    pending_high_surrogate: Option<u16>,
    at_group_start: bool,
    next_is_destination: bool,
    row_definitions: Vec<CellDefinition>,
    row_properties: TableRowProperties,
    pending_cell: TableCellProperties,
    pending_merge_continue: bool,
    pending_border: Option<(BorderTarget, BorderEdgeSlot)>,
    row_left_twips: i32,
    cell_cursor: usize,
    used_numbering: BTreeMap<usize, NumberingInstanceId>,
    numbering: Vec<(AbstractNumberingId, AbstractNumbering)>,
    instances: Vec<(NumberingInstanceId, NumberingInstance)>,
    pending_tab_alignment: TabAlignment,
    pending_tab_leader: Option<TabLeader>,
    line_spacing_value: Option<i32>,
    line_spacing_multiple: bool,
    current_ls: Option<i32>,
    current_ilvl: u8,
}

impl<'a> Importer<'a> {
    fn new(bytes: &'a [u8], limits: RtfLimits) -> Self {
        Self {
            limits,
            lexer: Lexer::new(bytes),
            ids: IdGenerator::new(namespace_of(bytes)),
            losses: Losses::default(),
            states: vec![State {
                destination: Destination::Body,
                run: RunProperties::default(),
                paragraph: ParagraphProperties::default(),
                font_index: None,
                unicode_skip: 1,
            }],
            body: BodyBuilder::default(),
            fonts: FontTable::default(),
            colors: ColorTable::default(),
            lists: ListTables::default(),
            info: InfoCollector::default(),
            picture: None,
            resources: BTreeMap::new(),
            media: Vec::new(),
            sections: Vec::new(),
            setup: SectionSetup::default(),
            default_code_page: 1252,
            declared_code_page: None,
            version: 1,
            default_font: None,
            scalar_values: 0,
            picture_bytes_total: 0,
            picture_count: 0,
            pending_skip: 0,
            pending_high_surrogate: None,
            at_group_start: false,
            next_is_destination: false,
            row_definitions: Vec::new(),
            row_properties: TableRowProperties::default(),
            pending_cell: TableCellProperties::default(),
            pending_merge_continue: false,
            pending_border: None,
            row_left_twips: 0,
            cell_cursor: 0,
            used_numbering: BTreeMap::new(),
            numbering: Vec::new(),
            instances: Vec::new(),
            pending_tab_alignment: TabAlignment::Start,
            pending_tab_leader: None,
            line_spacing_value: None,
            line_spacing_multiple: false,
            current_ls: None,
            current_ilvl: 0,
        }
    }

    fn state(&self) -> &State {
        self.states.last().expect("state stack is never empty")
    }

    fn state_mut(&mut self) -> &mut State {
        self.states.last_mut().expect("state stack is never empty")
    }

    fn run(mut self) -> Result<RtfImport, RtfError> {
        while let Some(token) = self.lexer.next_token()? {
            match token {
                Token::GroupStart => self.open_group()?,
                Token::GroupEnd => self.close_group()?,
                Token::ControlWord { name, parameter } => {
                    let at_start = std::mem::take(&mut self.at_group_start);
                    self.control_word(name, parameter, at_start)?;
                }
                Token::ControlSymbol(symbol) => {
                    let at_start = std::mem::take(&mut self.at_group_start);
                    self.control_symbol(symbol, at_start)?;
                }
                Token::HexByte(byte) => {
                    self.at_group_start = false;
                    if self.consume_skip(1) {
                        continue;
                    }
                    self.emit_source_byte(byte)?;
                }
                Token::Text(text) => {
                    self.at_group_start = false;
                    self.emit_text(text)?;
                }
            }
        }
        self.finish()
    }

    fn open_group(&mut self) -> Result<(), RtfError> {
        enforce(
            "rtf_group_depth",
            self.states.len() + 1,
            self.limits.max_group_depth,
        )?;
        self.pending_skip = 0;
        let mut inherited = self.state().clone();
        if inherited.destination == Destination::Picture {
            inherited.destination = Destination::Discard;
        }
        self.states.push(inherited);
        self.at_group_start = true;
        self.next_is_destination = false;
        Ok(())
    }

    fn close_group(&mut self) -> Result<(), RtfError> {
        self.at_group_start = false;
        self.pending_skip = 0;
        let closing = self
            .states
            .pop()
            .ok_or(RtfError::Malformed {
                reason: "a closing brace has no matching opening brace",
            })?
            .destination;
        if self.states.is_empty() {
            self.states.push(State {
                destination: Destination::Body,
                run: RunProperties::default(),
                paragraph: ParagraphProperties::default(),
                font_index: None,
                unicode_skip: 1,
            });
        }
        match closing {
            Destination::FontTable => self.fonts.commit(self.limits)?,
            Destination::Info | Destination::Generator => self.info.finish_field(),
            Destination::Picture => self.finish_picture()?,
            Destination::ListLevel => self.lists.end_level(),
            Destination::ListEntry | Destination::ListTable => {
                self.lists.end_list(self.limits)?;
            }
            Destination::ListOverrideEntry | Destination::ListOverrideTable => {
                self.lists.end_override();
            }
            Destination::LevelText => {}
            _ => {}
        }
        Ok(())
    }

    fn control_symbol(&mut self, symbol: u8, at_group_start: bool) -> Result<(), RtfError> {
        if symbol == b'*' {
            if at_group_start {
                self.next_is_destination = true;
                self.at_group_start = true;
            }
            return Ok(());
        }
        if self.consume_skip(1) {
            return Ok(());
        }
        match symbol {
            b'\\' | b'{' | b'}' => self.push_char(char::from(symbol)),
            b'~' => self.push_char('\u{00a0}'),
            b'_' => {
                let inline = InlineNode::NoBreakHyphen(NoBreakHyphen {
                    id: next_id(&mut self.ids)?,
                });
                self.push_inline(inline)
            }
            b'-' => {
                let inline = InlineNode::SoftHyphen(SoftHyphen {
                    id: next_id(&mut self.ids)?,
                });
                self.push_inline(inline)
            }
            b':' | b'|' => {
                self.losses
                    .record("rtf.index-entry", RtfModelOutcome::Omitted, self.limits)
            }
            b';' => self.separator(),
            _ => self.losses.record_named(
                "rtf.control-symbol.unknown",
                Some(&char::from(symbol).to_string()),
                RtfModelOutcome::Omitted,
                self.limits,
            ),
        }
    }

    fn separator(&mut self) -> Result<(), RtfError> {
        match self.state().destination {
            Destination::FontTable => self.fonts.commit(self.limits),
            Destination::ColorTable => self.colors.commit(self.limits),
            _ => self.push_char(';'),
        }
    }

    fn emit_text(&mut self, text: &[u8]) -> Result<(), RtfError> {
        let mut rest = text;
        while self.pending_skip > 0 {
            let Some((_, tail)) = rest.split_first() else {
                return Ok(());
            };
            self.pending_skip -= 1;
            rest = tail;
        }
        for byte in rest {
            if *byte == b';' {
                self.separator()?;
                continue;
            }
            self.emit_source_byte(*byte)?;
        }
        Ok(())
    }

    fn emit_source_byte(&mut self, byte: u8) -> Result<(), RtfError> {
        if self.state().destination == Destination::Picture {
            let limits = self.limits;
            if let Some(picture) = self.picture.as_mut() {
                picture.push_hex(&[byte], limits)?;
            }
            return Ok(());
        }
        if byte < 0x80 {
            return self.push_char(char::from(byte));
        }
        let page = self.active_code_page();
        match page {
            CodePageChoice::Single(page) => match page.decode(byte) {
                Some(character) => self.push_char(character),
                None => {
                    self.losses.record(
                        "rtf.text.undecodable-byte",
                        RtfModelOutcome::Degraded,
                        self.limits,
                    )?;
                    self.push_char('\u{fffd}')
                }
            },
            CodePageChoice::MultiByte => {
                self.losses.record(
                    "rtf.codepage.multibyte-unsupported",
                    RtfModelOutcome::Degraded,
                    self.limits,
                )?;
                self.push_char('\u{fffd}')
            }
            CodePageChoice::Unknown => {
                self.losses.record(
                    "rtf.codepage.unsupported",
                    RtfModelOutcome::Degraded,
                    self.limits,
                )?;
                self.push_char('\u{fffd}')
            }
        }
    }

    fn active_code_page(&self) -> CodePageChoice {
        let from_font = self
            .state()
            .font_index
            .or(self.default_font)
            .and_then(|index| self.fonts.get(index))
            .and_then(|font| font.charset)
            .and_then(charset_code_page);
        let number = from_font
            .or(self.declared_code_page)
            .unwrap_or(self.default_code_page);
        if let Some(page) = code_page::code_page(number) {
            return CodePageChoice::Single(page);
        }
        if is_multi_byte_code_page(number) {
            return CodePageChoice::MultiByte;
        }
        CodePageChoice::Unknown
    }

    fn push_char(&mut self, character: char) -> Result<(), RtfError> {
        match self.state().destination {
            Destination::Body => {
                self.scalar_values = self.scalar_values.saturating_add(1);
                enforce(
                    "rtf_text_scalar_values",
                    self.scalar_values,
                    self.limits.max_text_scalar_values,
                )?;
                let mut buffer = [0_u8; 4];
                let text = character.encode_utf8(&mut buffer);
                let properties = self.state().run.clone();
                self.body
                    .push_text(text, &properties, &mut self.ids, self.limits)
            }
            Destination::FontTable => {
                let mut buffer = [0_u8; 4];
                self.fonts.push_name(character.encode_utf8(&mut buffer));
                Ok(())
            }
            Destination::Info | Destination::Generator => {
                let mut buffer = [0_u8; 4];
                self.info.push(character.encode_utf8(&mut buffer));
                Ok(())
            }
            Destination::LevelText => {
                if let Some(level) = self.lists.level()
                    && level.level_text.len() + character.len_utf8() <= 255
                {
                    level.level_text.push(character);
                }
                Ok(())
            }
            Destination::Discard
            | Destination::ColorTable
            | Destination::Picture
            | Destination::ListTable
            | Destination::ListEntry
            | Destination::ListLevel
            | Destination::ListOverrideTable
            | Destination::ListOverrideEntry => Ok(()),
        }
    }

    fn push_inline(&mut self, inline: InlineNode) -> Result<(), RtfError> {
        if self.state().destination != Destination::Body {
            return Ok(());
        }
        self.body.push_inline(inline, &mut self.ids, self.limits)
    }

    fn consume_skip(&mut self, units: u32) -> bool {
        if self.pending_skip == 0 {
            return false;
        }
        self.pending_skip = self.pending_skip.saturating_sub(units);
        true
    }

    fn finish(mut self) -> Result<RtfImport, RtfError> {
        if self.pending_high_surrogate.take().is_some() {
            self.losses.record(
                "rtf.text.unpaired-surrogate",
                RtfModelOutcome::Degraded,
                self.limits,
            )?;
            self.push_char('\u{fffd}')?;
        }
        let trailing = self.state().paragraph.clone();
        self.emit_section()?;
        self.info.finish_field();
        let mut definitions = Definitions::default();

        let blocks = self.body.finish(trailing, &mut self.ids, self.limits)?;

        for (id, reference) in self.media {
            definitions.media.insert(id, reference);
        }
        for (id, abstract_numbering) in self.numbering {
            definitions
                .abstract_numbering
                .insert(id, abstract_numbering);
        }
        for (id, instance) in self.instances {
            definitions.numbering.insert(id, instance);
        }
        for font in self.fonts.in_declaration_order() {
            if font.name.is_empty() {
                continue;
            }
            definitions.font_table.push(FontDescriptor {
                name: font.name.clone(),
                alt_name: None,
                panose1: None,
                charset: font.charset.map(|charset| format!("{charset:02X}")),
                family: font.family,
                pitch: font.pitch,
                sig: crate::docs::model::v1::FontSig::default(),
                not_true_type: false,
                embedded: crate::docs::model::v1::EmbeddedFontSet::default(),
            });
        }
        definitions.sections = std::mem::take(&mut self.sections);

        let document_id = next_id(&mut self.ids)?;
        let mut document =
            Document::new(document_id, blocks, definitions).map_err(|error| RtfError::Model {
                reason: error.to_string(),
            })?;
        let properties = DocumentProperties {
            core: self.info.core.clone(),
            app: self.info.app.clone(),
            custom: Vec::new(),
        };
        if !properties.is_empty() {
            document = document
                .with_properties(properties)
                .map_err(|error| RtfError::Model {
                    reason: error.to_string(),
                })?;
        }
        Ok(RtfImport {
            document,
            resources: self.resources,
            report: self.losses.finish(),
            version: self.version,
        })
    }

    fn emit_section(&mut self) -> Result<SectionId, RtfError> {
        if !self.setup.declared {
            self.losses.record(
                "rtf.section.defaulted",
                RtfModelOutcome::Degraded,
                self.limits,
            )?;
        }
        let setup = self.setup;
        let id = SectionId::new(next_id(&mut self.ids)?);
        let boundary = SectionBoundary {
            id,
            page_size: PageSize {
                width_twips: setup.width_twips.clamp(1, 31_680),
                height_twips: setup.height_twips.clamp(1, 31_680),
            },
            page_margins: PageMargins {
                top_twips: setup.top_twips.clamp(0, 31_680),
                bottom_twips: setup.bottom_twips.clamp(0, 31_680),
                start_twips: setup.left_twips.clamp(0, 31_680),
                end_twips: setup.right_twips.clamp(0, 31_680),
                header_twips: setup.header_twips.map(|value| value.clamp(0, 31_680)),
                footer_twips: setup.footer_twips.map(|value| value.clamp(0, 31_680)),
                gutter_twips: setup.gutter_twips.map(|value| value.clamp(0, 31_680)),
            },
            columns: SectionColumns {
                count: setup.column_count.clamp(1, 64),
                space_twips: setup.column_space.map(|value| value.clamp(0, 31_680)),
                separator: setup.column_separator.then_some(true),
                equal_width: None,
                columns: Vec::new(),
            },
            headers: Vec::new(),
            footers: Vec::new(),
            section_type: None,
            title_page: None,
            vertical_alignment: None,
            page_numbering: crate::docs::model::v1::PageNumbering::default(),
            doc_grid: crate::docs::model::v1::DocGrid::default(),
            orientation: setup
                .landscape
                .then_some(PageOrientation::Landscape)
                .or(Some(PageOrientation::Portrait)),
            paper_source: crate::docs::model::v1::PaperSource::default(),
            page_borders: crate::docs::model::v1::PageBorders::default(),
            line_numbering: crate::docs::model::v1::LineNumbering::default(),
            watermark: None,
            footnote_props: crate::docs::model::v1::NoteProperties::default(),
            endnote_props: crate::docs::model::v1::NoteProperties::default(),
            text_direction: None,
            bidi: false,
            section_change: None,
        };
        self.sections.push(boundary);
        Ok(id)
    }
}

#[derive(Clone, Copy, Debug)]
enum CodePageChoice {
    Single(CodePage),
    MultiByte,
    Unknown,
}

const fn charset_code_page(charset: i32) -> Option<u16> {
    Some(match charset {
        0 => 1252,
        77 => 10_000,
        128 => 932,
        129 => 949,
        130 => 1361,
        134 => 936,
        136 => 950,
        161 => 1253,
        162 => 1254,
        163 => 1258,
        177 => 1255,
        178 => 1256,
        186 => 1257,
        204 => 1251,
        222 => 874,
        238 => 1250,
        254 => 437,
        255 => 850,
        _ => return None,
    })
}

const fn is_multi_byte_code_page(number: u16) -> bool {
    matches!(number, 932 | 936 | 949 | 950 | 1361 | 54_936)
}

fn namespace_of(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

mod control_words;
