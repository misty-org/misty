use crate::slides::model::properties::token_enum;
use crate::slides::model::shape::{BlackWhiteMode, ObjectId, ShapeNode};
use crate::slides::model::text::TextListStyle;
use crate::slides::model::theme::{ColorMap, ColorMapOverride, StyleMatrixRef};
use crate::slides::model::timing::{SlideTiming, Slot};
use crate::slides::model::transition::SlideTransition;

pub const SLIDE_LAYOUT_ID_MIN: u32 = 2_147_483_648;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SlideKind {
    Master,
    Layout,
    Slide,
    Notes,
    NotesMaster,
    HandoutMaster,
}

impl SlideKind {
    pub fn root(self) -> &'static str {
        match self {
            Self::Master => "sldMaster",
            Self::Layout => "sldLayout",
            Self::Slide => "sld",
            Self::Notes => "notes",
            Self::NotesMaster => "notesMaster",
            Self::HandoutMaster => "handoutMaster",
        }
    }

    pub fn rel_type(self) -> &'static str {
        match self {
            Self::Master => "slideMaster",
            Self::Layout => "slideLayout",
            Self::Slide => "slide",
            Self::Notes => "notesSlide",
            Self::NotesMaster => "notesMaster",
            Self::HandoutMaster => "handoutMaster",
        }
    }

    pub fn content_type(self) -> &'static str {
        match self {
            Self::Master => {
                "application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml"
            }
            Self::Layout => {
                "application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml"
            }
            Self::Slide => "application/vnd.openxmlformats-officedocument.presentationml.slide+xml",
            Self::Notes => {
                "application/vnd.openxmlformats-officedocument.presentationml.notesSlide+xml"
            }
            Self::NotesMaster => {
                "application/vnd.openxmlformats-officedocument.presentationml.notesMaster+xml"
            }
            Self::HandoutMaster => {
                "application/vnd.openxmlformats-officedocument.presentationml.handoutMaster+xml"
            }
        }
    }

    pub fn is_top_level(self) -> bool {
        matches!(self, Self::Master | Self::NotesMaster | Self::HandoutMaster)
    }
}

token_enum!(
    SlideLayoutType {
        Title = "title",
        Tx = "tx",
        TwoColTx = "twoColTx",
        Tbl = "tbl",
        TxAndChart = "txAndChart",
        ChartAndTx = "chartAndTx",
        Dgm = "dgm",
        Chart = "chart",
        TxAndClipArt = "txAndClipArt",
        ClipArtAndTx = "clipArtAndTx",
        TitleOnly = "titleOnly",
        Blank = "blank",
        TxAndObj = "txAndObj",
        ObjAndTx = "objAndTx",
        ObjOnly = "objOnly",
        Obj = "obj",
        TxAndMedia = "txAndMedia",
        MediaAndTx = "mediaAndTx",
        ObjOverTx = "objOverTx",
        TxOverObj = "txOverObj",
        TxAndTwoObj = "txAndTwoObj",
        TwoObjAndTx = "twoObjAndTx",
        TwoObjOverTx = "twoObjOverTx",
        FourObj = "fourObj",
        VertTx = "vertTx",
        ClipArtAndVertTx = "clipArtAndVertTx",
        VertTitleAndTx = "vertTitleAndTx",
        VertTitleAndTxOverChart = "vertTitleAndTxOverChart",
        TwoObj = "twoObj",
        ObjAndTwoObj = "objAndTwoObj",
        TwoObjAndObj = "twoObjAndObj",
        Cust = "cust",
        SecHead = "secHead",
        TwoTxTwoObj = "twoTxTwoObj",
        ObjTx = "objTx",
        PicTx = "picTx",
    }
);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HeaderFooter {
    pub slide_number: Option<bool>,
    pub header: Option<bool>,
    pub footer: Option<bool>,
    pub date_time: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BackgroundProperties {
    pub shade_to_title: Option<bool>,
    pub has_fill: bool,
    pub fill: Option<crate::slides::model::fill::Fill>,
    pub has_effects: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackgroundFill {
    Properties(BackgroundProperties),
    Reference(StyleMatrixRef),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Background {
    pub bw_mode: Option<BlackWhiteMode>,
    pub fill: Option<BackgroundFill>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommonSlideData {
    pub name: Option<String>,
    pub background: Option<Background>,
    pub shape_tree: Option<ShapeNode>,
    pub controls: Vec<crate::slides::model::retained::RetainedObject>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlideLayoutId {
    pub id: Option<u32>,
    pub rel_id: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MasterTextStyles {
    pub title: Option<TextListStyle>,
    pub body: Option<TextListStyle>,
    pub other: Option<TextListStyle>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlidePart {
    pub id: ObjectId,
    pub kind: SlideKind,
    pub common: Option<CommonSlideData>,
    pub color_map: Option<ColorMap>,
    pub color_map_override: Option<ColorMapOverride>,
    pub show_master_shapes: Option<bool>,
    pub show_master_placeholder_animations: Option<bool>,
    pub show: Option<bool>,
    pub matching_name: Option<String>,
    pub layout_type: Option<SlideLayoutType>,
    pub preserve: Option<bool>,
    pub user_drawn: Option<bool>,
    pub header_footer: Option<HeaderFooter>,
    pub layout_ids: Option<Vec<SlideLayoutId>>,
    pub text_styles: Option<MasterTextStyles>,
    pub notes_style: Option<TextListStyle>,
    pub transition: Option<Slot<SlideTransition>>,
    pub timing: Option<Slot<SlideTiming>>,
}

impl SlidePart {
    pub fn new(id: ObjectId, kind: SlideKind) -> Self {
        Self {
            id,
            kind,
            common: None,
            color_map: None,
            color_map_override: None,
            show_master_shapes: None,
            show_master_placeholder_animations: None,
            show: None,
            matching_name: None,
            layout_type: None,
            preserve: None,
            user_drawn: None,
            header_footer: None,
            layout_ids: None,
            text_styles: None,
            notes_style: None,
            transition: None,
            timing: None,
        }
    }

    pub fn shape_tree(&self) -> Option<&ShapeNode> {
        self.common.as_ref()?.shape_tree.as_ref()
    }

    pub fn shape_tree_mut(&mut self) -> Option<&mut ShapeNode> {
        self.common.as_mut()?.shape_tree.as_mut()
    }

    pub fn node(&self, id: ObjectId) -> Option<&ShapeNode> {
        self.shape_tree()?.find(id)
    }

    pub fn node_mut(&mut self, id: ObjectId) -> Option<&mut ShapeNode> {
        self.shape_tree_mut()?.find_mut(id)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartEntry {
    pub id: ObjectId,
    pub kind: SlideKind,
    pub part: String,
    pub layout: Option<u32>,
    pub master: Option<u32>,
    pub notes: Option<u32>,
    pub theme: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeckStructure {
    pub parts: Vec<PartEntry>,
    pub masters: Vec<u32>,
    pub layouts: Vec<u32>,
    pub slides: Vec<u32>,
    pub notes: Vec<u32>,
    pub notes_master: Option<u32>,
    pub handout_master: Option<u32>,
}

impl DeckStructure {
    pub fn entry(&self, ordinal: u32) -> Option<&PartEntry> {
        self.parts.get(usize::try_from(ordinal).ok()?)
    }

    pub fn slide(&self, index: usize) -> Option<u32> {
        self.slides.get(index).copied()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SlideParts {
    pub structure: DeckStructure,
    pub parts: Vec<Option<SlidePart>>,
}

impl SlideParts {
    pub fn get(&self, ordinal: u32) -> Option<&SlidePart> {
        self.parts.get(usize::try_from(ordinal).ok()?)?.as_ref()
    }

    pub fn get_mut(&mut self, ordinal: u32) -> Option<&mut SlidePart> {
        self.parts.get_mut(usize::try_from(ordinal).ok()?)?.as_mut()
    }

    pub fn slide(&self, index: usize) -> Option<&SlidePart> {
        self.get(self.structure.slide(index)?)
    }

    pub fn chain(&self, ordinal: u32) -> (Option<&SlidePart>, Option<&SlidePart>) {
        let entry = self.structure.entry(ordinal);
        if let Some(e) = entry.filter(|e| e.kind == SlideKind::Notes) {
            return (None, e.master.and_then(|o| self.get(o)));
        }
        let layout_ordinal = entry.and_then(|e| e.layout);
        let layout = layout_ordinal.and_then(|o| self.get(o));
        let master = layout_ordinal
            .and_then(|o| self.structure.entry(o))
            .and_then(|l| l.master)
            .and_then(|o| self.get(o));
        (layout, master)
    }
}

#[cfg(test)]
mod tests {
    use super::SlideKind;

    #[test]
    fn every_slide_kind_has_its_own_content_type() {
        let kinds = [
            SlideKind::Master,
            SlideKind::Layout,
            SlideKind::Slide,
            SlideKind::Notes,
            SlideKind::NotesMaster,
            SlideKind::HandoutMaster,
        ];
        let types: std::collections::BTreeSet<_> = kinds.iter().map(|k| k.content_type()).collect();
        assert_eq!(types.len(), kinds.len());
    }
}
