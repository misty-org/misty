// Generated once from ms-odrawxml-10.xsd by a tool that is not in this repository. Edit by hand, with care.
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
pub struct BooleanFalse {
    pub val: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InvertSolidFillFmt {
    pub sp_pr: Option<Box<ShapeProperties>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PivotOptions {
    pub drop_zone_filter: Option<Box<BooleanFalse>>,
    pub drop_zone_categories: Option<Box<BooleanFalse>>,
    pub drop_zone_data: Option<Box<BooleanFalse>>,
    pub drop_zone_series: Option<Box<BooleanFalse>>,
    pub drop_zones_visible: Option<Box<BooleanFalse>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Style {
    pub val: Option<u8>,
}
