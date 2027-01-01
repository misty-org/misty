// Generated once from ms-odrawxml-20.xsd by a tool that is not in this repository. Edit by hand, with care.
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
pub struct ChartUniqueID {
    pub val: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChartDataPointUniqueIDMapEntry {
    pub ptidx: Option<u32>,
    pub unique_id: Option<Box<ChartUniqueID>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChartDataPointUniqueIDMap {
    pub ptentry: Vec<ChartDataPointUniqueIDMapEntry>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BooleanFalse {
    pub val: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CategoryFilterException {
    pub unique_id: Option<Box<ChartUniqueID>>,
    pub sp_pr: Option<Box<ShapeProperties>>,
    pub explosion: Option<Box<super::c::UnsignedInt>>,
    pub invert_if_negative: Option<Box<super::c::Boolean>>,
    pub bubble3_d: Option<Box<super::c::Boolean>>,
    pub marker: Option<Box<super::c::Marker>>,
    pub d_lbl: Option<Box<super::c::DLbl>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CategoryFilterExceptions {
    pub category_filter_exception: Vec<CategoryFilterException>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PivotOptions16 {
    pub show_expand_collapse_field_buttons: Option<Box<BooleanFalse>>,
}
