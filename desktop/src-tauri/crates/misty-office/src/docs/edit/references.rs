use crate::docs::model::NodeId;
use crate::docs::model::v1::{
    Field, FieldKind, InlineNode, Paragraph, ParagraphProperties, Run, RunProperties, Style,
    StyleId, StyleKind,
};

use crate::docs::edit::EditError;

pub const CAPTION_STYLE_NAME: &str = "Caption";

pub const REFERENCE_BOOKMARK_PREFIX: &str = "_Ref";

pub const BUILT_IN_CAPTION_LABELS: [&str; 3] = ["Figure", "Table", "Equation"];

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CaptionNumberFormat {
    #[default]
    Arabic,
    UpperRoman,
    LowerRoman,
    UpperLetter,
    LowerLetter,
}

impl CaptionNumberFormat {
    #[must_use]
    pub const fn switch(self) -> &'static str {
        match self {
            Self::Arabic => "\\* ARABIC",
            Self::UpperRoman => "\\* ROMAN",
            Self::LowerRoman => "\\* roman",
            Self::UpperLetter => "\\* ALPHABETIC",
            Self::LowerLetter => "\\* alphabetic",
        }
    }

    #[must_use]
    pub const fn wire_name(self) -> &'static str {
        match self {
            Self::Arabic => "arabic",
            Self::UpperRoman => "upperRoman",
            Self::LowerRoman => "lowerRoman",
            Self::UpperLetter => "upperLetter",
            Self::LowerLetter => "lowerLetter",
        }
    }

    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        [
            Self::Arabic,
            Self::UpperRoman,
            Self::LowerRoman,
            Self::UpperLetter,
            Self::LowerLetter,
        ]
        .into_iter()
        .find(|format| format.wire_name().eq_ignore_ascii_case(name))
    }

    #[must_use]
    pub fn render(self, number: u32) -> String {
        if number == 0 {
            return "0".to_owned();
        }
        match self {
            Self::Arabic => number.to_string(),
            Self::UpperRoman => roman_numeral(number, true),
            Self::LowerRoman => roman_numeral(number, false),
            Self::UpperLetter => alphabetic(number, b'A'),
            Self::LowerLetter => alphabetic(number, b'a'),
        }
    }
}

fn roman_numeral(number: u32, upper: bool) -> String {
    const VALUES: [(u32, &str, &str); 13] = [
        (1000, "M", "m"),
        (900, "CM", "cm"),
        (500, "D", "d"),
        (400, "CD", "cd"),
        (100, "C", "c"),
        (90, "XC", "xc"),
        (50, "L", "l"),
        (40, "XL", "xl"),
        (10, "X", "x"),
        (9, "IX", "ix"),
        (5, "V", "v"),
        (4, "IV", "iv"),
        (1, "I", "i"),
    ];
    if number > 3_999 {
        return number.to_string();
    }
    let mut left = number;
    let mut out = String::new();
    for (value, up, low) in VALUES {
        while left >= value {
            out.push_str(if upper { up } else { low });
            left -= value;
        }
    }
    out
}

fn alphabetic(number: u32, first: u8) -> String {
    let mut left = number;
    let mut letters = Vec::new();
    while left > 0 {
        let index = (left - 1) % 26;
        letters.push(first + u8::try_from(index).unwrap_or(0));
        left = (left - 1) / 26;
    }
    letters.reverse();
    String::from_utf8(letters).unwrap_or_else(|_| number.to_string())
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CaptionPosition {
    Above,
    #[default]
    Below,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CaptionSeparator {
    #[default]
    Hyphen,
    Period,
    Colon,
    EmDash,
    EnDash,
}

impl CaptionSeparator {
    #[must_use]
    pub const fn text(self) -> &'static str {
        match self {
            Self::Hyphen => "-",
            Self::Period => ".",
            Self::Colon => ":",
            Self::EmDash => "\u{2014}",
            Self::EnDash => "\u{2013}",
        }
    }

    #[must_use]
    pub const fn wire_name(self) -> &'static str {
        match self {
            Self::Hyphen => "hyphen",
            Self::Period => "period",
            Self::Colon => "colon",
            Self::EmDash => "emDash",
            Self::EnDash => "enDash",
        }
    }

    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        [
            Self::Hyphen,
            Self::Period,
            Self::Colon,
            Self::EmDash,
            Self::EnDash,
        ]
        .into_iter()
        .find(|separator| separator.wire_name().eq_ignore_ascii_case(name))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CaptionChapter {
    pub heading_level: u8,
    pub separator: CaptionSeparator,
}

#[derive(Clone, Debug)]
pub struct CaptionSpec {
    pub label: String,
    pub text: String,
    pub position: CaptionPosition,
    pub exclude_label: bool,
    pub number_format: CaptionNumberFormat,
    pub chapter: Option<CaptionChapter>,
}

impl CaptionSpec {
    #[must_use]
    pub fn sequence_instruction(&self) -> String {
        let mut instruction = format!(
            " SEQ {} {}",
            quote_field_argument(&self.label),
            self.number_format.switch()
        );
        if let Some(chapter) = self.chapter {
            instruction.push_str(&format!(" \\s {}", chapter.heading_level));
        }
        instruction.push(' ');
        instruction
    }

    #[must_use]
    pub fn chapter_instruction(&self) -> Option<String> {
        self.chapter
            .map(|chapter| format!(" STYLEREF {} \\s ", chapter.heading_level))
    }
}

#[must_use]
pub fn quote_field_argument(argument: &str) -> String {
    if argument.is_empty()
        || argument
            .chars()
            .any(|c| c.is_whitespace() || c == '"' || c == '\\')
    {
        format!("\"{}\"", argument.replace('"', ""))
    } else {
        argument.to_owned()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReferenceTo {
    EntireCaption,
    LabelAndNumber,
    CaptionTextOnly,
    PageNumber,
    AboveBelow,
    ParagraphText,
    ParagraphNumber,
    ParagraphNumberNoContext,
    ParagraphNumberFullContext,
}

impl ReferenceTo {
    #[must_use]
    pub const fn wire_name(self) -> &'static str {
        match self {
            Self::EntireCaption => "entireCaption",
            Self::LabelAndNumber => "labelAndNumber",
            Self::CaptionTextOnly => "captionText",
            Self::PageNumber => "pageNumber",
            Self::AboveBelow => "aboveBelow",
            Self::ParagraphText => "paragraphText",
            Self::ParagraphNumber => "paragraphNumber",
            Self::ParagraphNumberNoContext => "paragraphNumberNoContext",
            Self::ParagraphNumberFullContext => "paragraphNumberFullContext",
        }
    }

    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        [
            Self::EntireCaption,
            Self::LabelAndNumber,
            Self::CaptionTextOnly,
            Self::PageNumber,
            Self::AboveBelow,
            Self::ParagraphText,
            Self::ParagraphNumber,
            Self::ParagraphNumberNoContext,
            Self::ParagraphNumberFullContext,
        ]
        .into_iter()
        .find(|to| to.wire_name().eq_ignore_ascii_case(name))
    }

    #[must_use]
    pub const fn is_layout_derived(self) -> bool {
        matches!(self, Self::PageNumber | Self::AboveBelow)
    }

    #[must_use]
    pub fn instruction(self, bookmark: &str, hyperlink: bool) -> String {
        let keyword = if self == Self::PageNumber {
            "PAGEREF"
        } else {
            "REF"
        };
        let mut instruction = format!(" {keyword} {}", quote_field_argument(bookmark));
        match self {
            Self::AboveBelow => instruction.push_str(" \\p"),
            Self::ParagraphNumber => instruction.push_str(" \\r"),
            Self::ParagraphNumberNoContext => instruction.push_str(" \\n"),
            Self::ParagraphNumberFullContext => instruction.push_str(" \\w"),
            Self::EntireCaption
            | Self::LabelAndNumber
            | Self::CaptionTextOnly
            | Self::PageNumber
            | Self::ParagraphText => {}
        }
        if hyperlink {
            instruction.push_str(" \\h");
        }
        instruction.push(' ');
        instruction
    }
}

pub fn caption_inlines(
    spec: &CaptionSpec,
    number: &str,
    chapter_number: &str,
    next_id: &mut impl FnMut() -> Result<NodeId, EditError>,
) -> Result<Vec<InlineNode>, EditError> {
    let mut inlines = Vec::new();
    if !spec.exclude_label {
        inlines.push(text_run(next_id()?, &format!("{} ", spec.label)));
    }
    if let (Some(chapter), Some(instruction)) = (spec.chapter, spec.chapter_instruction()) {
        inlines.push(InlineNode::Field(Box::new(field_node(
            next_id()?,
            next_id()?,
            instruction,
            chapter_number,
        )?)));
        inlines.push(text_run(next_id()?, chapter.separator.text()));
    }
    inlines.push(InlineNode::Field(Box::new(field_node(
        next_id()?,
        next_id()?,
        spec.sequence_instruction(),
        number,
    )?)));
    if !spec.text.is_empty() {
        inlines.push(text_run(next_id()?, &spec.text));
    }
    Ok(inlines)
}

pub fn caption_paragraph(
    id: NodeId,
    style: Option<StyleId>,
    spec: &CaptionSpec,
    number: &str,
    chapter_number: &str,
    next_id: &mut impl FnMut() -> Result<NodeId, EditError>,
) -> Result<Paragraph, EditError> {
    let properties = ParagraphProperties {
        style_ref: style,
        keep_next: Some(spec.position == CaptionPosition::Above),
        ..ParagraphProperties::default()
    };
    Ok(Paragraph {
        id,
        properties: properties.into(),
        inlines: caption_inlines(spec, number, chapter_number, next_id)?,
    })
}

pub fn reference_field(
    id: NodeId,
    result_id: NodeId,
    to: ReferenceTo,
    bookmark: &str,
    hyperlink: bool,
    result_text: &str,
) -> Result<Field, EditError> {
    field_node(
        id,
        result_id,
        to.instruction(bookmark, hyperlink),
        result_text,
    )
}

#[must_use]
pub fn above_below(target_order: usize, reference_order: usize) -> &'static str {
    if target_order <= reference_order {
        "above"
    } else {
        "below"
    }
}

#[must_use]
pub fn caption_style(based_on: Option<StyleId>) -> Style {
    let run = RunProperties {
        bold: Some(true),
        size_half_points: Some(18),
        ..RunProperties::default()
    };
    let paragraph = ParagraphProperties {
        keep_next: Some(true),
        ..ParagraphProperties::default()
    };
    Style {
        kind: StyleKind::Paragraph,
        is_default: false,
        name: Some(CAPTION_STYLE_NAME.to_owned()),
        aliases: None,
        based_on,
        next: None,
        link: None,
        hidden: false,
        ui_priority: Some(35),
        semi_hidden: false,
        unhide_when_used: true,
        q_format: true,
        locked: false,
        paragraph: Some(paragraph),
        run: Some(run),
        table: None,
        table_row: None,
        table_cell: None,
        conditional: Vec::new(),
        custom_style: false,
    }
}

fn text_run(id: NodeId, text: &str) -> InlineNode {
    InlineNode::Run(Run {
        id,
        properties: RunProperties::default().into(),
        text: text.to_owned(),
    })
}

fn field_node(
    id: NodeId,
    result_id: NodeId,
    instruction: String,
    result: &str,
) -> Result<Field, EditError> {
    if instruction.len() > crate::docs::model::v1::MAX_FIELD_INSTRUCTION_BYTES {
        return Err(EditError::ValueTooLarge);
    }
    let kind = FieldKind::parse(&instruction);
    let inlines = if result.is_empty() {
        Vec::new()
    } else {
        vec![text_run(result_id, result)]
    };
    Ok(Field {
        id,
        instruction,
        kind,
        inlines,
        form: None,
        update: crate::docs::model::v1::FieldUpdateState::default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids() -> impl FnMut() -> Result<NodeId, EditError> {
        let mut next = 1u64;
        move || {
            next += 1;
            NodeId::from_parts(70, next).map_err(|_| EditError::IdExhausted)
        }
    }

    fn spec(label: &str) -> CaptionSpec {
        CaptionSpec {
            label: label.to_owned(),
            text: ": Wiring diagram".to_owned(),
            position: CaptionPosition::Below,
            exclude_label: false,
            number_format: CaptionNumberFormat::Arabic,
            chapter: None,
        }
    }

    #[test]
    fn a_caption_writes_words_own_seq_instruction() {
        assert_eq!(
            spec("Figure").sequence_instruction(),
            " SEQ Figure \\* ARABIC "
        );
    }

    #[test]
    fn a_label_with_a_space_is_quoted_like_word_quotes_it() {
        assert_eq!(
            spec("Code Listing").sequence_instruction(),
            " SEQ \"Code Listing\" \\* ARABIC "
        );
    }

    #[test]
    fn include_chapter_number_writes_the_restart_switch_and_a_styleref() {
        let mut spec = spec("Figure");
        spec.chapter = Some(CaptionChapter {
            heading_level: 1,
            separator: CaptionSeparator::Hyphen,
        });
        assert_eq!(spec.sequence_instruction(), " SEQ Figure \\* ARABIC \\s 1 ");
        assert_eq!(
            spec.chapter_instruction().as_deref(),
            Some(" STYLEREF 1 \\s ")
        );
    }

    #[test]
    fn a_caption_paragraph_is_label_then_seq_then_text() {
        let mut next = ids();
        let inlines = caption_inlines(&spec("Figure"), "1", "", &mut next).expect("inlines");
        assert_eq!(inlines.len(), 3);
        match &inlines[0] {
            InlineNode::Run(run) => assert_eq!(run.text, "Figure "),
            other => panic!("expected a label run, got {other:?}"),
        }
        match &inlines[1] {
            InlineNode::Field(field) => {
                assert_eq!(
                    field.kind,
                    FieldKind::Seq {
                        name: "Figure".to_owned()
                    }
                );
                match &field.inlines[..] {
                    [InlineNode::Run(run)] => assert_eq!(run.text, "1"),
                    other => panic!("expected one cached run, got {other:?}"),
                }
            }
            other => panic!("expected a SEQ field, got {other:?}"),
        }
        match &inlines[2] {
            InlineNode::Run(run) => assert_eq!(run.text, ": Wiring diagram"),
            other => panic!("expected the author's text, got {other:?}"),
        }
    }

    #[test]
    fn exclude_label_drops_the_label_run_but_keeps_the_counter_per_label() {
        let mut spec = spec("Figure");
        spec.exclude_label = true;
        let mut next = ids();
        let inlines = caption_inlines(&spec, "1", "", &mut next).expect("inlines");
        assert!(
            !inlines.iter().any(|inline| matches!(
                inline,
                InlineNode::Run(run) if run.text.contains("Figure")
            )),
            "the literal label run must be gone"
        );
        match &inlines[0] {
            InlineNode::Field(field) => assert_eq!(
                field.kind,
                FieldKind::Seq {
                    name: "Figure".to_owned()
                }
            ),
            other => panic!("the SEQ field must still name the label, got {other:?}"),
        }
    }

    #[test]
    fn chapter_numbering_orders_styleref_separator_seq() {
        let mut spec = spec("Figure");
        spec.chapter = Some(CaptionChapter {
            heading_level: 2,
            separator: CaptionSeparator::Period,
        });
        let mut next = ids();
        let inlines = caption_inlines(&spec, "3", "2", &mut next).expect("inlines");
        let kinds: Vec<&str> = inlines
            .iter()
            .map(|inline| match inline {
                InlineNode::Run(_) => "run",
                InlineNode::Field(_) => "field",
                _ => "other",
            })
            .collect();
        assert_eq!(kinds, ["run", "field", "run", "field", "run"]);
        match (&inlines[1], &inlines[2]) {
            (InlineNode::Field(styleref), InlineNode::Run(separator)) => {
                assert_eq!(styleref.instruction, " STYLEREF 2 \\s ");
                assert_eq!(separator.text, ".");
            }
            other => panic!("expected STYLEREF then a separator, got {other:?}"),
        }
    }

    #[test]
    fn every_reference_kind_writes_the_instruction_word_writes() {
        let cases = [
            (ReferenceTo::EntireCaption, " REF _Ref1 "),
            (ReferenceTo::LabelAndNumber, " REF _Ref1 "),
            (ReferenceTo::CaptionTextOnly, " REF _Ref1 "),
            (ReferenceTo::PageNumber, " PAGEREF _Ref1 "),
            (ReferenceTo::AboveBelow, " REF _Ref1 \\p "),
            (ReferenceTo::ParagraphText, " REF _Ref1 "),
            (ReferenceTo::ParagraphNumber, " REF _Ref1 \\r "),
            (ReferenceTo::ParagraphNumberNoContext, " REF _Ref1 \\n "),
            (ReferenceTo::ParagraphNumberFullContext, " REF _Ref1 \\w "),
        ];
        for (to, expected) in cases {
            assert_eq!(
                to.instruction("_Ref1", false),
                expected,
                "instruction for {}",
                to.wire_name()
            );
        }
    }

    #[test]
    fn insert_as_hyperlink_appends_the_h_switch_last() {
        assert_eq!(
            ReferenceTo::PageNumber.instruction("_Ref1", true),
            " PAGEREF _Ref1 \\h "
        );
        assert_eq!(
            ReferenceTo::AboveBelow.instruction("_Ref1", true),
            " REF _Ref1 \\p \\h "
        );
    }

    #[test]
    fn a_reference_field_projects_to_the_typed_kind_the_model_knows() {
        let field = reference_field(
            NodeId::from_parts(70, 1).expect("a fresh id"),
            NodeId::from_parts(70, 2).expect("a fresh id"),
            ReferenceTo::PageNumber,
            "_Ref1",
            true,
            "7",
        )
        .expect("field");
        assert_eq!(
            field.kind,
            FieldKind::PageRef {
                bookmark: "_Ref1".to_owned()
            }
        );
        match &field.inlines[..] {
            [InlineNode::Run(run)] => assert_eq!(run.text, "7"),
            other => panic!("expected the cached page number, got {other:?}"),
        }
    }

    #[test]
    fn a_field_with_no_computed_result_has_no_cached_run_rather_than_an_empty_one() {
        let field = reference_field(
            NodeId::from_parts(70, 1).expect("a fresh id"),
            NodeId::from_parts(70, 2).expect("a fresh id"),
            ReferenceTo::PageNumber,
            "_Ref1",
            false,
            "",
        )
        .expect("field");
        assert!(field.inlines.is_empty());
    }

    #[test]
    fn number_formats_render_the_sequences_word_renders() {
        assert_eq!(CaptionNumberFormat::Arabic.render(12), "12");
        assert_eq!(CaptionNumberFormat::UpperRoman.render(4), "IV");
        assert_eq!(CaptionNumberFormat::LowerRoman.render(9), "ix");
        assert_eq!(CaptionNumberFormat::UpperLetter.render(1), "A");
        assert_eq!(CaptionNumberFormat::UpperLetter.render(27), "AA");
        assert_eq!(CaptionNumberFormat::LowerLetter.render(26), "z");
        assert_eq!(CaptionNumberFormat::UpperRoman.render(4_000), "4000");
        assert_eq!(CaptionNumberFormat::Arabic.render(0), "0");
    }

    #[test]
    fn wire_names_round_trip_for_every_variant() {
        for format in [
            CaptionNumberFormat::Arabic,
            CaptionNumberFormat::UpperRoman,
            CaptionNumberFormat::LowerRoman,
            CaptionNumberFormat::UpperLetter,
            CaptionNumberFormat::LowerLetter,
        ] {
            assert_eq!(CaptionNumberFormat::parse(format.wire_name()), Some(format));
        }
        for separator in [
            CaptionSeparator::Hyphen,
            CaptionSeparator::Period,
            CaptionSeparator::Colon,
            CaptionSeparator::EmDash,
            CaptionSeparator::EnDash,
        ] {
            assert_eq!(
                CaptionSeparator::parse(separator.wire_name()),
                Some(separator)
            );
        }
        for to in [
            ReferenceTo::EntireCaption,
            ReferenceTo::LabelAndNumber,
            ReferenceTo::CaptionTextOnly,
            ReferenceTo::PageNumber,
            ReferenceTo::AboveBelow,
            ReferenceTo::ParagraphText,
            ReferenceTo::ParagraphNumber,
            ReferenceTo::ParagraphNumberNoContext,
            ReferenceTo::ParagraphNumberFullContext,
        ] {
            assert_eq!(ReferenceTo::parse(to.wire_name()), Some(to));
        }
    }

    #[test]
    fn only_the_layout_derived_reference_kinds_say_so() {
        assert!(ReferenceTo::PageNumber.is_layout_derived());
        assert!(ReferenceTo::AboveBelow.is_layout_derived());
        assert!(!ReferenceTo::EntireCaption.is_layout_derived());
        assert!(!ReferenceTo::ParagraphNumber.is_layout_derived());
    }

    #[test]
    fn above_below_follows_document_order() {
        assert_eq!(above_below(2, 9), "above");
        assert_eq!(above_below(9, 2), "below");
        assert_eq!(above_below(4, 4), "above");
    }

    #[test]
    fn a_caption_above_its_item_keeps_with_the_next_block() {
        let mut above = spec("Table");
        above.position = CaptionPosition::Above;
        let mut next = ids();
        let paragraph = caption_paragraph(
            NodeId::from_parts(70, 1).expect("a fresh id"),
            None,
            &above,
            "1",
            "",
            &mut next,
        )
        .expect("paragraph");
        assert_eq!(paragraph.properties.get().keep_next, Some(true));
    }
}
