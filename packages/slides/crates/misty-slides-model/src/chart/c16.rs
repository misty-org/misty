// Generated once from ms-odrawxml-20.xsd by a tool that is not in this repository. Edit by hand, with care.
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

/// `c16:CT_ChartUniqueID`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChartUniqueID {
    /// `val`.
    pub val: Option<String>,
}

/// `c16:CT_ChartDataPointUniqueIDMapEntry`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChartDataPointUniqueIDMapEntry {
    /// `ptidx`.
    pub ptidx: Option<u32>,
    /// `uniqueID`.
    pub unique_id: Option<Box<ChartUniqueID>>,
}

/// `c16:CT_ChartDataPointUniqueIDMap`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChartDataPointUniqueIDMap {
    /// `ptentry`.
    pub ptentry: Vec<ChartDataPointUniqueIDMapEntry>,
}

/// `c16:CT_BooleanFalse`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BooleanFalse {
    /// `val`.
    pub val: Option<bool>,
}

/// `c16:CT_CategoryFilterException`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CategoryFilterException {
    /// `uniqueId`.
    pub unique_id: Option<Box<ChartUniqueID>>,
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
    /// `explosion`.
    pub explosion: Option<Box<super::c::UnsignedInt>>,
    /// `invertIfNegative`.
    pub invert_if_negative: Option<Box<super::c::Boolean>>,
    /// `bubble3D`.
    pub bubble3_d: Option<Box<super::c::Boolean>>,
    /// `marker`.
    pub marker: Option<Box<super::c::Marker>>,
    /// `dLbl`.
    pub d_lbl: Option<Box<super::c::DLbl>>,
}

/// `c16:CT_CategoryFilterExceptions`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CategoryFilterExceptions {
    /// `categoryFilterException`.
    pub category_filter_exception: Vec<CategoryFilterException>,
}

/// `c16:CT_PivotOptions16`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PivotOptions16 {
    /// `showExpandCollapseFieldButtons`.
    pub show_expand_collapse_field_buttons: Option<Box<BooleanFalse>>,
}
