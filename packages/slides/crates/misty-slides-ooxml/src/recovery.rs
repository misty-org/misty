//! What a repair did, in codes and in words a user can read (`REC-05`,
//! `docs/29-RECOVERY.md`).
//!
//! **No document text.** A repair is a value of a fixed enum and a part's name, so a
//! report can go to a log (`SEC-015`). Part names come from the file; each is scrubbed of
//! control characters and bounded before it is kept, and only named parts appear.

use misty_slides_package::ContainerFaultKind;

use crate::recover_xml::XmlRepair;

/// One thing a repair did. None of these stops a deck opening.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[non_exhaustive]
pub enum Repair {
    /// A fault in the ZIP container.
    Container(ContainerFaultKind),
    /// `[Content_Types].xml` was missing or broken, and was rebuilt.
    ContentTypesRebuilt,
    /// A relationships part was missing or broken, and was rebuilt.
    RelationshipsRebuilt,
    /// The main part was found by its name or root, with no relationship to it.
    MainPartFound,
    /// No main part could be read, and one was built from the slides that exist.
    MainPartBuilt,
    /// A part's declared content type was wrong for what it is, and was corrected.
    TypeCorrected,
    /// A part demands a namespace this engine does not understand. The demand was set
    /// aside, and what the namespace held was left out.
    MustUnderstandSetAside,
    /// An entry on a list points at nothing, and was left off.
    ListEntryDropped,
    /// A fault in a part's XML.
    Xml(XmlRepair),
    /// A part could not be used. Its bytes are retained under `recovered/`.
    PartSetAside,
    /// A slide could not be read. It is an empty slide marked damaged, so order survives.
    SlideEmpty,
    /// A slide's layout was missing. The nearest was used, or a minimal one made.
    LayoutSupplied,
    /// A layout's master was missing. The nearest was used, or a minimal one made.
    MasterSupplied,
    /// A master's theme was missing. A minimal one was made.
    ThemeSupplied,
    /// A part another part needs was missing, and an empty one was made.
    PartSupplied,
}

impl Repair {
    /// The stable diagnostic code (`docs/20`).
    pub fn code(self) -> &'static str {
        match self {
            Self::Container(kind) => kind.code(),
            Self::ContentTypesRebuilt => "SLIDES-REC-0201",
            Self::RelationshipsRebuilt => "SLIDES-REC-0202",
            Self::MainPartFound => "SLIDES-REC-0203",
            Self::MainPartBuilt => "SLIDES-REC-0204",
            Self::TypeCorrected => "SLIDES-REC-0205",
            Self::MustUnderstandSetAside => "SLIDES-REC-0206",
            Self::ListEntryDropped => "SLIDES-REC-0207",
            Self::Xml(XmlRepair::DoctypeSkipped) => "SLIDES-REC-0301",
            Self::Xml(XmlRepair::NestingClosed) => "SLIDES-REC-0302",
            Self::Xml(XmlRepair::AttributeRepaired) => "SLIDES-REC-0303",
            Self::Xml(XmlRepair::TextRepaired) => "SLIDES-REC-0304",
            Self::Xml(XmlRepair::ReferenceLiteral) => "SLIDES-REC-0305",
            Self::Xml(XmlRepair::OutsideRootDropped) => "SLIDES-REC-0306",
            Self::Xml(XmlRepair::LimitStopped) => "SLIDES-REC-0307",
            Self::Xml(XmlRepair::SubtreeLeftOut) => "SLIDES-REC-0308",
            Self::PartSetAside => "SLIDES-REC-0309",
            Self::SlideEmpty => "SLIDES-REC-0401",
            Self::LayoutSupplied => "SLIDES-REC-0402",
            Self::MasterSupplied => "SLIDES-REC-0403",
            Self::ThemeSupplied => "SLIDES-REC-0404",
            Self::PartSupplied => "SLIDES-REC-0405",
        }
    }
}
