use crate::slides::model::color::xml_enum;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SectionList {
    pub sections: Vec<Section>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Section {
    pub name: Option<String>,
    pub id: Option<String>,
    pub sld_id_lst: Option<Vec<u32>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SectionSync {
    pub unknown: Vec<u32>,
    pub unlisted: Vec<u32>,
    pub repeated: Vec<u32>,
    pub out_of_order: bool,
}

impl SectionList {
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
    ZoomImageType {
        Preview = "preview",
        Cover = "cover",
    }
}

xml_enum! {
    ClassificationOutcome {
        None = "none",
        Header = "hdr",
        Footer = "ftr",
        Watermark = "watermark",
    }
}
