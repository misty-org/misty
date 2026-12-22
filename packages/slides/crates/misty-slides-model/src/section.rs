//! Sections, zoom objects and classification marks as plain typed values
//! (`docs/spec/EXT.md`): `p14:sectionLst`, `pslz:sldZm`, `psez:sectionZm`, `psuz:summaryZm`,
//! `p184:classification`, `acs:classification`, and the sensitivity labels of `ENT-04`.
//!
//! Each field is what the file said, or `None`. Nothing here says how a zoom shows or
//! plays: that is Phase 8. A zoom's fallback stays in the tree, and is reported here only by
//! what it is, as it is what other readers draw (`INV-FB-05`).
//!
//! Evidence: `MS-PPTX` schemas in `schemas/ms-extensions`; `INV-SL-*` in `docs/36`. That each
//! slide is in exactly one section is Inferred (`INV-SL-05`). Sensitivity labels are Inferred
//! from Microsoft's public description of them, with no deck here holding one.

use crate::color::xml_enum;

/// `p14:CT_SectionList`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SectionList {
    /// `section`.
    pub sections: Vec<Section>,
}

/// `p14:CT_Section`. `extLst` stays in the tree.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Section {
    /// `@name`. Document data.
    pub name: Option<String>,
    /// `@id`.
    pub id: Option<String>,
    // spec-audit: x:powerpoint/2010/main:CT_SectionSlideIdList/sldId
    // spec-audit: x:powerpoint/2010/main:CT_SectionSlideIdListEntry/@id
    /// `sldIdLst`. `None` if the section has none, which the schema does not allow and a
    /// file can do.
    pub sld_id_lst: Option<Vec<u32>>,
}

/// How a section list disagrees with `sldIdLst`. A list out of step opens, and is kept as it
/// is, because what PowerPoint does with one is Unverified (`INV-SL-05`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SectionSync {
    /// Slide ids a section names and `sldIdLst` does not.
    pub unknown: Vec<u32>,
    /// Slides in `sldIdLst` no section names.
    pub unlisted: Vec<u32>,
    /// Slide ids named by more than one entry.
    pub repeated: Vec<u32>,
    /// Whether reading the sections in order gives a different order from `sldIdLst`.
    pub out_of_order: bool,
}

impl SectionList {
    /// Hold the list against `sldIdLst`'s ids, in order. Linear, as a hostile list can be long.
    pub fn check_against(&self, slides: &[u32]) -> SectionSync {
        use std::collections::{HashMap, HashSet};
        let known: HashSet<u32> = slides.iter().copied().collect();
        let mut times: HashMap<u32, usize> = HashMap::new();
        let mut sync = SectionSync::default();
        let mut order = Vec::new();
        for id in self
            .sections
            .iter()
            .flat_map(|s| s.sld_id_lst.iter().flatten())
        {
            let seen = times.entry(*id).or_insert(0);
            *seen = seen.saturating_add(1);
            if *seen == 2 {
                sync.repeated.push(*id);
            }
            if !known.contains(id) {
                if *seen == 1 {
                    sync.unknown.push(*id);
                }
            } else if *seen == 1 {
                order.push(*id);
            }
        }
        sync.unlisted = slides
            .iter()
            .copied()
            .filter(|s| !times.contains_key(s))
            .collect();
        let listed: Vec<u32> = slides
            .iter()
            .copied()
            .filter(|s| times.contains_key(s))
            .collect();
        sync.out_of_order = listed != order;
        sync
    }
}

xml_enum! {
    /// `p166:ST_ZoomObjectImageType`.
    ZoomImageType {
        Preview = "preview",
        Cover = "cover",
    }
}

xml_enum! {
    /// `p184:ST_ClassificationOutcomeType`, and the same names in
    /// `acs:ST_ClassificationOutcomeType`: where a label's visible mark stands.
    ClassificationOutcome {
        None = "none",
        Header = "hdr",
        Footer = "ftr",
        Watermark = "watermark",
    }
}
