// Generated once from dml-chartDrawing.xsd by a tool that is not in this repository. Edit by hand, with care.
//! Plain typed values for this namespace's types.

#[allow(unused_imports)] // Each namespace uses its own few of these.
use super::{AxisId, ExtItem, Open, OpenList, Retained};
#[allow(unused_imports)]
use crate::color::Color;
#[allow(unused_imports)]
use crate::drawing::ShapeProperties;
#[allow(unused_imports)]
use crate::properties::{Float64, token_enum};
#[allow(unused_imports)]
use crate::text::TextBody;

/// `cdr:CT_ShapeNonVisual`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShapeNonVisual {
    /// `cNvPr`.
    pub c_nv_pr: Option<Retained>,
    /// `cNvSpPr`.
    pub c_nv_sp_pr: Option<Retained>,
}

/// `cdr:CT_Shape`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Shape {
    /// `macro`.
    pub macro_: Option<String>,
    /// `textlink`.
    pub textlink: Option<String>,
    /// `fLocksText`.
    pub f_locks_text: Option<bool>,
    /// `fPublished`.
    pub f_published: Option<bool>,
    /// `nvSpPr`.
    pub nv_sp_pr: Option<Box<ShapeNonVisual>>,
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
    /// `style`.
    pub style: Option<Retained>,
    /// `txBody`.
    pub tx_body: Option<Box<TextBody>>,
}

/// `cdr:CT_ConnectorNonVisual`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConnectorNonVisual {
    /// `cNvPr`.
    pub c_nv_pr: Option<Retained>,
    /// `cNvCxnSpPr`.
    pub c_nv_cxn_sp_pr: Option<Retained>,
}

/// `cdr:CT_Connector`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Connector {
    /// `macro`.
    pub macro_: Option<String>,
    /// `fPublished`.
    pub f_published: Option<bool>,
    /// `nvCxnSpPr`.
    pub nv_cxn_sp_pr: Option<Box<ConnectorNonVisual>>,
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
    /// `style`.
    pub style: Option<Retained>,
}

/// `cdr:CT_PictureNonVisual`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PictureNonVisual {
    /// `cNvPr`.
    pub c_nv_pr: Option<Retained>,
    /// `cNvPicPr`.
    pub c_nv_pic_pr: Option<Retained>,
}

/// `cdr:CT_Picture`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Picture {
    /// `macro`.
    pub macro_: Option<String>,
    /// `fPublished`.
    pub f_published: Option<bool>,
    /// `nvPicPr`.
    pub nv_pic_pr: Option<Box<PictureNonVisual>>,
    /// `blipFill`.
    pub blip_fill: Option<Retained>,
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
    /// `style`.
    pub style: Option<Retained>,
}

/// `cdr:CT_GraphicFrameNonVisual`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GraphicFrameNonVisual {
    /// `cNvPr`.
    pub c_nv_pr: Option<Retained>,
    /// `cNvGraphicFramePr`.
    pub c_nv_graphic_frame_pr: Option<Retained>,
}

/// `cdr:CT_GraphicFrame`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GraphicFrame {
    /// `macro`.
    pub macro_: Option<String>,
    /// `fPublished`.
    pub f_published: Option<bool>,
    /// `nvGraphicFramePr`.
    pub nv_graphic_frame_pr: Option<Box<GraphicFrameNonVisual>>,
    /// `xfrm`.
    pub xfrm: Option<Retained>,
    /// `graphic`.
    pub graphic: Option<Retained>,
}

/// `cdr:CT_GroupShapeNonVisual`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GroupShapeNonVisual {
    /// `cNvPr`.
    pub c_nv_pr: Option<Retained>,
    /// `cNvGrpSpPr`.
    pub c_nv_grp_sp_pr: Option<Retained>,
}

/// `cdr:CT_GroupShape`: one of its repeated choice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GroupShapeChoice {
    /// `sp`.
    Sp(Box<Shape>),
    /// `grpSp`.
    GrpSp(Box<GroupShape>),
    /// `graphicFrame`.
    GraphicFrame(Box<GraphicFrame>),
    /// `cxnSp`.
    CxnSp(Box<Connector>),
    /// `pic`.
    Pic(Box<Picture>),
}

/// `cdr:CT_GroupShape`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GroupShape {
    /// `nvGrpSpPr`.
    pub nv_grp_sp_pr: Option<Box<GroupShapeNonVisual>>,
    /// `grpSpPr`.
    pub grp_sp_pr: Option<Retained>,
    /// the repeated choice, in the order the file has it.
    pub choice: Vec<GroupShapeChoice>,
}

/// `cdr:CT_Marker`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Marker {
    /// `x`.
    pub x: Option<Float64>,
    /// `y`.
    pub y: Option<Float64>,
}

/// `cdr:CT_RelSizeAnchor`, with `cdr:EG_ObjectChoices`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RelSizeAnchor {
    /// `from`.
    pub from: Option<Box<Marker>>,
    /// `to`.
    pub to: Option<Box<Marker>>,
    /// `sp`.
    pub sp: Option<Box<Shape>>,
    /// `grpSp`.
    pub grp_sp: Option<Box<GroupShape>>,
    /// `graphicFrame`.
    pub graphic_frame: Option<Box<GraphicFrame>>,
    /// `cxnSp`.
    pub cxn_sp: Option<Box<Connector>>,
    /// `pic`.
    pub pic: Option<Box<Picture>>,
    /// `mc:AlternateContent` holding `cdr14:contentPart`.
    pub alternate_content_part: Vec<super::AlternateContentPart>,
}

/// `cdr:CT_AbsSizeAnchor`, with `cdr:EG_ObjectChoices`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AbsSizeAnchor {
    /// `from`.
    pub from: Option<Box<Marker>>,
    /// `ext`.
    pub ext: Option<Retained>,
    /// `sp`.
    pub sp: Option<Box<Shape>>,
    /// `grpSp`.
    pub grp_sp: Option<Box<GroupShape>>,
    /// `graphicFrame`.
    pub graphic_frame: Option<Box<GraphicFrame>>,
    /// `cxnSp`.
    pub cxn_sp: Option<Box<Connector>>,
    /// `pic`.
    pub pic: Option<Box<Picture>>,
    /// `mc:AlternateContent` holding `cdr14:contentPart`.
    pub alternate_content_part: Vec<super::AlternateContentPart>,
}

/// `cdr:CT_Drawing`: one of its repeated choice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DrawingChoice {
    /// `relSizeAnchor`.
    RelSizeAnchor(Box<RelSizeAnchor>),
    /// `absSizeAnchor`.
    AbsSizeAnchor(Box<AbsSizeAnchor>),
}

/// `cdr:CT_Drawing`, with `cdr:EG_Anchor`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Drawing {
    /// the repeated choice, in the order the file has it.
    pub choice: Vec<DrawingChoice>,
}

