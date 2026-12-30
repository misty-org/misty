// Generated once from ms-odrawxml-10.xsd by a tool that is not in this repository. Edit by hand, with care.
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

/// `c14:CT_BooleanFalse`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BooleanFalse {
    /// `val`.
    pub val: Option<bool>,
}

/// `c14:CT_InvertSolidFillFmt`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InvertSolidFillFmt {
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
}

/// `c14:CT_PivotOptions`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PivotOptions {
    /// `dropZoneFilter`.
    pub drop_zone_filter: Option<Box<BooleanFalse>>,
    /// `dropZoneCategories`.
    pub drop_zone_categories: Option<Box<BooleanFalse>>,
    /// `dropZoneData`.
    pub drop_zone_data: Option<Box<BooleanFalse>>,
    /// `dropZoneSeries`.
    pub drop_zone_series: Option<Box<BooleanFalse>>,
    /// `dropZonesVisible`.
    pub drop_zones_visible: Option<Box<BooleanFalse>>,
}

/// `c14:CT_Style`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Style {
    /// `val`.
    pub val: Option<u8>,
}
