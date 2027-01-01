// Generated once from ms-odrawxml-08.xsd by a tool that is not in this repository. Edit by hand, with care.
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
pub struct ApplicationNonVisualDrawingProps {
    pub macro_: Option<String>,
    pub f_published: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ContentPartNonVisual {
    pub c_nv_pr: Option<Retained>,
    pub c_nv_content_part_pr: Option<Retained>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ContentPart {
    pub id: Option<String>,
    pub bw_mode: Option<String>,
    pub nv_content_part_pr: Option<Box<ContentPartNonVisual>>,
    pub nv_pr: Option<Box<ApplicationNonVisualDrawingProps>>,
    pub xfrm: Option<Retained>,
    pub ext_lst: Option<Retained>,
}

