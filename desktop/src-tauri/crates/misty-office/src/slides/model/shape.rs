use std::fmt;

use crate::slides::model::presentation::{Point, PositiveSize};
use crate::slides::model::properties::token_enum;
use crate::slides::model::text::TextBody;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ObjectId {
    pub part: u32,
    pub node: u32,
}

impl ObjectId {
    pub const fn part(part: u32) -> Self {
        Self { part, node: 0 }
    }
}

impl fmt::Display for ObjectId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.part, self.node)
    }
}

token_enum!(
    BlackWhiteMode {
        Clr = "clr",
        Auto = "auto",
        Gray = "gray",
        LtGray = "ltGray",
        InvGray = "invGray",
        GrayWhite = "grayWhite",
        BlackGray = "blackGray",
        BlackWhite = "blackWhite",
        Black = "black",
        White = "white",
        Hidden = "hidden",
    }
);

token_enum!(
    PlaceholderType {
        Title = "title",
        Body = "body",
        CtrTitle = "ctrTitle",
        SubTitle = "subTitle",
        Dt = "dt",
        SldNum = "sldNum",
        Ftr = "ftr",
        Hdr = "hdr",
        Obj = "obj",
        Chart = "chart",
        Tbl = "tbl",
        ClipArt = "clipArt",
        Dgm = "dgm",
        Media = "media",
        SldImg = "sldImg",
        Pic = "pic",
    }
);

token_enum!(
    PlaceholderSize {
        Full = "full",
        Half = "half",
        Quarter = "quarter",
    }
);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Placeholder {
    pub placeholder_type: Option<PlaceholderType>,
    pub orient: Option<crate::slides::model::presentation::Direction>,
    pub size: Option<PlaceholderSize>,
    pub idx: Option<u32>,
    pub has_custom_prompt: Option<bool>,
}

token_enum!(
    HyperlinkColor { Hlink = "hlink", Text = "tx" }
);

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hyperlink {
    pub rel_id: Option<String>,
    pub invalid_url: Option<String>,
    pub action: Option<String>,
    pub target_frame: Option<String>,
    pub tooltip: Option<String>,
    pub history: Option<bool>,
    pub highlight_click: Option<bool>,
    pub end_sound: Option<bool>,
    pub sound: Option<crate::slides::model::media::EmbeddedWavAudioFile>,
    pub color: Option<HyperlinkColor>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NonVisualDrawing {
    pub spid: Option<u32>,
    pub name: Option<String>,
    pub descr: Option<String>,
    pub hidden: Option<bool>,
    pub title: Option<String>,
    pub hyperlink_click: Option<Hyperlink>,
    pub hyperlink_hover: Option<Hyperlink>,
    pub creation_id: Option<String>,
    pub decorative: Option<bool>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Locks {
    pub no_grp: Option<bool>,
    pub no_ungrp: Option<bool>,
    pub no_select: Option<bool>,
    pub no_rot: Option<bool>,
    pub no_change_aspect: Option<bool>,
    pub no_move: Option<bool>,
    pub no_resize: Option<bool>,
    pub no_edit_points: Option<bool>,
    pub no_adjust_handles: Option<bool>,
    pub no_change_arrowheads: Option<bool>,
    pub no_change_shape_type: Option<bool>,
    pub no_text_edit: Option<bool>,
    pub no_drilldown: Option<bool>,
    pub no_crop: Option<bool>,
}

impl Locks {
    pub const NAMES: [&'static str; 14] = [
        "noGrp",
        "noUngrp",
        "noSelect",
        "noRot",
        "noChangeAspect",
        "noMove",
        "noResize",
        "noEditPoints",
        "noAdjustHandles",
        "noChangeArrowheads",
        "noChangeShapeType",
        "noTextEdit",
        "noDrilldown",
        "noCrop",
    ];

    pub fn get(&self, name: &str) -> Option<bool> {
        let mut copy = *self;
        copy.slot(name).and_then(|v| *v)
    }

    pub fn slot(&mut self, name: &str) -> Option<&mut Option<bool>> {
        Some(match name {
            "noGrp" => &mut self.no_grp,
            "noUngrp" => &mut self.no_ungrp,
            "noSelect" => &mut self.no_select,
            "noRot" => &mut self.no_rot,
            "noChangeAspect" => &mut self.no_change_aspect,
            "noMove" => &mut self.no_move,
            "noResize" => &mut self.no_resize,
            "noEditPoints" => &mut self.no_edit_points,
            "noAdjustHandles" => &mut self.no_adjust_handles,
            "noChangeArrowheads" => &mut self.no_change_arrowheads,
            "noChangeShapeType" => &mut self.no_change_shape_type,
            "noTextEdit" => &mut self.no_text_edit,
            "noDrilldown" => &mut self.no_drilldown,
            "noCrop" => &mut self.no_crop,
            _ => return None,
        })
    }
}

const AG_LOCKING: [&str; 10] = [
    "noGrp",
    "noSelect",
    "noRot",
    "noChangeAspect",
    "noMove",
    "noResize",
    "noEditPoints",
    "noAdjustHandles",
    "noChangeArrowheads",
    "noChangeShapeType",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Connection {
    pub spid: u32,
    pub site: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    AudioCd,
    WavAudioFile,
    AudioFile,
    VideoFile,
    QuickTimeFile,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AppNonVisual {
    pub placeholder: Option<Placeholder>,
    pub media: Option<crate::slides::model::media::Media>,
    pub media_extension: Option<Box<crate::slides::model::media::MediaExtension>>,
    pub is_photo: Option<bool>,
    pub user_drawn: Option<bool>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Transform {
    pub offset: Option<Point>,
    pub extent: Option<PositiveSize>,
    pub child_offset: Option<Point>,
    pub child_extent: Option<PositiveSize>,
    pub rotation: Option<i32>,
    pub flip_h: Option<bool>,
    pub flip_v: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NodeKind {
    Shape,
    Group,
    Connector,
    Picture,
    GraphicFrame,
    ContentPart,
}

impl NodeKind {
    pub fn non_visual_container(self) -> &'static str {
        match self {
            Self::Shape => "nvSpPr",
            Self::Group => "nvGrpSpPr",
            Self::Connector => "nvCxnSpPr",
            Self::Picture => "nvPicPr",
            Self::GraphicFrame => "nvGraphicFramePr",
            Self::ContentPart => "nvContentPartPr",
        }
    }

    pub fn non_visual_properties(self) -> &'static str {
        match self {
            Self::Shape => "cNvSpPr",
            Self::Group => "cNvGrpSpPr",
            Self::Connector => "cNvCxnSpPr",
            Self::Picture => "cNvPicPr",
            Self::GraphicFrame => "cNvGraphicFramePr",
            Self::ContentPart => "cNvContentPartPr",
        }
    }

    pub fn lock_element(self) -> &'static str {
        match self {
            Self::Shape => "spLocks",
            Self::Group => "grpSpLocks",
            Self::Connector => "cxnSpLocks",
            Self::Picture => "picLocks",
            Self::GraphicFrame => "graphicFrameLocks",
            Self::ContentPart => "cpLocks",
        }
    }

    pub fn lock_attributes(self) -> &'static [&'static str] {
        const SHAPE: [&str; 11] = [
            "noGrp",
            "noSelect",
            "noRot",
            "noChangeAspect",
            "noMove",
            "noResize",
            "noEditPoints",
            "noAdjustHandles",
            "noChangeArrowheads",
            "noChangeShapeType",
            "noTextEdit",
        ];
        const PICTURE: [&str; 11] = [
            "noGrp",
            "noSelect",
            "noRot",
            "noChangeAspect",
            "noMove",
            "noResize",
            "noEditPoints",
            "noAdjustHandles",
            "noChangeArrowheads",
            "noChangeShapeType",
            "noCrop",
        ];
        const GROUP: [&str; 7] = [
            "noGrp",
            "noUngrp",
            "noSelect",
            "noRot",
            "noChangeAspect",
            "noMove",
            "noResize",
        ];
        const FRAME: [&str; 6] = [
            "noGrp",
            "noDrilldown",
            "noSelect",
            "noChangeAspect",
            "noMove",
            "noResize",
        ];
        match self {
            Self::Shape => &SHAPE,
            Self::Picture => &PICTURE,
            Self::Group => &GROUP,
            Self::GraphicFrame => &FRAME,
            Self::Connector | Self::ContentPart => &AG_LOCKING,
        }
    }

    pub fn element(self) -> &'static str {
        match self {
            Self::Shape => "sp",
            Self::Group => "grpSp",
            Self::Connector => "cxnSp",
            Self::Picture => "pic",
            Self::GraphicFrame => "graphicFrame",
            Self::ContentPart => "contentPart",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShapeNode {
    pub id: ObjectId,
    pub kind: NodeKind,
    pub non_visual: Option<NonVisualDrawing>,
    pub locks: Option<Locks>,
    pub text_box: Option<bool>,
    pub start_connection: Option<Connection>,
    pub end_connection: Option<Connection>,
    pub app: Option<AppNonVisual>,
    pub transform: Option<Transform>,
    pub bw_mode: Option<BlackWhiteMode>,
    pub use_bg_fill: Option<bool>,
    pub prefer_relative_resize: Option<bool>,
    pub properties: crate::slides::model::drawing::ShapeProperties,
    pub graphic_uri: Option<String>,
    pub rel_id: Option<String>,
    pub text_body: Option<Box<TextBody>>,
    pub table: Option<Box<crate::slides::model::table::Table>>,
    pub diagram: Option<Box<crate::slides::model::diagram::schema::RelIds>>,
    pub alternates: Vec<AlternateBranch>,
    pub retained: Option<Box<crate::slides::model::retained::RetainedObject>>,
    pub chart: Option<crate::slides::model::chart::ChartReference>,
    pub style: Option<Box<crate::slides::model::theme::ShapeStyle>>,
    pub children: Vec<ShapeNode>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AlternateBranch {
    pub requires: Option<String>,
    pub content_parts: Vec<String>,
    pub equations: Vec<crate::slides::model::math::TextMath>,
}

impl ShapeNode {
    pub fn new(id: ObjectId, kind: NodeKind) -> Self {
        Self {
            id,
            kind,
            non_visual: None,
            locks: None,
            text_box: None,
            start_connection: None,
            end_connection: None,
            app: None,
            transform: None,
            bw_mode: None,
            use_bg_fill: None,
            prefer_relative_resize: None,
            properties: crate::slides::model::drawing::ShapeProperties::default(),
            graphic_uri: None,
            rel_id: None,
            text_body: None,
            table: None,
            diagram: None,
            alternates: Vec::new(),
            retained: None,
            chart: None,
            style: None,
            children: Vec::new(),
        }
    }

    pub fn placeholder(&self) -> Option<&Placeholder> {
        self.app.as_ref()?.placeholder.as_ref()
    }

    pub fn descendants(&self) -> Descendants<'_> {
        Descendants { stack: vec![self] }
    }

    pub fn find(&self, id: ObjectId) -> Option<&ShapeNode> {
        self.descendants().find(|n| n.id == id)
    }

    pub fn find_mut(&mut self, id: ObjectId) -> Option<&mut ShapeNode> {
        let mut stack = vec![self];
        while let Some(node) = stack.pop() {
            if node.id == id {
                return Some(node);
            }
            stack.extend(node.children.iter_mut().rev());
        }
        None
    }
}

#[derive(Debug)]
pub struct Descendants<'a> {
    stack: Vec<&'a ShapeNode>,
}

impl<'a> Iterator for Descendants<'a> {
    type Item = &'a ShapeNode;

    fn next(&mut self) -> Option<Self::Item> {
        let node = self.stack.pop()?;
        self.stack.extend(node.children.iter().rev());
        Some(node)
    }
}

impl Drop for ShapeNode {
    fn drop(&mut self) {
        let mut pending = std::mem::take(&mut self.children);
        while let Some(mut node) = pending.pop() {
            pending.append(&mut node.children);
        }
    }
}
