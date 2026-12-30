// Generated once from ms-odrawxml-15.xsd by a tool that is not in this repository. Edit by hand, with care.
//! What this namespace's values say the tree should hold.

#[allow(unused_imports)] // Each namespace uses its own few of these.
use misty_slides_model::chart::cs::*;
#[allow(unused_imports)]
use misty_slides_model::chart::{c, c14, c15, c16, c16r3, cdr, cdr14, cs, cx};

#[allow(unused_imports)]
use super::{C, C14, C15, C16, C16AC, C16R2, C16R3, CDR, CDR14, CS, CX, N, Space, dml};

pub(crate) fn cs_color_style_variation(v: &ColorStyleVariation, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["tint", "shade", "comp", "inv", "gray", "alpha", "alphaOff", "alphaMod", "hue", "hueOff", "hueMod", "sat", "satOff", "satMod", "lum", "lumOff", "lumMod", "red", "redOff", "redMod", "green", "greenOff", "greenMod", "blue", "blueOff", "blueMod", "gamma", "invGamma"]);
    for x in &v.transforms {
        n.push(N::retained(x));
    }
    n
}

pub(crate) fn cs_color_style(v: &ColorStyle, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["scrgbClr", "srgbClr", "hslClr", "sysClr", "schemeClr", "prstClr", "variation", "extLst"]);
    n.attr("meth", v.meth.as_ref());
    n.attr("id", v.id.as_ref());
    for x in &v.colors {
        n.push(N::color(x));
    }
    for x in &v.variation {
        n.push(super::cs::cs_color_style_variation(x, "variation", CS));
    }
    if let Some(x) = &v.ext_lst {
        n.push(N::retained(x));
    }
    n
}

pub(crate) fn cs_style_color(v: &StyleColor, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["tint", "shade", "comp", "inv", "gray", "alpha", "alphaOff", "alphaMod", "hue", "hueOff", "hueMod", "sat", "satOff", "satMod", "lum", "lumOff", "lumMod", "red", "redOff", "redMod", "green", "greenOff", "greenMod", "blue", "blueOff", "blueMod", "gamma", "invGamma"]);
    n.attr("val", v.val.as_ref());
    for x in &v.transforms {
        n.push(N::retained(x));
    }
    n
}

pub(crate) fn cs_style_reference(v: &StyleReference, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["scrgbClr", "srgbClr", "hslClr", "sysClr", "schemeClr", "prstClr", "styleClr"]);
    n.attr("idx", v.idx.as_ref());
    n.attr("mods", v.mods.as_ref());
    if let Some(x) = &v.color {
        n.push(N::color(x));
    }
    if let Some(x) = &v.style_clr {
        n.push(super::cs::cs_style_color(x, "styleClr", CS));
    }
    n
}

pub(crate) fn cs_font_reference(v: &FontReference, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["scrgbClr", "srgbClr", "hslClr", "sysClr", "schemeClr", "prstClr", "styleClr"]);
    n.attr("idx", v.idx.as_ref());
    n.attr("mods", v.mods.as_ref());
    if let Some(x) = &v.color {
        n.push(N::color(x));
    }
    if let Some(x) = &v.style_clr {
        n.push(super::cs::cs_style_color(x, "styleClr", CS));
    }
    n
}

pub(crate) fn cs_marker_layout(v: &MarkerLayout, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("symbol", v.symbol.as_ref());
    n.attr("size", v.size.as_ref());
    n
}

pub(crate) fn cs_style_entry(v: &StyleEntry, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["lnRef", "lineWidthScale", "fillRef", "effectRef", "fontRef", "spPr", "defRPr", "bodyPr", "extLst"]);
    n.attr("mods", v.mods.as_ref());
    if let Some(x) = &v.ln_ref {
        n.push(super::cs::cs_style_reference(x, "lnRef", CS));
    }
    if let Some(x) = &v.line_width_scale {
        n.push(N::text_element(CS, "lineWidthScale", x));
    }
    if let Some(x) = &v.fill_ref {
        n.push(super::cs::cs_style_reference(x, "fillRef", CS));
    }
    if let Some(x) = &v.effect_ref {
        n.push(super::cs::cs_style_reference(x, "effectRef", CS));
    }
    if let Some(x) = &v.font_ref {
        n.push(super::cs::cs_font_reference(x, "fontRef", CS));
    }
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(CS, "spPr", x));
    }
    if let Some(x) = &v.def_r_pr {
        n.push(N::retained(x));
    }
    if let Some(x) = &v.body_pr {
        n.push(N::retained(x));
    }
    if let Some(x) = &v.ext_lst {
        n.push(N::retained(x));
    }
    n
}

pub(crate) fn cs_chart_style(v: &ChartStyle, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["axisTitle", "categoryAxis", "chartArea", "dataLabel", "dataLabelCallout", "dataPoint", "dataPoint3D", "dataPointLine", "dataPointMarker", "dataPointMarkerLayout", "dataPointWireframe", "dataTable", "downBar", "dropLine", "errorBar", "floor", "gridlineMajor", "gridlineMinor", "hiLoLine", "leaderLine", "legend", "plotArea", "plotArea3D", "seriesAxis", "seriesLine", "title", "trendline", "trendlineLabel", "upBar", "valueAxis", "wall", "extLst"]);
    n.attr("id", v.id.as_ref());
    if let Some(x) = &v.axis_title {
        n.push(super::cs::cs_style_entry(x, "axisTitle", CS));
    }
    if let Some(x) = &v.category_axis {
        n.push(super::cs::cs_style_entry(x, "categoryAxis", CS));
    }
    if let Some(x) = &v.chart_area {
        n.push(super::cs::cs_style_entry(x, "chartArea", CS));
    }
    if let Some(x) = &v.data_label {
        n.push(super::cs::cs_style_entry(x, "dataLabel", CS));
    }
    if let Some(x) = &v.data_label_callout {
        n.push(super::cs::cs_style_entry(x, "dataLabelCallout", CS));
    }
    if let Some(x) = &v.data_point {
        n.push(super::cs::cs_style_entry(x, "dataPoint", CS));
    }
    if let Some(x) = &v.data_point3_d {
        n.push(super::cs::cs_style_entry(x, "dataPoint3D", CS));
    }
    if let Some(x) = &v.data_point_line {
        n.push(super::cs::cs_style_entry(x, "dataPointLine", CS));
    }
    if let Some(x) = &v.data_point_marker {
        n.push(super::cs::cs_style_entry(x, "dataPointMarker", CS));
    }
    if let Some(x) = &v.data_point_marker_layout {
        n.push(super::cs::cs_marker_layout(x, "dataPointMarkerLayout", CS));
    }
    if let Some(x) = &v.data_point_wireframe {
        n.push(super::cs::cs_style_entry(x, "dataPointWireframe", CS));
    }
    if let Some(x) = &v.data_table {
        n.push(super::cs::cs_style_entry(x, "dataTable", CS));
    }
    if let Some(x) = &v.down_bar {
        n.push(super::cs::cs_style_entry(x, "downBar", CS));
    }
    if let Some(x) = &v.drop_line {
        n.push(super::cs::cs_style_entry(x, "dropLine", CS));
    }
    if let Some(x) = &v.error_bar {
        n.push(super::cs::cs_style_entry(x, "errorBar", CS));
    }
    if let Some(x) = &v.floor {
        n.push(super::cs::cs_style_entry(x, "floor", CS));
    }
    if let Some(x) = &v.gridline_major {
        n.push(super::cs::cs_style_entry(x, "gridlineMajor", CS));
    }
    if let Some(x) = &v.gridline_minor {
        n.push(super::cs::cs_style_entry(x, "gridlineMinor", CS));
    }
    if let Some(x) = &v.hi_lo_line {
        n.push(super::cs::cs_style_entry(x, "hiLoLine", CS));
    }
    if let Some(x) = &v.leader_line {
        n.push(super::cs::cs_style_entry(x, "leaderLine", CS));
    }
    if let Some(x) = &v.legend {
        n.push(super::cs::cs_style_entry(x, "legend", CS));
    }
    if let Some(x) = &v.plot_area {
        n.push(super::cs::cs_style_entry(x, "plotArea", CS));
    }
    if let Some(x) = &v.plot_area3_d {
        n.push(super::cs::cs_style_entry(x, "plotArea3D", CS));
    }
    if let Some(x) = &v.series_axis {
        n.push(super::cs::cs_style_entry(x, "seriesAxis", CS));
    }
    if let Some(x) = &v.series_line {
        n.push(super::cs::cs_style_entry(x, "seriesLine", CS));
    }
    if let Some(x) = &v.title {
        n.push(super::cs::cs_style_entry(x, "title", CS));
    }
    if let Some(x) = &v.trendline {
        n.push(super::cs::cs_style_entry(x, "trendline", CS));
    }
    if let Some(x) = &v.trendline_label {
        n.push(super::cs::cs_style_entry(x, "trendlineLabel", CS));
    }
    if let Some(x) = &v.up_bar {
        n.push(super::cs::cs_style_entry(x, "upBar", CS));
    }
    if let Some(x) = &v.value_axis {
        n.push(super::cs::cs_style_entry(x, "valueAxis", CS));
    }
    if let Some(x) = &v.wall {
        n.push(super::cs::cs_style_entry(x, "wall", CS));
    }
    if let Some(x) = &v.ext_lst {
        n.push(N::retained(x));
    }
    n
}
