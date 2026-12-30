// Generated once from ms-odrawxml-13.xsd by a tool that is not in this repository. Edit by hand, with care.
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

/// `c15:CT_FullRef`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FullRef {
    /// `sqref`.
    pub sqref: Option<String>,
}

/// `c15:CT_LevelRef`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LevelRef {
    /// `sqref`.
    pub sqref: Option<String>,
}

/// `c15:CT_FormulaRef`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FormulaRef {
    /// `sqref`.
    pub sqref: Option<String>,
}

/// `c15:CT_FilteredSeriesTitle`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FilteredSeriesTitle {
    /// `tx`.
    pub tx: Option<Box<super::c::SerTx>>,
}

/// `c15:CT_FilteredCategoryTitle`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FilteredCategoryTitle {
    /// `cat`.
    pub cat: Option<Box<super::c::AxDataSource>>,
}

/// `c15:CT_FilteredBarSer`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FilteredBarSer {
    /// `ser`.
    pub ser: Option<Box<super::c::BarSer>>,
}

/// `c15:CT_FilteredLineSer`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FilteredLineSer {
    /// `ser`.
    pub ser: Option<Box<super::c::LineSer>>,
}

/// `c15:CT_FilteredScatterSer`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FilteredScatterSer {
    /// `ser`.
    pub ser: Option<Box<super::c::ScatterSer>>,
}

/// `c15:CT_FilteredAreaSer`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FilteredAreaSer {
    /// `ser`.
    pub ser: Option<Box<super::c::AreaSer>>,
}

/// `c15:CT_FilteredPieSer`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FilteredPieSer {
    /// `ser`.
    pub ser: Option<Box<super::c::PieSer>>,
}

/// `c15:CT_FilteredBubbleSer`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FilteredBubbleSer {
    /// `ser`.
    pub ser: Option<Box<super::c::BubbleSer>>,
}

/// `c15:CT_FilteredRadarSer`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FilteredRadarSer {
    /// `ser`.
    pub ser: Option<Box<super::c::RadarSer>>,
}

/// `c15:CT_FilteredSurfaceSer`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FilteredSurfaceSer {
    /// `ser`.
    pub ser: Option<Box<super::c::SurfaceSer>>,
}

/// `c15:CT_SeriesDataLabelsRange`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SeriesDataLabelsRange {
    /// `f`.
    pub f: Option<String>,
    /// `dlblRangeCache`.
    pub dlbl_range_cache: Option<Box<super::c::StrData>>,
}

/// `c15:CT_CategoryFilterException`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CategoryFilterException {
    /// `sqref`.
    pub sqref: Option<String>,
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

/// `c15:CT_CategoryFilterExceptions`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CategoryFilterExceptions {
    /// `categoryFilterException`.
    pub category_filter_exception: Vec<CategoryFilterException>,
}

/// `c15:CT_DataLabelFieldTableEntry`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DataLabelFieldTableEntry {
    /// `txfldGUID`.
    pub txfld_guid: Option<String>,
    /// `f`.
    pub f: Option<String>,
    /// `dlblFieldTableCache`.
    pub dlbl_field_table_cache: Option<Box<super::c::StrData>>,
}

/// `c15:CT_DataLabelFieldTable`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DataLabelFieldTable {
    /// `dlblFTEntry`.
    pub dlbl_ft_entry: Vec<DataLabelFieldTableEntry>,
}

