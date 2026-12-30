// Generated once from the extension schemas by a tool that is not in this repository. Edit by hand, with care.
//! What a chart's `ext` can hold.

use super::{Retained, c, c14, c15, c16, c16r3};
use crate::drawing::ShapeProperties;

/// An item of a `c:CT_Extension` or `cx:CT_Extension`: one a schema here names, or one
/// nothing here knows, which stays in the tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExtItem {
    /// `c14:pivotOptions`.
    C14PivotOptions(Box<c14::PivotOptions>),
    /// `c14:invertSolidFillFmt`.
    C14InvertSolidFillFmt(Box<c14::InvertSolidFillFmt>),
    /// `c14:style`.
    C14Style(Box<c14::Style>),
    /// `c15:pivotSource`.
    C15PivotSource(Box<c::PivotSource>),
    /// `c15:numFmt`.
    C15NumFmt(Box<c::NumFmt>),
    /// `c15:spPr`.
    C15SpPr(Box<ShapeProperties>),
    /// `c15:layout`.
    C15Layout(Box<c::Layout>),
    /// `c15:fullRef`.
    C15FullRef(Box<c15::FullRef>),
    /// `c15:levelRef`.
    C15LevelRef(Box<c15::LevelRef>),
    /// `c15:formulaRef`.
    C15FormulaRef(Box<c15::FormulaRef>),
    /// `c15:filteredSeriesTitle`.
    C15FilteredSeriesTitle(Box<c15::FilteredSeriesTitle>),
    /// `c15:filteredCategoryTitle`.
    C15FilteredCategoryTitle(Box<c15::FilteredCategoryTitle>),
    /// `c15:filteredAreaSeries`.
    C15FilteredAreaSeries(Box<c15::FilteredAreaSer>),
    /// `c15:filteredBarSeries`.
    C15FilteredBarSeries(Box<c15::FilteredBarSer>),
    /// `c15:filteredBubbleSeries`.
    C15FilteredBubbleSeries(Box<c15::FilteredBubbleSer>),
    /// `c15:filteredLineSeries`.
    C15FilteredLineSeries(Box<c15::FilteredLineSer>),
    /// `c15:filteredPieSeries`.
    C15FilteredPieSeries(Box<c15::FilteredPieSer>),
    /// `c15:filteredRadarSeries`.
    C15FilteredRadarSeries(Box<c15::FilteredRadarSer>),
    /// `c15:filteredScatterSeries`.
    C15FilteredScatterSeries(Box<c15::FilteredScatterSer>),
    /// `c15:filteredSurfaceSeries`.
    C15FilteredSurfaceSeries(Box<c15::FilteredSurfaceSer>),
    /// `c15:datalabelsRange`.
    C15DatalabelsRange(Box<c15::SeriesDataLabelsRange>),
    /// `c15:categoryFilterExceptions`.
    C15CategoryFilterExceptions(Box<c15::CategoryFilterExceptions>),
    /// `c15:dlblFieldTable`.
    C15DlblFieldTable(Box<c15::DataLabelFieldTable>),
    /// `c15:xForSave`.
    C15XForSave(Box<c::Boolean>),
    /// `c15:showDataLabelsRange`.
    C15ShowDataLabelsRange(Box<c::Boolean>),
    /// `c15:tx`.
    C15Tx(Box<c::Tx>),
    /// `c15:showLeaderLines`.
    C15ShowLeaderLines(Box<c::Boolean>),
    /// `c15:leaderLines`.
    C15LeaderLines(Box<c::ChartLines>),
    /// `c15:autoCat`.
    C15AutoCat(Box<c::Boolean>),
    /// `c16:datapointuniqueidmap`.
    C16Datapointuniqueidmap(Box<c16::ChartDataPointUniqueIDMap>),
    /// `c16:spPr`.
    C16SpPr(Box<ShapeProperties>),
    /// `c16:explosion`.
    C16Explosion(Box<c::UnsignedInt>),
    /// `c16:invertIfNegative`.
    C16InvertIfNegative(Box<c::Boolean>),
    /// `c16:bubble3D`.
    C16Bubble3D(Box<c::Boolean>),
    /// `c16:marker`.
    C16Marker(Box<c::Marker>),
    /// `c16:dLbl`.
    C16DLbl(Box<c::DLbl>),
    /// `c16:categoryFilterExceptions`.
    C16CategoryFilterExceptions(Box<c16::CategoryFilterExceptions>),
    /// `c16:pivotOptions16`.
    C16PivotOptions16(Box<c16::PivotOptions16>),
    /// `c16ac:multiLvlStrLit`.
    C16acMultiLvlStrLit(Box<c::MultiLvlStrData>),
    /// `c16r2:formatcode2`.
    C16r2Formatcode2(String),
    /// `c16r3:dataDisplayOptions16`.
    C16r3DataDisplayOptions16(Box<c16r3::DataDisplayOptions16>),
    /// `c16:uniqueId`.
    C16UniqueId(Box<c16::ChartUniqueID>),
    /// Anything else.
    Other(Retained),
}
