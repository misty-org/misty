// Generated once from ms-odrawxml-13.xsd by a tool that is not in this repository. Edit by hand, with care.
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
pub struct FullRef {
    pub sqref: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LevelRef {
    pub sqref: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FormulaRef {
    pub sqref: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FilteredSeriesTitle {
    pub tx: Option<Box<super::c::SerTx>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FilteredCategoryTitle {
    pub cat: Option<Box<super::c::AxDataSource>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FilteredBarSer {
    pub ser: Option<Box<super::c::BarSer>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FilteredLineSer {
    pub ser: Option<Box<super::c::LineSer>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FilteredScatterSer {
    pub ser: Option<Box<super::c::ScatterSer>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FilteredAreaSer {
    pub ser: Option<Box<super::c::AreaSer>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FilteredPieSer {
    pub ser: Option<Box<super::c::PieSer>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FilteredBubbleSer {
    pub ser: Option<Box<super::c::BubbleSer>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FilteredRadarSer {
    pub ser: Option<Box<super::c::RadarSer>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FilteredSurfaceSer {
    pub ser: Option<Box<super::c::SurfaceSer>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SeriesDataLabelsRange {
    pub f: Option<String>,
    pub dlbl_range_cache: Option<Box<super::c::StrData>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CategoryFilterException {
    pub sqref: Option<String>,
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
pub struct DataLabelFieldTableEntry {
    pub txfld_guid: Option<String>,
    pub f: Option<String>,
    pub dlbl_field_table_cache: Option<Box<super::c::StrData>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DataLabelFieldTable {
    pub dlbl_ft_entry: Vec<DataLabelFieldTableEntry>,
}

