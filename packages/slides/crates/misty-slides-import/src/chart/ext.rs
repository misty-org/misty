// Generated once from the extension schemas by a tool that is not in this repository. Edit by hand, with care.
//! What a chart's `ext` can hold.

use misty_slides_model::chart::ExtItem;

use super::{ChartReader, Res, NS_C14, NS_C15, NS_C16, NS_C16AC, NS_C16R2, NS_C16R3};
use crate::properties::Elem;

impl ChartReader<'_, '_> {
    /// One item of an `ext`. An item nothing here knows is reported and stays in the tree.
    pub(crate) fn ext_item(&mut self, el: &Elem) -> Res<ExtItem> {
        if el.in_namespace(NS_C14) {
            match el.local.as_str() {
                "pivotOptions" => return Ok(ExtItem::C14PivotOptions(Box::new(self.c14_pivot_options(el)?))),
                "invertSolidFillFmt" => return Ok(ExtItem::C14InvertSolidFillFmt(Box::new(self.c14_invert_solid_fill_fmt(el)?))),
                "style" => return Ok(ExtItem::C14Style(Box::new(self.c14_style(el)?))),
                _ => {}
            }
        }
        if el.in_namespace(NS_C15) {
            match el.local.as_str() {
                "pivotSource" => return Ok(ExtItem::C15PivotSource(Box::new(self.c_pivot_source(el)?))),
                "numFmt" => return Ok(ExtItem::C15NumFmt(Box::new(self.c_num_fmt(el)?))),
                "spPr" => return Ok(ExtItem::C15SpPr(self.shape(el)?)),
                "layout" => return Ok(ExtItem::C15Layout(Box::new(self.c_layout(el)?))),
                "fullRef" => return Ok(ExtItem::C15FullRef(Box::new(self.c15_full_ref(el)?))),
                "levelRef" => return Ok(ExtItem::C15LevelRef(Box::new(self.c15_level_ref(el)?))),
                "formulaRef" => return Ok(ExtItem::C15FormulaRef(Box::new(self.c15_formula_ref(el)?))),
                "filteredSeriesTitle" => return Ok(ExtItem::C15FilteredSeriesTitle(Box::new(self.c15_filtered_series_title(el)?))),
                "filteredCategoryTitle" => return Ok(ExtItem::C15FilteredCategoryTitle(Box::new(self.c15_filtered_category_title(el)?))),
                "filteredAreaSeries" => return Ok(ExtItem::C15FilteredAreaSeries(Box::new(self.c15_filtered_area_ser(el)?))),
                "filteredBarSeries" => return Ok(ExtItem::C15FilteredBarSeries(Box::new(self.c15_filtered_bar_ser(el)?))),
                "filteredBubbleSeries" => return Ok(ExtItem::C15FilteredBubbleSeries(Box::new(self.c15_filtered_bubble_ser(el)?))),
                "filteredLineSeries" => return Ok(ExtItem::C15FilteredLineSeries(Box::new(self.c15_filtered_line_ser(el)?))),
                "filteredPieSeries" => return Ok(ExtItem::C15FilteredPieSeries(Box::new(self.c15_filtered_pie_ser(el)?))),
                "filteredRadarSeries" => return Ok(ExtItem::C15FilteredRadarSeries(Box::new(self.c15_filtered_radar_ser(el)?))),
                "filteredScatterSeries" => return Ok(ExtItem::C15FilteredScatterSeries(Box::new(self.c15_filtered_scatter_ser(el)?))),
                "filteredSurfaceSeries" => return Ok(ExtItem::C15FilteredSurfaceSeries(Box::new(self.c15_filtered_surface_ser(el)?))),
                "datalabelsRange" => return Ok(ExtItem::C15DatalabelsRange(Box::new(self.c15_series_data_labels_range(el)?))),
                "categoryFilterExceptions" => return Ok(ExtItem::C15CategoryFilterExceptions(Box::new(self.c15_category_filter_exceptions(el)?))),
                "dlblFieldTable" => return Ok(ExtItem::C15DlblFieldTable(Box::new(self.c15_data_label_field_table(el)?))),
                "xForSave" => return Ok(ExtItem::C15XForSave(Box::new(self.c_boolean(el)?))),
                "showDataLabelsRange" => return Ok(ExtItem::C15ShowDataLabelsRange(Box::new(self.c_boolean(el)?))),
                "tx" => return Ok(ExtItem::C15Tx(Box::new(self.c_tx(el)?))),
                "showLeaderLines" => return Ok(ExtItem::C15ShowLeaderLines(Box::new(self.c_boolean(el)?))),
                "leaderLines" => return Ok(ExtItem::C15LeaderLines(Box::new(self.c_chart_lines(el)?))),
                "autoCat" => return Ok(ExtItem::C15AutoCat(Box::new(self.c_boolean(el)?))),
                _ => {}
            }
        }
        if el.in_namespace(NS_C16) {
            match el.local.as_str() {
                "datapointuniqueidmap" => return Ok(ExtItem::C16Datapointuniqueidmap(Box::new(self.c16_chart_data_point_unique_id_map(el)?))),
                "spPr" => return Ok(ExtItem::C16SpPr(self.shape(el)?)),
                "explosion" => return Ok(ExtItem::C16Explosion(Box::new(self.c_unsigned_int(el)?))),
                "invertIfNegative" => return Ok(ExtItem::C16InvertIfNegative(Box::new(self.c_boolean(el)?))),
                "bubble3D" => return Ok(ExtItem::C16Bubble3D(Box::new(self.c_boolean(el)?))),
                "marker" => return Ok(ExtItem::C16Marker(Box::new(self.c_marker(el)?))),
                "dLbl" => return Ok(ExtItem::C16DLbl(Box::new(self.c_d_lbl(el)?))),
                "categoryFilterExceptions" => return Ok(ExtItem::C16CategoryFilterExceptions(Box::new(self.c16_category_filter_exceptions(el)?))),
                "pivotOptions16" => return Ok(ExtItem::C16PivotOptions16(Box::new(self.c16_pivot_options16(el)?))),
                "uniqueId" => return Ok(ExtItem::C16UniqueId(Box::new(self.c16_chart_unique_id(el)?))),
                _ => {}
            }
        }
        if el.in_namespace(NS_C16AC) {
            match el.local.as_str() {
                "multiLvlStrLit" => return Ok(ExtItem::C16acMultiLvlStrLit(Box::new(self.c_multi_lvl_str_data(el)?))),
                _ => {}
            }
        }
        if el.in_namespace(NS_C16R2) {
            match el.local.as_str() {
                "formatcode2" => return Ok(ExtItem::C16r2Formatcode2(self.choice_text(el)?)),
                _ => {}
            }
        }
        if el.in_namespace(NS_C16R3) {
            match el.local.as_str() {
                "dataDisplayOptions16" => return Ok(ExtItem::C16r3DataDisplayOptions16(Box::new(self.c16r3_data_display_options16(el)?))),
                _ => {}
            }
        }
        Ok(ExtItem::Other(self.retain(el)))
    }
}
