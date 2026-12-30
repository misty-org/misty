// Generated once from the extension schemas by a tool that is not in this repository. Edit by hand, with care.
//! What a chart's `ext` can hold.

use misty_slides_model::chart::ExtItem;

use super::{C14, C15, C16, C16AC, C16R2, C16R3, N};

/// The node for one item of an `ext`.
pub(crate) fn ext_item(item: &ExtItem) -> N {
    match item {
        ExtItem::C14PivotOptions(x) => super::c14::c14_pivot_options(x, "pivotOptions", C14),
        ExtItem::C14InvertSolidFillFmt(x) => super::c14::c14_invert_solid_fill_fmt(x, "invertSolidFillFmt", C14),
        ExtItem::C14Style(x) => super::c14::c14_style(x, "style", C14),
        ExtItem::C15PivotSource(x) => super::c::c_pivot_source(x, "pivotSource", C15),
        ExtItem::C15NumFmt(x) => super::c::c_num_fmt(x, "numFmt", C15),
        ExtItem::C15SpPr(x) => N::shape(C15, "spPr", x),
        ExtItem::C15Layout(x) => super::c::c_layout(x, "layout", C15),
        ExtItem::C15FullRef(x) => super::c15::c15_full_ref(x, "fullRef", C15),
        ExtItem::C15LevelRef(x) => super::c15::c15_level_ref(x, "levelRef", C15),
        ExtItem::C15FormulaRef(x) => super::c15::c15_formula_ref(x, "formulaRef", C15),
        ExtItem::C15FilteredSeriesTitle(x) => super::c15::c15_filtered_series_title(x, "filteredSeriesTitle", C15),
        ExtItem::C15FilteredCategoryTitle(x) => super::c15::c15_filtered_category_title(x, "filteredCategoryTitle", C15),
        ExtItem::C15FilteredAreaSeries(x) => super::c15::c15_filtered_area_ser(x, "filteredAreaSeries", C15),
        ExtItem::C15FilteredBarSeries(x) => super::c15::c15_filtered_bar_ser(x, "filteredBarSeries", C15),
        ExtItem::C15FilteredBubbleSeries(x) => super::c15::c15_filtered_bubble_ser(x, "filteredBubbleSeries", C15),
        ExtItem::C15FilteredLineSeries(x) => super::c15::c15_filtered_line_ser(x, "filteredLineSeries", C15),
        ExtItem::C15FilteredPieSeries(x) => super::c15::c15_filtered_pie_ser(x, "filteredPieSeries", C15),
        ExtItem::C15FilteredRadarSeries(x) => super::c15::c15_filtered_radar_ser(x, "filteredRadarSeries", C15),
        ExtItem::C15FilteredScatterSeries(x) => super::c15::c15_filtered_scatter_ser(x, "filteredScatterSeries", C15),
        ExtItem::C15FilteredSurfaceSeries(x) => super::c15::c15_filtered_surface_ser(x, "filteredSurfaceSeries", C15),
        ExtItem::C15DatalabelsRange(x) => super::c15::c15_series_data_labels_range(x, "datalabelsRange", C15),
        ExtItem::C15CategoryFilterExceptions(x) => super::c15::c15_category_filter_exceptions(x, "categoryFilterExceptions", C15),
        ExtItem::C15DlblFieldTable(x) => super::c15::c15_data_label_field_table(x, "dlblFieldTable", C15),
        ExtItem::C15XForSave(x) => super::c::c_boolean(x, "xForSave", C15),
        ExtItem::C15ShowDataLabelsRange(x) => super::c::c_boolean(x, "showDataLabelsRange", C15),
        ExtItem::C15Tx(x) => super::c::c_tx(x, "tx", C15),
        ExtItem::C15ShowLeaderLines(x) => super::c::c_boolean(x, "showLeaderLines", C15),
        ExtItem::C15LeaderLines(x) => super::c::c_chart_lines(x, "leaderLines", C15),
        ExtItem::C15AutoCat(x) => super::c::c_boolean(x, "autoCat", C15),
        ExtItem::C16Datapointuniqueidmap(x) => super::c16::c16_chart_data_point_unique_id_map(x, "datapointuniqueidmap", C16),
        ExtItem::C16SpPr(x) => N::shape(C16, "spPr", x),
        ExtItem::C16Explosion(x) => super::c::c_unsigned_int(x, "explosion", C16),
        ExtItem::C16InvertIfNegative(x) => super::c::c_boolean(x, "invertIfNegative", C16),
        ExtItem::C16Bubble3D(x) => super::c::c_boolean(x, "bubble3D", C16),
        ExtItem::C16Marker(x) => super::c::c_marker(x, "marker", C16),
        ExtItem::C16DLbl(x) => super::c::c_d_lbl(x, "dLbl", C16),
        ExtItem::C16CategoryFilterExceptions(x) => super::c16::c16_category_filter_exceptions(x, "categoryFilterExceptions", C16),
        ExtItem::C16PivotOptions16(x) => super::c16::c16_pivot_options16(x, "pivotOptions16", C16),
        ExtItem::C16acMultiLvlStrLit(x) => super::c::c_multi_lvl_str_data(x, "multiLvlStrLit", C16AC),
        ExtItem::C16r2Formatcode2(x) => N::text_element(C16R2, "formatcode2", x),
        ExtItem::C16r3DataDisplayOptions16(x) => super::c16r3::c16r3_data_display_options16(x, "dataDisplayOptions16", C16R3),
        ExtItem::C16UniqueId(x) => super::c16::c16_chart_unique_id(x, "uniqueId", C16),
        ExtItem::Other(x) => N::retained(x),
    }
}
