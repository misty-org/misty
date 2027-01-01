use std::error::Error;
use std::fmt;

use crate::docs::model::NodeId;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ModelError {
    ZeroNodeId,
    InvalidNodeId,
    IdSpaceExhausted,
    UnsupportedSchemaVersion(u32),
    EmptyDocumentBody,
    DuplicateNodeId(NodeId),
    EmptyTextRun,
    AdjacentEquivalentTextRuns(NodeId),
    InvalidGraphemeOffset {
        offset: usize,
        length: usize,
    },
    InvalidGraphemeRange {
        start: usize,
        end: usize,
    },
    UnknownParagraph(NodeId),
    ParagraphsNotAdjacent {
        first: NodeId,
        second: NodeId,
    },
    GraphemeCountOverflow(NodeId),
    DanglingStyleRef(NodeId),
    DanglingNumberingRef(NodeId),
    DanglingAbstractNumberingRef(NodeId),
    DanglingMediaRef(NodeId),
    DanglingSectionRef(NodeId),
    NumberingLevelUndefined {
        reference: NodeId,
        level: u8,
    },
    StyleBasedOnCycle(NodeId),
    StyleBasedOnKindMismatch {
        style: NodeId,
        based_on: NodeId,
    },
    PropertyValueOutOfDomain {
        property: &'static str,
    },
    EmptyHyperlink(NodeId),
    NestedHyperlink(NodeId),
    GraphemeOffsetOutOfRange {
        node: NodeId,
        offset: u32,
        length: u32,
    },
    UnsupportedV0Extensions,
    EmptyTable(NodeId),
    EmptyTableRow(NodeId),
    EmptyTableCell(NodeId),
    TableNestingTooDeep(NodeId),
    NestedField(NodeId),
    EmptyTextBox(NodeId),
    TextBoxNestingTooDeep(NodeId),
    DanglingNoteRef(NodeId),
    DanglingHeaderFooterRef(NodeId),
    DanglingCommentRef(NodeId),
    EmptyRevision(NodeId),
    RevisionNestingTooDeep(NodeId),
    DanglingBookmarkRef(NodeId),
    DanglingFieldRangeRef(NodeId),
    UnbalancedFieldRange(NodeId),
    DuplicateFieldRangeMarker(NodeId),
    OverlappingFieldRanges(NodeId),
    EmptySdt(NodeId),
    SdtNestingTooDeep(NodeId),
    GroupNestingTooDeep(NodeId),
    DanglingChartObjectRef(NodeId),
}

impl fmt::Display for ModelError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroNodeId => formatter.write_str("node ID must be non-zero"),
            Self::InvalidNodeId => formatter.write_str("node ID must be 32 lowercase hex digits"),
            Self::IdSpaceExhausted => formatter.write_str("node ID counter is exhausted"),
            Self::UnsupportedSchemaVersion(version) => {
                write!(formatter, "unsupported schema version {version}")
            }
            Self::EmptyDocumentBody => formatter.write_str("document body must not be empty"),
            Self::DuplicateNodeId(id) => write!(formatter, "duplicate node ID {id}"),
            Self::EmptyTextRun => formatter.write_str("text runs must not be empty"),
            Self::AdjacentEquivalentTextRuns(id) => {
                write!(formatter, "paragraph {id} has non-normalized text runs")
            }
            Self::InvalidGraphemeOffset { offset, length } => {
                write!(
                    formatter,
                    "grapheme offset {offset} exceeds length {length}"
                )
            }
            Self::InvalidGraphemeRange { start, end } => {
                write!(formatter, "grapheme range {start}..{end} is invalid")
            }
            Self::UnknownParagraph(id) => write!(formatter, "paragraph {id} does not exist"),
            Self::ParagraphsNotAdjacent { first, second } => {
                write!(
                    formatter,
                    "paragraphs {first} and {second} are not adjacent"
                )
            }
            Self::GraphemeCountOverflow(id) => {
                write!(
                    formatter,
                    "paragraph {id} exceeds addressable grapheme count"
                )
            }
            Self::DanglingStyleRef(id) => {
                write!(formatter, "style reference {id} does not resolve")
            }
            Self::DanglingNumberingRef(id) => {
                write!(formatter, "numbering reference {id} does not resolve")
            }
            Self::DanglingAbstractNumberingRef(id) => {
                write!(
                    formatter,
                    "abstract numbering reference {id} does not resolve"
                )
            }
            Self::DanglingMediaRef(id) => {
                write!(formatter, "media reference {id} does not resolve")
            }
            Self::DanglingSectionRef(id) => {
                write!(formatter, "section reference {id} does not resolve")
            }
            Self::NumberingLevelUndefined { reference, level } => {
                write!(
                    formatter,
                    "numbering reference {reference} level {level} is undefined"
                )
            }
            Self::StyleBasedOnCycle(id) => write!(formatter, "style {id} basedOn chain is cyclic"),
            Self::StyleBasedOnKindMismatch { style, based_on } => {
                write!(
                    formatter,
                    "style {style} inherits mismatched kind from {based_on}"
                )
            }
            Self::PropertyValueOutOfDomain { property } => {
                write!(formatter, "property {property} value is out of domain")
            }
            Self::EmptyHyperlink(id) => write!(formatter, "hyperlink {id} has no inline content"),
            Self::NestedHyperlink(id) => {
                write!(formatter, "hyperlink {id} is nested in a hyperlink")
            }
            Self::GraphemeOffsetOutOfRange {
                node,
                offset,
                length,
            } => write!(
                formatter,
                "grapheme offset {offset} exceeds node {node} length {length}"
            ),
            Self::UnsupportedV0Extensions => {
                formatter.write_str("v0 extension map cannot be represented in schema v1")
            }
            Self::EmptyTable(id) => write!(formatter, "table {id} has no rows"),
            Self::EmptyTableRow(id) => write!(formatter, "table row {id} has no cells"),
            Self::EmptyTableCell(id) => write!(formatter, "table cell {id} has no block content"),
            Self::TableNestingTooDeep(id) => {
                write!(
                    formatter,
                    "table {id} nests deeper than the supported bound"
                )
            }
            Self::NestedField(id) => {
                write!(formatter, "field {id} is nested in a hyperlink or field")
            }
            Self::EmptyTextBox(id) => write!(formatter, "text box {id} has no block content"),
            Self::TextBoxNestingTooDeep(id) => {
                write!(
                    formatter,
                    "text box {id} nests deeper than the supported bound"
                )
            }
            Self::DanglingNoteRef(id) => {
                write!(formatter, "note reference {id} does not resolve")
            }
            Self::DanglingHeaderFooterRef(id) => {
                write!(formatter, "header/footer reference {id} does not resolve")
            }
            Self::DanglingCommentRef(id) => {
                write!(formatter, "comment reference {id} does not resolve")
            }
            Self::EmptyRevision(id) => write!(formatter, "revision {id} has no inline content"),
            Self::RevisionNestingTooDeep(id) => {
                write!(
                    formatter,
                    "revision {id} nests deeper than the supported bound"
                )
            }
            Self::DanglingBookmarkRef(id) => {
                write!(formatter, "bookmark reference {id} does not resolve")
            }
            Self::DanglingFieldRangeRef(id) => {
                write!(formatter, "field range reference {id} does not resolve")
            }
            Self::UnbalancedFieldRange(id) => {
                write!(formatter, "field range marker {id} has no matching partner")
            }
            Self::DuplicateFieldRangeMarker(id) => {
                write!(formatter, "field range marker {id} is a duplicate")
            }
            Self::OverlappingFieldRanges(id) => {
                write!(formatter, "field range at {id} nests in or crosses another")
            }
            Self::EmptySdt(id) => write!(formatter, "content control {id} has no content"),
            Self::SdtNestingTooDeep(id) => {
                write!(
                    formatter,
                    "content control {id} nests deeper than the supported bound"
                )
            }
            Self::GroupNestingTooDeep(id) => {
                write!(
                    formatter,
                    "group {id} nests deeper than the supported bound"
                )
            }
            Self::DanglingChartObjectRef(id) => {
                write!(
                    formatter,
                    "chart projection anchor {id} is not an embedded chart object"
                )
            }
        }
    }
}

impl Error for ModelError {}
