// Generated once from ms-odrawxml-08.xsd by a tool that is not in this repository. Edit by hand, with care.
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

/// `cdr14:CT_ApplicationNonVisualDrawingProps`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ApplicationNonVisualDrawingProps {
    /// `macro`.
    pub macro_: Option<String>,
    /// `fPublished`.
    pub f_published: Option<bool>,
}

/// `cdr14:CT_ContentPartNonVisual`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ContentPartNonVisual {
    /// `cNvPr`.
    pub c_nv_pr: Option<Retained>,
    /// `cNvContentPartPr`.
    pub c_nv_content_part_pr: Option<Retained>,
}

/// `cdr14:CT_ContentPart`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ContentPart {
    /// `id`.
    pub id: Option<String>,
    /// `bwMode`.
    pub bw_mode: Option<String>,
    /// `nvContentPartPr`.
    pub nv_content_part_pr: Option<Box<ContentPartNonVisual>>,
    /// `nvPr`.
    pub nv_pr: Option<Box<ApplicationNonVisualDrawingProps>>,
    /// `xfrm`.
    pub xfrm: Option<Retained>,
    /// `extLst`.
    pub ext_lst: Option<Retained>,
}

