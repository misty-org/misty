use crate::slides::package::ContainerFaultKind;

use crate::slides::ooxml::recover_xml::XmlRepair;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[non_exhaustive]
pub enum Repair {
    Container(ContainerFaultKind),
    ContentTypesRebuilt,
    RelationshipsRebuilt,
    MainPartFound,
    MainPartBuilt,
    TypeCorrected,
    MustUnderstandSetAside,
    ListEntryDropped,
    Xml(XmlRepair),
    PartSetAside,
    SlideEmpty,
    LayoutSupplied,
    MasterSupplied,
    ThemeSupplied,
    PartSupplied,
}

impl Repair {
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
