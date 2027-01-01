// SPDX-License-Identifier: Apache-2.0

use std::collections::BTreeMap;

pub const MAX_REPAIRS: usize = 64;

pub const MAX_DETAIL_BYTES: usize = 128;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum PartRole {
    MainDocument,
    Styles,
    Numbering,
    Theme,
    Settings,
    FontTable,
    Footnotes,
    Endnotes,
    Comments,
    Header,
    Footer,
    Chart,
    Media,
    DocumentProperties,
    RetainedPart,
}

impl PartRole {
    #[must_use]
    pub const fn describe(self) -> &'static str {
        match self {
            Self::MainDocument => "the document text",
            Self::Styles => "the style definitions",
            Self::Numbering => "the list and numbering definitions",
            Self::Theme => "the theme fonts and colours",
            Self::Settings => "the document settings",
            Self::FontTable => "the font table",
            Self::Footnotes => "the footnotes",
            Self::Endnotes => "the endnotes",
            Self::Comments => "the comments",
            Self::Header => "a page header",
            Self::Footer => "a page footer",
            Self::Chart => "a chart",
            Self::Media => "an image",
            Self::DocumentProperties => "the document properties",
            Self::RetainedPart => "an extra part of the file",
        }
    }

    const fn consequence(self) -> &'static str {
        match self {
            Self::MainDocument => "",
            Self::Styles => "text is shown with default formatting",
            Self::Numbering => "lists are shown without their numbers and bullets",
            Self::Theme => "default fonts and colours are used",
            Self::Settings => "default settings are used",
            Self::FontTable => "fonts are matched by name instead",
            Self::Footnotes => "footnote text is not shown",
            Self::Endnotes => "endnote text is not shown",
            Self::Comments => "comments are not shown",
            Self::Header => "that header is blank",
            Self::Footer => "that footer is blank",
            Self::Chart => "the chart is not shown",
            Self::Media => "a placeholder is shown in its place",
            Self::DocumentProperties => "the title and author are blank",
            Self::RetainedPart => "it will not be written back when you save",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Severity {
    Structural,
    ContentDropped,
    BodyLost,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum RepairKind {
    ArchiveDirectoryRebuilt,
    ContentTypeManifestInferred,
    PackageRelationshipsInferred,
    MainDocumentLocatedByName,
    MainDocumentContentTypeIgnored,
    MainDocumentAmbiguous,
    PartMissing,
    PartUnparsable,
    BodyStoppedAtDamage,
    BodyUnreadable,
    BodyMissing,
    NotWordprocessingMl,
    DoctypeRemoved,
    XmlDeclarationNormalized,
    InvalidTextBytesReplaced,
    UndeclaredEntityRemoved,
    StrayEndTagRemoved,
    UnclosedElementClosed,
    TrailingBytesDiscarded,
    MalformedMarkupEscaped,
    FurtherRepairs,
}

impl RepairKind {
    #[must_use]
    pub const fn token(self) -> &'static str {
        match self {
            Self::ArchiveDirectoryRebuilt => "archive-directory-rebuilt",
            Self::ContentTypeManifestInferred => "content-type-manifest-inferred",
            Self::PackageRelationshipsInferred => "package-relationships-inferred",
            Self::MainDocumentLocatedByName => "main-document-located-by-name",
            Self::MainDocumentContentTypeIgnored => "main-document-content-type-ignored",
            Self::MainDocumentAmbiguous => "main-document-ambiguous",
            Self::PartMissing => "part-missing",
            Self::PartUnparsable => "part-unparsable",
            Self::BodyStoppedAtDamage => "body-stopped-at-damage",
            Self::BodyUnreadable => "body-unreadable",
            Self::BodyMissing => "body-missing",
            Self::NotWordprocessingMl => "not-wordprocessingml",
            Self::DoctypeRemoved => "doctype-removed",
            Self::XmlDeclarationNormalized => "xml-declaration-normalized",
            Self::InvalidTextBytesReplaced => "invalid-text-bytes-replaced",
            Self::UndeclaredEntityRemoved => "undeclared-entity-removed",
            Self::StrayEndTagRemoved => "stray-end-tag-removed",
            Self::UnclosedElementClosed => "unclosed-element-closed",
            Self::TrailingBytesDiscarded => "trailing-bytes-discarded",
            Self::MalformedMarkupEscaped => "malformed-markup-escaped",
            Self::FurtherRepairs => "further-repairs",
        }
    }

    #[must_use]
    pub const fn severity(self) -> Severity {
        match self {
            Self::ArchiveDirectoryRebuilt
            | Self::ContentTypeManifestInferred
            | Self::PackageRelationshipsInferred
            | Self::MainDocumentLocatedByName
            | Self::MainDocumentContentTypeIgnored
            | Self::MainDocumentAmbiguous
            | Self::DoctypeRemoved
            | Self::XmlDeclarationNormalized => Severity::Structural,
            Self::PartMissing
            | Self::PartUnparsable
            | Self::BodyStoppedAtDamage
            | Self::BodyMissing
            | Self::InvalidTextBytesReplaced
            | Self::UndeclaredEntityRemoved
            | Self::StrayEndTagRemoved
            | Self::UnclosedElementClosed
            | Self::TrailingBytesDiscarded
            | Self::MalformedMarkupEscaped
            | Self::FurtherRepairs => Severity::ContentDropped,
            Self::BodyUnreadable | Self::NotWordprocessingMl => Severity::BodyLost,
        }
    }
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Repair {
    pub kind: RepairKind,
    pub role: Option<PartRole>,
    pub part: Option<String>,
    pub detail: Option<String>,
    pub occurrences: u32,
}

impl Repair {
    #[must_use]
    pub const fn new(kind: RepairKind) -> Self {
        Self {
            kind,
            role: None,
            part: None,
            detail: None,
            occurrences: 1,
        }
    }

    #[must_use]
    pub fn in_part(kind: RepairKind, role: PartRole, part: &str) -> Self {
        Self {
            kind,
            role: Some(role),
            part: Some(truncate(part)),
            detail: None,
            occurrences: 1,
        }
    }

    #[must_use]
    pub const fn in_role(kind: RepairKind, role: PartRole) -> Self {
        Self {
            kind,
            role: Some(role),
            part: None,
            detail: None,
            occurrences: 1,
        }
    }

    #[must_use]
    pub fn with_detail(mut self, detail: &str) -> Self {
        self.detail = Some(truncate(detail));
        self
    }

    #[must_use]
    pub const fn severity(&self) -> Severity {
        self.kind.severity()
    }

    #[must_use]
    pub fn summary(&self) -> String {
        let times = match self.occurrences {
            0 | 1 => String::new(),
            2 => " This happened twice.".to_owned(),
            count => format!(" This happened {count} times."),
        };
        let body = match self.kind {
            RepairKind::ArchiveDirectoryRebuilt => {
                "The index at the end of the file was damaged, so the file's contents were \
                 found by scanning it. Parts of the file after the damage may be missing."
                    .to_owned()
            }
            RepairKind::ContentTypeManifestInferred => {
                "The file's list of content types was missing or damaged, so each part's \
                 type was worked out from its name."
                    .to_owned()
            }
            RepairKind::PackageRelationshipsInferred => {
                "The file's index of which part is the document was missing or damaged, so \
                 the document was located by its usual name."
                    .to_owned()
            }
            RepairKind::MainDocumentLocatedByName => format!(
                "Nothing in the file pointed at the document text, so it was located by its \
                 usual name{}.",
                self.at_part()
            ),
            RepairKind::MainDocumentContentTypeIgnored => {
                "The file does not say that its main part is a Word document. It was opened \
                 as one anyway."
                    .to_owned()
            }
            RepairKind::MainDocumentAmbiguous => {
                "The file names more than one main document. The first was used.".to_owned()
            }
            RepairKind::PartMissing => format!(
                "{} {} missing from the file{}, so {}.",
                capitalise(self.role_description()),
                self.verb_is(),
                self.at_part(),
                self.consequence()
            ),
            RepairKind::PartUnparsable => format!(
                "{} {} damaged and could not be read{}, so {}.",
                capitalise(self.role_description()),
                self.verb_is(),
                self.at_part(),
                self.consequence()
            ),
            RepairKind::BodyStoppedAtDamage => format!(
                "The document text is damaged partway through{}. Everything before that \
                 point was recovered; anything after it is not in this document.",
                self.after_detail()
            ),
            RepairKind::BodyUnreadable => {
                "None of the document text could be read. The rest of the file — its \
                 properties, styles and any headers — was opened around an empty document."
                    .to_owned()
            }
            RepairKind::BodyMissing => "The document has no body, so it opened empty.".to_owned(),
            RepairKind::NotWordprocessingMl => format!(
                "This file is packaged as a Word document but its main part is not one{}. \
                 Only an empty document could be built from it.",
                self.after_detail()
            ),
            RepairKind::DoctypeRemoved => {
                "The document carried a document-type declaration. It was removed before \
                 reading, because such a declaration can be used to make a reader expand \
                 unbounded amounts of text, and it holds no document content."
                    .to_owned()
            }
            RepairKind::XmlDeclarationNormalized => format!(
                "The document declares a text encoding this engine does not read{}. It was \
                 read as UTF-8 instead, so some characters may be wrong.",
                self.after_detail()
            ),
            RepairKind::InvalidTextBytesReplaced => {
                "Some characters in the document are not valid text. They were replaced \
                 with the \u{fffd} placeholder."
                    .to_owned()
            }
            RepairKind::UndeclaredEntityRemoved => format!(
                "The document refers to a named piece of text it never defines{}. The \
                 reference was removed.",
                self.after_detail()
            ),
            RepairKind::StrayEndTagRemoved => format!(
                "The document closes a tag it never opened{}. The stray closing tag was \
                 ignored.",
                self.after_detail()
            ),
            RepairKind::UnclosedElementClosed => format!(
                "The document ends with a tag still open{}, which means the file is cut \
                 short. It was closed so the rest could be read.",
                self.after_detail()
            ),
            RepairKind::TrailingBytesDiscarded => {
                "There are extra bytes after the end of the document, or a tag cut off \
                 mid-way. They were discarded."
                    .to_owned()
            }
            RepairKind::MalformedMarkupEscaped => {
                "The document contains a \u{201c}<\u{201d} that does not begin a tag. It was \
                 read as ordinary text."
                    .to_owned()
            }
            RepairKind::FurtherRepairs => {
                "The file needed more separate repairs than this report lists.".to_owned()
            }
        };
        format!("{body}{times}")
    }

    fn role_description(&self) -> &'static str {
        self.role.map_or("part of the file", PartRole::describe)
    }

    fn consequence(&self) -> &'static str {
        self.role.map_or(
            "that part of the document is not shown",
            PartRole::consequence,
        )
    }

    fn verb_is(&self) -> &'static str {
        match self.role {
            Some(
                PartRole::Styles
                | PartRole::Numbering
                | PartRole::Footnotes
                | PartRole::Endnotes
                | PartRole::Comments
                | PartRole::DocumentProperties,
            ) => "are",
            _ => "is",
        }
    }

    fn at_part(&self) -> String {
        self.part
            .as_ref()
            .map_or_else(String::new, |part| format!(" ({part})"))
    }

    fn after_detail(&self) -> String {
        self.detail
            .as_ref()
            .map_or_else(String::new, |detail| format!(" ({detail})"))
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct RecoveryReport {
    repairs: Vec<Repair>,
}

impl RecoveryReport {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.repairs.is_empty()
    }

    #[must_use]
    pub fn repairs(&self) -> &[Repair] {
        &self.repairs
    }

    #[must_use]
    pub fn severity(&self) -> Option<Severity> {
        self.repairs.iter().map(Repair::severity).max()
    }

    #[must_use]
    pub(crate) fn from_repairs(repairs: impl IntoIterator<Item = Repair>) -> Self {
        type Key = (RepairKind, Option<PartRole>, Option<String>, Option<String>);
        let mut aggregated: BTreeMap<Key, u32> = BTreeMap::new();
        let mut overflow = 0_u32;
        for repair in repairs {
            let key = (
                repair.kind,
                repair.role,
                repair.part.map(|part| truncate(&part)),
                repair.detail.map(|detail| truncate(&detail)),
            );
            if let Some(count) = aggregated.get_mut(&key) {
                *count = count.saturating_add(repair.occurrences.max(1));
            } else if aggregated.len() < MAX_REPAIRS {
                aggregated.insert(key, repair.occurrences.max(1));
            } else {
                overflow = overflow.saturating_add(1);
            }
        }
        let mut repairs: Vec<Repair> = aggregated
            .into_iter()
            .map(|((kind, role, part, detail), occurrences)| Repair {
                kind,
                role,
                part,
                detail,
                occurrences,
            })
            .collect();
        if overflow > 0 {
            repairs.push(Repair {
                kind: RepairKind::FurtherRepairs,
                role: None,
                part: None,
                detail: None,
                occurrences: overflow,
            });
        }
        repairs.sort();
        Self { repairs }
    }

    pub(crate) fn absorb(&mut self, other: Self) {
        if other.is_empty() {
            return;
        }
        let combined: Vec<Repair> = self.repairs.drain(..).chain(other.repairs).collect();
        *self = Self::from_repairs(combined);
    }
}

fn truncate(value: &str) -> String {
    if value.len() <= MAX_DETAIL_BYTES {
        return value.to_owned();
    }
    let mut end = MAX_DETAIL_BYTES;
    while end > 0 && !value.is_char_boundary(end) {
        end -= 1;
    }
    value[..end].to_owned()
}

fn capitalise(value: &str) -> String {
    let mut characters = value.chars();
    match characters.next() {
        None => String::new(),
        Some(first) => first.to_uppercase().collect::<String>() + characters.as_str(),
    }
}
