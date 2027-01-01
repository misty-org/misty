// Generated once from dml-chartDrawing.xsd by a tool that is not in this repository. Edit by hand, with care.
//! Plain typed values for this namespace's types.

#[allow(unused_imports)]
use super::{AxisId, ExtItem, Open, OpenList, Retained};
#[allow(unused_imports)]
use crate::slides::model::color::Color;
#[allow(unused_imports)]
use crate::slides::model::drawing::ShapeProperties;
#[allow(unused_imports)]
use crate::slides::model::properties::{Float64, token_enum};
#[allow(unused_imports)]
use crate::slides::model::text::TextBody;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShapeNonVisual {
    pub c_nv_pr: Option<Retained>,
    pub c_nv_sp_pr: Option<Retained>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Shape {
    pub macro_: Option<String>,
    pub textlink: Option<String>,
    pub f_locks_text: Option<bool>,
    pub f_published: Option<bool>,
    pub nv_sp_pr: Option<Box<ShapeNonVisual>>,
    pub sp_pr: Option<Box<ShapeProperties>>,
    pub style: Option<Retained>,
    pub tx_body: Option<Box<TextBody>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConnectorNonVisual {
    pub c_nv_pr: Option<Retained>,
    pub c_nv_cxn_sp_pr: Option<Retained>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Connector {
    pub macro_: Option<String>,
    pub f_published: Option<bool>,
    pub nv_cxn_sp_pr: Option<Box<ConnectorNonVisual>>,
    pub sp_pr: Option<Box<ShapeProperties>>,
    pub style: Option<Retained>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PictureNonVisual {
    pub c_nv_pr: Option<Retained>,
    pub c_nv_pic_pr: Option<Retained>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Picture {
    pub macro_: Option<String>,
    pub f_published: Option<bool>,
    pub nv_pic_pr: Option<Box<PictureNonVisual>>,
    pub blip_fill: Option<Retained>,
    pub sp_pr: Option<Box<ShapeProperties>>,
    pub style: Option<Retained>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GraphicFrameNonVisual {
    pub c_nv_pr: Option<Retained>,
    pub c_nv_graphic_frame_pr: Option<Retained>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GraphicFrame {
    pub macro_: Option<String>,
    pub f_published: Option<bool>,
    pub nv_graphic_frame_pr: Option<Box<GraphicFrameNonVisual>>,
    pub xfrm: Option<Retained>,
    pub graphic: Option<Retained>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GroupShapeNonVisual {
    pub c_nv_pr: Option<Retained>,
    pub c_nv_grp_sp_pr: Option<Retained>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GroupShapeChoice {
    Sp(Box<Shape>),
    GrpSp(Box<GroupShape>),
    GraphicFrame(Box<GraphicFrame>),
    CxnSp(Box<Connector>),
    Pic(Box<Picture>),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GroupShape {
    pub nv_grp_sp_pr: Option<Box<GroupShapeNonVisual>>,
    pub grp_sp_pr: Option<Retained>,
    pub choice: Vec<GroupShapeChoice>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Marker {
    pub x: Option<Float64>,
    pub y: Option<Float64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RelSizeAnchor {
    pub from: Option<Box<Marker>>,
    pub to: Option<Box<Marker>>,
    pub sp: Option<Box<Shape>>,
    pub grp_sp: Option<Box<GroupShape>>,
    pub graphic_frame: Option<Box<GraphicFrame>>,
    pub cxn_sp: Option<Box<Connector>>,
    pub pic: Option<Box<Picture>>,
    pub alternate_content_part: Vec<super::AlternateContentPart>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AbsSizeAnchor {
    pub from: Option<Box<Marker>>,
    pub ext: Option<Retained>,
    pub sp: Option<Box<Shape>>,
    pub grp_sp: Option<Box<GroupShape>>,
    pub graphic_frame: Option<Box<GraphicFrame>>,
    pub cxn_sp: Option<Box<Connector>>,
    pub pic: Option<Box<Picture>>,
    pub alternate_content_part: Vec<super::AlternateContentPart>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DrawingChoice {
    RelSizeAnchor(Box<RelSizeAnchor>),
    AbsSizeAnchor(Box<AbsSizeAnchor>),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Drawing {
    pub choice: Vec<DrawingChoice>,
}

