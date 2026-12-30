// Generated once from ms-odrawxml-22.xsd by a tool that is not in this repository. Edit by hand, with care.
//! What this namespace's values say the tree should hold.

#[allow(unused_imports)] // Each namespace uses its own few of these.
use misty_slides_model::chart::cx::*;
#[allow(unused_imports)]
use misty_slides_model::chart::{c, c14, c15, c16, c16r3, cdr, cdr14, cs, cx};

#[allow(unused_imports)]
use super::{C, C14, C15, C16, C16AC, C16R2, C16R3, CDR, CDR14, CS, CX, N, Space, dml};

pub(crate) fn cx_extension(v: &Extension, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("uri", v.uri.as_ref());
    for x in &v.items {
        n.push(super::ext_item(x));
    }
    n
}

pub(crate) fn cx_extension_list(v: &ExtensionList, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["ext"]);
    for x in &v.ext {
        n.push(super::cx::cx_extension(x, "ext", CX));
    }
    n
}

pub(crate) fn cx_number_format(v: &NumberFormat, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("formatCode", v.format_code.as_ref());
    n.attr("sourceLinked", v.source_linked.as_ref());
    n
}

pub(crate) fn cx_value_colors(v: &ValueColors, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["minColor", "midColor", "maxColor"]);
    if let Some(x) = &v.min_color {
        n.push(N::retained(x));
    }
    if let Some(x) = &v.mid_color {
        n.push(N::retained(x));
    }
    if let Some(x) = &v.max_color {
        n.push(N::retained(x));
    }
    n
}

pub(crate) fn cx_external_data(v: &ExternalData, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.rel_attr("id", v.id.as_ref());
    n.qualified_attr(CX, "autoUpdate", v.auto_update.as_ref());
    n
}

pub(crate) fn cx_formula(v: &Formula, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("dir", v.dir.as_ref());
    n.set_text(v.value.as_ref());
    n
}

pub(crate) fn cx_data_id(v: &DataId, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn cx_string_value(v: &StringValue, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("idx", v.idx.as_ref());
    n.set_text(v.value.as_ref());
    n
}

pub(crate) fn cx_string_level(v: &StringLevel, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["pt"]);
    n.attr("ptCount", v.pt_count.as_ref());
    n.attr("name", v.name.as_ref());
    for x in &v.pt {
        n.push(super::cx::cx_string_value(x, "pt", CX));
    }
    n
}

pub(crate) fn cx_string_dimension(v: &StringDimension, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["f", "nf", "lvl"]);
    n.attr("type", v.type_.as_ref());
    if let Some(x) = &v.f {
        n.push(super::cx::cx_formula(x, "f", CX));
    }
    if let Some(x) = &v.nf {
        n.push(super::cx::cx_formula(x, "nf", CX));
    }
    for x in &v.lvl {
        n.push(super::cx::cx_string_level(x, "lvl", CX));
    }
    n
}

pub(crate) fn cx_numeric_value(v: &NumericValue, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("idx", v.idx.as_ref());
    n.set_text(v.value.as_ref());
    n
}

pub(crate) fn cx_numeric_level(v: &NumericLevel, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["pt"]);
    n.attr("ptCount", v.pt_count.as_ref());
    n.attr("formatCode", v.format_code.as_ref());
    n.attr("name", v.name.as_ref());
    for x in &v.pt {
        n.push(super::cx::cx_numeric_value(x, "pt", CX));
    }
    n
}

pub(crate) fn cx_numeric_dimension(v: &NumericDimension, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["f", "nf", "lvl"]);
    n.attr("type", v.type_.as_ref());
    if let Some(x) = &v.f {
        n.push(super::cx::cx_formula(x, "f", CX));
    }
    if let Some(x) = &v.nf {
        n.push(super::cx::cx_formula(x, "nf", CX));
    }
    for x in &v.lvl {
        n.push(super::cx::cx_numeric_level(x, "lvl", CX));
    }
    n
}

pub(crate) fn cx_data(v: &Data, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["numDim", "strDim", "extLst"]);
    n.attr("id", v.id.as_ref());
    for x in &v.choice {
        n.push(match x {
            DataChoice::NumDim(x) => super::cx::cx_numeric_dimension(x, "numDim", CX),
            DataChoice::StrDim(x) => super::cx::cx_string_dimension(x, "strDim", CX),
        });
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::cx::cx_extension_list(x, "extLst", CX));
    }
    n
}

pub(crate) fn cx_chart_data(v: &ChartData, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["externalData", "data", "extLst"]);
    if let Some(x) = &v.external_data {
        n.push(super::cx::cx_external_data(x, "externalData", CX));
    }
    for x in &v.data {
        n.push(super::cx::cx_data(x, "data", CX));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::cx::cx_extension_list(x, "extLst", CX));
    }
    n
}

pub(crate) fn cx_text_data(v: &TextData, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["f", "v"]);
    if let Some(x) = &v.f {
        n.push(super::cx::cx_formula(x, "f", CX));
    }
    if let Some(x) = &v.v {
        n.push(N::text_element(CX, "v", x));
    }
    n
}

pub(crate) fn cx_text(v: &Text, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["txData", "rich"]);
    if let Some(x) = &v.tx_data {
        n.push(super::cx::cx_text_data(x, "txData", CX));
    }
    if let Some(x) = &v.rich {
        n.push(N::text_body(CX, "rich", x));
    }
    n
}

pub(crate) fn cx_offset(v: &Offset, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("top", v.top.as_ref());
    n.attr("left", v.left.as_ref());
    n
}

pub(crate) fn cx_chart_title(v: &ChartTitle, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["tx", "spPr", "txPr", "offset", "extLst"]);
    n.attr("pos", v.pos.as_ref());
    n.attr("align", v.align.as_ref());
    n.attr("overlay", v.overlay.as_ref());
    if let Some(x) = &v.tx {
        n.push(super::cx::cx_text(x, "tx", CX));
    }
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(CX, "spPr", x));
    }
    if let Some(x) = &v.tx_pr {
        n.push(N::text_body(CX, "txPr", x));
    }
    if let Some(x) = &v.offset {
        n.push(super::cx::cx_offset(x, "offset", CX));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::cx::cx_extension_list(x, "extLst", CX));
    }
    n
}

pub(crate) fn cx_category_axis_scaling(v: &CategoryAxisScaling, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("gapWidth", v.gap_width.as_ref());
    n
}

pub(crate) fn cx_value_axis_scaling(v: &ValueAxisScaling, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("max", v.max.as_ref());
    n.attr("min", v.min.as_ref());
    n.attr("majorUnit", v.major_unit.as_ref());
    n.attr("minorUnit", v.minor_unit.as_ref());
    n
}

pub(crate) fn cx_axis_title(v: &AxisTitle, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["tx", "spPr", "txPr", "offset", "extLst"]);
    if let Some(x) = &v.tx {
        n.push(super::cx::cx_text(x, "tx", CX));
    }
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(CX, "spPr", x));
    }
    if let Some(x) = &v.tx_pr {
        n.push(N::text_body(CX, "txPr", x));
    }
    if let Some(x) = &v.offset {
        n.push(super::cx::cx_offset(x, "offset", CX));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::cx::cx_extension_list(x, "extLst", CX));
    }
    n
}

pub(crate) fn cx_axis_units_label(v: &AxisUnitsLabel, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["tx", "spPr", "txPr", "extLst"]);
    if let Some(x) = &v.tx {
        n.push(super::cx::cx_text(x, "tx", CX));
    }
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(CX, "spPr", x));
    }
    if let Some(x) = &v.tx_pr {
        n.push(N::text_body(CX, "txPr", x));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::cx::cx_extension_list(x, "extLst", CX));
    }
    n
}

pub(crate) fn cx_axis_units(v: &AxisUnits, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["unitsLabel", "extLst"]);
    n.attr("unit", v.unit.as_ref());
    if let Some(x) = &v.units_label {
        n.push(super::cx::cx_axis_units_label(x, "unitsLabel", CX));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::cx::cx_extension_list(x, "extLst", CX));
    }
    n
}

pub(crate) fn cx_gridlines(v: &Gridlines, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["spPr", "extLst"]);
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(CX, "spPr", x));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::cx::cx_extension_list(x, "extLst", CX));
    }
    n
}

pub(crate) fn cx_tick_marks(v: &TickMarks, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["extLst"]);
    n.attr("type", v.type_.as_ref());
    if let Some(x) = &v.ext_lst {
        n.push(super::cx::cx_extension_list(x, "extLst", CX));
    }
    n
}

pub(crate) fn cx_tick_labels(v: &TickLabels, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["extLst"]);
    if let Some(x) = &v.ext_lst {
        n.push(super::cx::cx_extension_list(x, "extLst", CX));
    }
    n
}

pub(crate) fn cx_axis(v: &Axis, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["catScaling", "valScaling", "title", "units", "majorGridlines", "minorGridlines", "majorTickMarks", "minorTickMarks", "tickLabels", "numFmt", "spPr", "txPr", "extLst"]);
    n.attr("id", v.id.as_ref());
    n.attr("hidden", v.hidden.as_ref());
    if let Some(x) = &v.cat_scaling {
        n.push(super::cx::cx_category_axis_scaling(x, "catScaling", CX));
    }
    if let Some(x) = &v.val_scaling {
        n.push(super::cx::cx_value_axis_scaling(x, "valScaling", CX));
    }
    if let Some(x) = &v.title {
        n.push(super::cx::cx_axis_title(x, "title", CX));
    }
    if let Some(x) = &v.units {
        n.push(super::cx::cx_axis_units(x, "units", CX));
    }
    if let Some(x) = &v.major_gridlines {
        n.push(super::cx::cx_gridlines(x, "majorGridlines", CX));
    }
    if let Some(x) = &v.minor_gridlines {
        n.push(super::cx::cx_gridlines(x, "minorGridlines", CX));
    }
    if let Some(x) = &v.major_tick_marks {
        n.push(super::cx::cx_tick_marks(x, "majorTickMarks", CX));
    }
    if let Some(x) = &v.minor_tick_marks {
        n.push(super::cx::cx_tick_marks(x, "minorTickMarks", CX));
    }
    if let Some(x) = &v.tick_labels {
        n.push(super::cx::cx_tick_labels(x, "tickLabels", CX));
    }
    if let Some(x) = &v.num_fmt {
        n.push(super::cx::cx_number_format(x, "numFmt", CX));
    }
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(CX, "spPr", x));
    }
    if let Some(x) = &v.tx_pr {
        n.push(N::text_body(CX, "txPr", x));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::cx::cx_extension_list(x, "extLst", CX));
    }
    n
}

pub(crate) fn cx_parent_label_layout(v: &ParentLabelLayout, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn cx_region_label_layout(v: &RegionLabelLayout, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn cx_series_element_visibilities(v: &SeriesElementVisibilities, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("connectorLines", v.connector_lines.as_ref());
    n.attr("meanLine", v.mean_line.as_ref());
    n.attr("meanMarker", v.mean_marker.as_ref());
    n.attr("nonoutliers", v.nonoutliers.as_ref());
    n.attr("outliers", v.outliers.as_ref());
    n
}

pub(crate) fn cx_aggregation(_v: &Aggregation, name: &'static str, space: Space) -> N {
    let n = N::new(space, name, &[]);
    n
}

pub(crate) fn cx_binning(v: &Binning, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["binSize", "binCount"]);
    n.attr("intervalClosed", v.interval_closed.as_ref());
    n.attr("underflow", v.underflow.as_ref());
    n.attr("overflow", v.overflow.as_ref());
    if let Some(x) = &v.bin_size {
        n.push(N::text_element(CX, "binSize", x));
    }
    if let Some(x) = &v.bin_count {
        n.push(N::text_element(CX, "binCount", x));
    }
    n
}

pub(crate) fn cx_geo_location_query(v: &GeoLocationQuery, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("countryRegion", v.country_region.as_ref());
    n.attr("adminDistrict1", v.admin_district1.as_ref());
    n.attr("adminDistrict2", v.admin_district2.as_ref());
    n.attr("postalCode", v.postal_code.as_ref());
    n.attr("entityType", v.entity_type.as_ref());
    n
}

pub(crate) fn cx_address(v: &Address, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("address1", v.address1.as_ref());
    n.attr("countryRegion", v.country_region.as_ref());
    n.attr("adminDistrict1", v.admin_district1.as_ref());
    n.attr("adminDistrict2", v.admin_district2.as_ref());
    n.attr("postalCode", v.postal_code.as_ref());
    n.attr("locality", v.locality.as_ref());
    n.attr("isoCountryCode", v.iso_country_code.as_ref());
    n
}

pub(crate) fn cx_geo_location(v: &GeoLocation, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["address"]);
    n.attr("latitude", v.latitude.as_ref());
    n.attr("longitude", v.longitude.as_ref());
    n.attr("entityName", v.entity_name.as_ref());
    n.attr("entityType", v.entity_type.as_ref());
    if let Some(x) = &v.address {
        n.push(super::cx::cx_address(x, "address", CX));
    }
    n
}

pub(crate) fn cx_geo_locations(v: &GeoLocations, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["geoLocation"]);
    if let Some(x) = &v.geo_location {
        n.push(super::cx::cx_geo_location(x, "geoLocation", CX));
    }
    n
}

pub(crate) fn cx_geo_location_query_result(v: &GeoLocationQueryResult, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["geoLocationQuery", "geoLocations"]);
    if let Some(x) = &v.geo_location_query {
        n.push(super::cx::cx_geo_location_query(x, "geoLocationQuery", CX));
    }
    if let Some(x) = &v.geo_locations {
        n.push(super::cx::cx_geo_locations(x, "geoLocations", CX));
    }
    n
}

pub(crate) fn cx_geo_location_query_results(v: &GeoLocationQueryResults, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["geoLocationQueryResult"]);
    for x in &v.geo_location_query_result {
        n.push(super::cx::cx_geo_location_query_result(x, "geoLocationQueryResult", CX));
    }
    n
}

pub(crate) fn cx_geo_polygon(v: &GeoPolygon, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("polygonId", v.polygon_id.as_ref());
    n.attr("numPoints", v.num_points.as_ref());
    n.attr("pcaRings", v.pca_rings.as_ref());
    n
}

pub(crate) fn cx_geo_polygons(v: &GeoPolygons, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["geoPolygon"]);
    for x in &v.geo_polygon {
        n.push(super::cx::cx_geo_polygon(x, "geoPolygon", CX));
    }
    n
}

pub(crate) fn cx_copyrights(v: &Copyrights, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["copyright"]);
    for x in &v.copyright {
        n.push(N::text_element(CX, "copyright", x));
    }
    n
}

pub(crate) fn cx_geo_data(v: &GeoData, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["geoPolygons", "copyrights"]);
    n.attr("entityName", v.entity_name.as_ref());
    n.attr("entityId", v.entity_id.as_ref());
    n.attr("east", v.east.as_ref());
    n.attr("west", v.west.as_ref());
    n.attr("north", v.north.as_ref());
    n.attr("south", v.south.as_ref());
    if let Some(x) = &v.geo_polygons {
        n.push(super::cx::cx_geo_polygons(x, "geoPolygons", CX));
    }
    if let Some(x) = &v.copyrights {
        n.push(super::cx::cx_copyrights(x, "copyrights", CX));
    }
    n
}

pub(crate) fn cx_geo_data_entity_query(v: &GeoDataEntityQuery, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("entityType", v.entity_type.as_ref());
    n.attr("entityId", v.entity_id.as_ref());
    n
}

pub(crate) fn cx_geo_data_entity_query_result(v: &GeoDataEntityQueryResult, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["geoDataEntityQuery", "geoData"]);
    if let Some(x) = &v.geo_data_entity_query {
        n.push(super::cx::cx_geo_data_entity_query(x, "geoDataEntityQuery", CX));
    }
    if let Some(x) = &v.geo_data {
        n.push(super::cx::cx_geo_data(x, "geoData", CX));
    }
    n
}

pub(crate) fn cx_geo_data_entity_query_results(v: &GeoDataEntityQueryResults, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["geoDataEntityQueryResult"]);
    for x in &v.geo_data_entity_query_result {
        n.push(super::cx::cx_geo_data_entity_query_result(x, "geoDataEntityQueryResult", CX));
    }
    n
}

pub(crate) fn cx_geo_data_point_query(v: &GeoDataPointQuery, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("entityType", v.entity_type.as_ref());
    n.attr("latitude", v.latitude.as_ref());
    n.attr("longitude", v.longitude.as_ref());
    n
}

pub(crate) fn cx_geo_data_point_to_entity_query(v: &GeoDataPointToEntityQuery, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("entityType", v.entity_type.as_ref());
    n.attr("entityId", v.entity_id.as_ref());
    n
}

pub(crate) fn cx_geo_data_point_to_entity_query_result(v: &GeoDataPointToEntityQueryResult, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["geoDataPointQuery", "geoDataPointToEntityQuery"]);
    if let Some(x) = &v.geo_data_point_query {
        n.push(super::cx::cx_geo_data_point_query(x, "geoDataPointQuery", CX));
    }
    if let Some(x) = &v.geo_data_point_to_entity_query {
        n.push(super::cx::cx_geo_data_point_to_entity_query(x, "geoDataPointToEntityQuery", CX));
    }
    n
}

pub(crate) fn cx_geo_data_point_to_entity_query_results(v: &GeoDataPointToEntityQueryResults, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["geoDataPointToEntityQueryResult"]);
    for x in &v.geo_data_point_to_entity_query_result {
        n.push(super::cx::cx_geo_data_point_to_entity_query_result(x, "geoDataPointToEntityQueryResult", CX));
    }
    n
}

pub(crate) fn cx_geo_child_types(v: &GeoChildTypes, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["entityType"]);
    for x in &v.entity_type {
        n.push(N::text_element(CX, "entityType", x));
    }
    n
}

pub(crate) fn cx_geo_child_entities_query(v: &GeoChildEntitiesQuery, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["geoChildTypes"]);
    n.attr("entityId", v.entity_id.as_ref());
    if let Some(x) = &v.geo_child_types {
        n.push(super::cx::cx_geo_child_types(x, "geoChildTypes", CX));
    }
    n
}

pub(crate) fn cx_geo_hierarchy_entity(v: &GeoHierarchyEntity, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("entityName", v.entity_name.as_ref());
    n.attr("entityId", v.entity_id.as_ref());
    n.attr("entityType", v.entity_type.as_ref());
    n
}

pub(crate) fn cx_geo_child_entities(v: &GeoChildEntities, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["geoHierarchyEntity"]);
    for x in &v.geo_hierarchy_entity {
        n.push(super::cx::cx_geo_hierarchy_entity(x, "geoHierarchyEntity", CX));
    }
    n
}

pub(crate) fn cx_geo_child_entities_query_result(v: &GeoChildEntitiesQueryResult, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["geoChildEntitiesQuery", "geoChildEntities"]);
    if let Some(x) = &v.geo_child_entities_query {
        n.push(super::cx::cx_geo_child_entities_query(x, "geoChildEntitiesQuery", CX));
    }
    if let Some(x) = &v.geo_child_entities {
        n.push(super::cx::cx_geo_child_entities(x, "geoChildEntities", CX));
    }
    n
}

pub(crate) fn cx_geo_child_entities_query_results(v: &GeoChildEntitiesQueryResults, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["geoChildEntitiesQueryResult"]);
    for x in &v.geo_child_entities_query_result {
        n.push(super::cx::cx_geo_child_entities_query_result(x, "geoChildEntitiesQueryResult", CX));
    }
    n
}

pub(crate) fn cx_geo_parent_entities_query(v: &GeoParentEntitiesQuery, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("entityId", v.entity_id.as_ref());
    n
}

pub(crate) fn cx_geo_entity(v: &GeoEntity, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("entityName", v.entity_name.as_ref());
    n.attr("entityType", v.entity_type.as_ref());
    n
}

pub(crate) fn cx_geo_parent_entity(v: &GeoParentEntity, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("entityId", v.entity_id.as_ref());
    n
}

pub(crate) fn cx_geo_parent_entities_query_result(v: &GeoParentEntitiesQueryResult, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["geoParentEntitiesQuery", "geoEntity", "geoParentEntity"]);
    if let Some(x) = &v.geo_parent_entities_query {
        n.push(super::cx::cx_geo_parent_entities_query(x, "geoParentEntitiesQuery", CX));
    }
    if let Some(x) = &v.geo_entity {
        n.push(super::cx::cx_geo_entity(x, "geoEntity", CX));
    }
    if let Some(x) = &v.geo_parent_entity {
        n.push(super::cx::cx_geo_parent_entity(x, "geoParentEntity", CX));
    }
    n
}

pub(crate) fn cx_geo_parent_entities_query_results(v: &GeoParentEntitiesQueryResults, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["geoParentEntitiesQueryResult"]);
    for x in &v.geo_parent_entities_query_result {
        n.push(super::cx::cx_geo_parent_entities_query_result(x, "geoParentEntitiesQueryResult", CX));
    }
    n
}

pub(crate) fn cx_clear(v: &Clear, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["geoLocationQueryResults", "geoDataEntityQueryResults", "geoDataPointToEntityQueryResults", "geoChildEntitiesQueryResults", "geoParentEntitiesQueryResults"]);
    if let Some(x) = &v.geo_location_query_results {
        n.push(super::cx::cx_geo_location_query_results(x, "geoLocationQueryResults", CX));
    }
    if let Some(x) = &v.geo_data_entity_query_results {
        n.push(super::cx::cx_geo_data_entity_query_results(x, "geoDataEntityQueryResults", CX));
    }
    if let Some(x) = &v.geo_data_point_to_entity_query_results {
        n.push(super::cx::cx_geo_data_point_to_entity_query_results(x, "geoDataPointToEntityQueryResults", CX));
    }
    if let Some(x) = &v.geo_child_entities_query_results {
        n.push(super::cx::cx_geo_child_entities_query_results(x, "geoChildEntitiesQueryResults", CX));
    }
    if let Some(x) = &v.geo_parent_entities_query_results {
        n.push(super::cx::cx_geo_parent_entities_query_results(x, "geoParentEntitiesQueryResults", CX));
    }
    n
}

pub(crate) fn cx_geo_cache(v: &GeoCache, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["binary", "clear"]);
    n.attr("provider", v.provider.as_ref());
    for x in &v.choice {
        n.push(match x {
            GeoCacheChoice::Binary(x) => N::text_element(CX, "binary", x),
            GeoCacheChoice::Clear(x) => super::cx::cx_clear(x, "clear", CX),
        });
    }
    n
}

pub(crate) fn cx_geography(v: &Geography, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["geoCache"]);
    n.attr("projectionType", v.projection_type.as_ref());
    n.attr("viewedRegionType", v.viewed_region_type.as_ref());
    n.attr("cultureLanguage", v.culture_language.as_ref());
    n.attr("cultureRegion", v.culture_region.as_ref());
    n.attr("attribution", v.attribution.as_ref());
    if let Some(x) = &v.geo_cache {
        n.push(super::cx::cx_geo_cache(x, "geoCache", CX));
    }
    n
}

pub(crate) fn cx_statistics(v: &Statistics, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("quartileMethod", v.quartile_method.as_ref());
    n
}

pub(crate) fn cx_subtotal_index(v: &SubtotalIndex, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn cx_subtotals(v: &Subtotals, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["idx"]);
    for x in &v.idx {
        n.push(super::cx::cx_subtotal_index(x, "idx", CX));
    }
    n
}

pub(crate) fn cx_series_layout_properties(v: &SeriesLayoutProperties, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["parentLabelLayout", "regionLabelLayout", "visibility", "aggregation", "binning", "geography", "statistics", "subtotals", "extLst"]);
    if let Some(x) = &v.parent_label_layout {
        n.push(super::cx::cx_parent_label_layout(x, "parentLabelLayout", CX));
    }
    if let Some(x) = &v.region_label_layout {
        n.push(super::cx::cx_region_label_layout(x, "regionLabelLayout", CX));
    }
    if let Some(x) = &v.visibility {
        n.push(super::cx::cx_series_element_visibilities(x, "visibility", CX));
    }
    if let Some(x) = &v.aggregation {
        n.push(super::cx::cx_aggregation(x, "aggregation", CX));
    }
    if let Some(x) = &v.binning {
        n.push(super::cx::cx_binning(x, "binning", CX));
    }
    if let Some(x) = &v.geography {
        n.push(super::cx::cx_geography(x, "geography", CX));
    }
    if let Some(x) = &v.statistics {
        n.push(super::cx::cx_statistics(x, "statistics", CX));
    }
    if let Some(x) = &v.subtotals {
        n.push(super::cx::cx_subtotals(x, "subtotals", CX));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::cx::cx_extension_list(x, "extLst", CX));
    }
    n
}

pub(crate) fn cx_data_point(v: &DataPoint, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["spPr", "extLst"]);
    n.attr("idx", v.idx.as_ref());
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(CX, "spPr", x));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::cx::cx_extension_list(x, "extLst", CX));
    }
    n
}

pub(crate) fn cx_extreme_value_color_position(_v: &ExtremeValueColorPosition, name: &'static str, space: Space) -> N {
    let n = N::new(space, name, &[]);
    n
}

pub(crate) fn cx_number_color_position(v: &NumberColorPosition, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn cx_percentage_color_position(v: &PercentageColorPosition, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn cx_value_color_end_position(v: &ValueColorEndPosition, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["extremeValue", "number", "percent"]);
    if let Some(x) = &v.extreme_value {
        n.push(super::cx::cx_extreme_value_color_position(x, "extremeValue", CX));
    }
    if let Some(x) = &v.number {
        n.push(super::cx::cx_number_color_position(x, "number", CX));
    }
    if let Some(x) = &v.percent {
        n.push(super::cx::cx_percentage_color_position(x, "percent", CX));
    }
    n
}

pub(crate) fn cx_value_color_middle_position(v: &ValueColorMiddlePosition, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["number", "percent"]);
    if let Some(x) = &v.number {
        n.push(super::cx::cx_number_color_position(x, "number", CX));
    }
    if let Some(x) = &v.percent {
        n.push(super::cx::cx_percentage_color_position(x, "percent", CX));
    }
    n
}

pub(crate) fn cx_value_color_positions(v: &ValueColorPositions, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["min", "mid", "max"]);
    n.attr("count", v.count.as_ref());
    if let Some(x) = &v.min {
        n.push(super::cx::cx_value_color_end_position(x, "min", CX));
    }
    if let Some(x) = &v.mid {
        n.push(super::cx::cx_value_color_middle_position(x, "mid", CX));
    }
    if let Some(x) = &v.max {
        n.push(super::cx::cx_value_color_end_position(x, "max", CX));
    }
    n
}

pub(crate) fn cx_data_label_visibilities(v: &DataLabelVisibilities, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("seriesName", v.series_name.as_ref());
    n.attr("categoryName", v.category_name.as_ref());
    n.attr("value", v.value.as_ref());
    n
}

pub(crate) fn cx_data_label(v: &DataLabel, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["numFmt", "spPr", "txPr", "visibility", "separator", "extLst"]);
    n.attr("idx", v.idx.as_ref());
    n.attr("pos", v.pos.as_ref());
    if let Some(x) = &v.num_fmt {
        n.push(super::cx::cx_number_format(x, "numFmt", CX));
    }
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(CX, "spPr", x));
    }
    if let Some(x) = &v.tx_pr {
        n.push(N::text_body(CX, "txPr", x));
    }
    if let Some(x) = &v.visibility {
        n.push(super::cx::cx_data_label_visibilities(x, "visibility", CX));
    }
    if let Some(x) = &v.separator {
        n.push(N::text_element(CX, "separator", x));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::cx::cx_extension_list(x, "extLst", CX));
    }
    n
}

pub(crate) fn cx_data_label_hidden(v: &DataLabelHidden, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("idx", v.idx.as_ref());
    n
}

pub(crate) fn cx_data_labels(v: &DataLabels, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["numFmt", "spPr", "txPr", "visibility", "separator", "dataLabel", "dataLabelHidden", "extLst"]);
    n.attr("pos", v.pos.as_ref());
    if let Some(x) = &v.num_fmt {
        n.push(super::cx::cx_number_format(x, "numFmt", CX));
    }
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(CX, "spPr", x));
    }
    if let Some(x) = &v.tx_pr {
        n.push(N::text_body(CX, "txPr", x));
    }
    if let Some(x) = &v.visibility {
        n.push(super::cx::cx_data_label_visibilities(x, "visibility", CX));
    }
    if let Some(x) = &v.separator {
        n.push(N::text_element(CX, "separator", x));
    }
    for x in &v.data_label {
        n.push(super::cx::cx_data_label(x, "dataLabel", CX));
    }
    for x in &v.data_label_hidden {
        n.push(super::cx::cx_data_label_hidden(x, "dataLabelHidden", CX));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::cx::cx_extension_list(x, "extLst", CX));
    }
    n
}

pub(crate) fn cx_series(v: &Series, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["tx", "spPr", "valueColors", "valueColorPositions", "dataPt", "dataLabels", "dataId", "layoutPr", "axisId", "extLst"]);
    n.attr("layoutId", v.layout_id.as_ref());
    n.attr("hidden", v.hidden.as_ref());
    n.attr("ownerIdx", v.owner_idx.as_ref());
    n.attr("uniqueId", v.unique_id.as_ref());
    n.attr("formatIdx", v.format_idx.as_ref());
    if let Some(x) = &v.tx {
        n.push(super::cx::cx_text(x, "tx", CX));
    }
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(CX, "spPr", x));
    }
    if let Some(x) = &v.value_colors {
        n.push(super::cx::cx_value_colors(x, "valueColors", CX));
    }
    if let Some(x) = &v.value_color_positions {
        n.push(super::cx::cx_value_color_positions(x, "valueColorPositions", CX));
    }
    for x in &v.data_pt {
        n.push(super::cx::cx_data_point(x, "dataPt", CX));
    }
    if let Some(x) = &v.data_labels {
        n.push(super::cx::cx_data_labels(x, "dataLabels", CX));
    }
    if let Some(x) = &v.data_id {
        n.push(super::cx::cx_data_id(x, "dataId", CX));
    }
    if let Some(x) = &v.layout_pr {
        n.push(super::cx::cx_series_layout_properties(x, "layoutPr", CX));
    }
    for x in &v.axis_id {
        n.push(N::text_element(CX, "axisId", x));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::cx::cx_extension_list(x, "extLst", CX));
    }
    n
}

pub(crate) fn cx_legend(v: &Legend, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["spPr", "txPr", "offset", "extLst"]);
    n.attr("pos", v.pos.as_ref());
    n.attr("align", v.align.as_ref());
    n.attr("overlay", v.overlay.as_ref());
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(CX, "spPr", x));
    }
    if let Some(x) = &v.tx_pr {
        n.push(N::text_body(CX, "txPr", x));
    }
    if let Some(x) = &v.offset {
        n.push(super::cx::cx_offset(x, "offset", CX));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::cx::cx_extension_list(x, "extLst", CX));
    }
    n
}

pub(crate) fn cx_plot_surface(v: &PlotSurface, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["spPr", "extLst"]);
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(CX, "spPr", x));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::cx::cx_extension_list(x, "extLst", CX));
    }
    n
}

pub(crate) fn cx_plot_area_region(v: &PlotAreaRegion, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["plotSurface", "series", "extLst"]);
    if let Some(x) = &v.plot_surface {
        n.push(super::cx::cx_plot_surface(x, "plotSurface", CX));
    }
    for x in &v.series {
        n.push(super::cx::cx_series(x, "series", CX));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::cx::cx_extension_list(x, "extLst", CX));
    }
    n
}

pub(crate) fn cx_plot_area(v: &PlotArea, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["plotAreaRegion", "axis", "spPr", "extLst"]);
    if let Some(x) = &v.plot_area_region {
        n.push(super::cx::cx_plot_area_region(x, "plotAreaRegion", CX));
    }
    for x in &v.axis {
        n.push(super::cx::cx_axis(x, "axis", CX));
    }
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(CX, "spPr", x));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::cx::cx_extension_list(x, "extLst", CX));
    }
    n
}

pub(crate) fn cx_chart(v: &Chart, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["title", "plotArea", "legend", "extLst"]);
    if let Some(x) = &v.title {
        n.push(super::cx::cx_chart_title(x, "title", CX));
    }
    if let Some(x) = &v.plot_area {
        n.push(super::cx::cx_plot_area(x, "plotArea", CX));
    }
    if let Some(x) = &v.legend {
        n.push(super::cx::cx_legend(x, "legend", CX));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::cx::cx_extension_list(x, "extLst", CX));
    }
    n
}

pub(crate) fn cx_binding(v: &Binding, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("name", v.name.as_ref());
    n.attr("id", v.id.as_ref());
    n.attr("type", v.type_.as_ref());
    n
}

pub(crate) fn cx_bindings(v: &Bindings, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["binding", "extLst"]);
    for x in &v.binding {
        n.push(super::cx::cx_binding(x, "binding", CX));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::cx::cx_extension_list(x, "extLst", CX));
    }
    n
}

pub(crate) fn cx_artifact(v: &Artifact, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("source", v.source.as_ref());
    n.attr("name", v.name.as_ref());
    n.attr("type", v.type_.as_ref());
    n.set_text(v.value.as_ref());
    n
}

pub(crate) fn cx_artifacts(v: &Artifacts, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["artifact", "extLst"]);
    for x in &v.artifact {
        n.push(super::cx::cx_artifact(x, "artifact", CX));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::cx::cx_extension_list(x, "extLst", CX));
    }
    n
}

pub(crate) fn cx_dashboard(v: &Dashboard, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["bindings", "artifacts", "extLst"]);
    n.attr("entrypoint", v.entrypoint.as_ref());
    if let Some(x) = &v.bindings {
        n.push(super::cx::cx_bindings(x, "bindings", CX));
    }
    if let Some(x) = &v.artifacts {
        n.push(super::cx::cx_artifacts(x, "artifacts", CX));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::cx::cx_extension_list(x, "extLst", CX));
    }
    n
}

pub(crate) fn cx_format_override(v: &FormatOverride, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["spPr", "extLst"]);
    n.attr("idx", v.idx.as_ref());
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(CX, "spPr", x));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::cx::cx_extension_list(x, "extLst", CX));
    }
    n
}

pub(crate) fn cx_format_overrides(v: &FormatOverrides, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["fmtOvr"]);
    for x in &v.fmt_ovr {
        n.push(super::cx::cx_format_override(x, "fmtOvr", CX));
    }
    n
}

pub(crate) fn cx_header_footer(v: &HeaderFooter, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["oddHeader", "oddFooter", "evenHeader", "evenFooter", "firstHeader", "firstFooter"]);
    n.attr("alignWithMargins", v.align_with_margins.as_ref());
    n.attr("differentOddEven", v.different_odd_even.as_ref());
    n.attr("differentFirst", v.different_first.as_ref());
    if let Some(x) = &v.odd_header {
        n.push(N::text_element(CX, "oddHeader", x));
    }
    if let Some(x) = &v.odd_footer {
        n.push(N::text_element(CX, "oddFooter", x));
    }
    if let Some(x) = &v.even_header {
        n.push(N::text_element(CX, "evenHeader", x));
    }
    if let Some(x) = &v.even_footer {
        n.push(N::text_element(CX, "evenFooter", x));
    }
    if let Some(x) = &v.first_header {
        n.push(N::text_element(CX, "firstHeader", x));
    }
    if let Some(x) = &v.first_footer {
        n.push(N::text_element(CX, "firstFooter", x));
    }
    n
}

pub(crate) fn cx_page_margins(v: &PageMargins, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("l", v.l.as_ref());
    n.attr("r", v.r.as_ref());
    n.attr("t", v.t.as_ref());
    n.attr("b", v.b.as_ref());
    n.attr("header", v.header.as_ref());
    n.attr("footer", v.footer.as_ref());
    n
}

pub(crate) fn cx_page_setup(v: &PageSetup, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("paperSize", v.paper_size.as_ref());
    n.attr("firstPageNumber", v.first_page_number.as_ref());
    n.attr("orientation", v.orientation.as_ref());
    n.attr("blackAndWhite", v.black_and_white.as_ref());
    n.attr("draft", v.draft.as_ref());
    n.attr("useFirstPageNumber", v.use_first_page_number.as_ref());
    n.attr("horizontalDpi", v.horizontal_dpi.as_ref());
    n.attr("verticalDpi", v.vertical_dpi.as_ref());
    n.attr("copies", v.copies.as_ref());
    n
}

pub(crate) fn cx_print_settings(v: &PrintSettings, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["headerFooter", "pageMargins", "pageSetup"]);
    if let Some(x) = &v.header_footer {
        n.push(super::cx::cx_header_footer(x, "headerFooter", CX));
    }
    if let Some(x) = &v.page_margins {
        n.push(super::cx::cx_page_margins(x, "pageMargins", CX));
    }
    if let Some(x) = &v.page_setup {
        n.push(super::cx::cx_page_setup(x, "pageSetup", CX));
    }
    n
}

pub(crate) fn cx_chart_space(v: &ChartSpace, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["chartData", "chart", "dashboard", "spPr", "txPr", "clrMapOvr", "fmtOvrs", "printSettings", "extLst"]);
    n.attr("version", v.version.as_ref());
    n.attr("featureList", v.feature_list.as_ref());
    n.attr("fallbackImg", v.fallback_img.as_ref());
    if let Some(x) = &v.chart_data {
        n.push(super::cx::cx_chart_data(x, "chartData", CX));
    }
    if let Some(x) = &v.chart {
        n.push(super::cx::cx_chart(x, "chart", CX));
    }
    if let Some(x) = &v.dashboard {
        n.push(super::cx::cx_dashboard(x, "dashboard", CX));
    }
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(CX, "spPr", x));
    }
    if let Some(x) = &v.tx_pr {
        n.push(N::text_body(CX, "txPr", x));
    }
    if let Some(x) = &v.clr_map_ovr {
        n.push(N::retained(x));
    }
    if let Some(x) = &v.fmt_ovrs {
        n.push(super::cx::cx_format_overrides(x, "fmtOvrs", CX));
    }
    if let Some(x) = &v.print_settings {
        n.push(super::cx::cx_print_settings(x, "printSettings", CX));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::cx::cx_extension_list(x, "extLst", CX));
    }
    n
}
