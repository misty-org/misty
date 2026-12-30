// Generated once from ms-odrawxml-20.xsd by a tool that is not in this repository. Edit by hand, with care.
//! What this namespace's values say the tree should hold.

#[allow(unused_imports)] // Each namespace uses its own few of these.
use misty_slides_model::chart::c16::*;
#[allow(unused_imports)]
use misty_slides_model::chart::{c, c14, c15, c16, c16r3, cdr, cdr14, cs, cx};

#[allow(unused_imports)]
use super::{C, C14, C15, C16, C16AC, C16R2, C16R3, CDR, CDR14, CS, CX, N, Space, dml};

pub(crate) fn c16_chart_unique_id(v: &ChartUniqueID, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c16_chart_data_point_unique_id_map_entry(v: &ChartDataPointUniqueIDMapEntry, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["ptidx", "uniqueID"]);
    if let Some(x) = &v.ptidx {
        n.push(N::text_element(C16, "ptidx", x));
    }
    if let Some(x) = &v.unique_id {
        n.push(super::c16::c16_chart_unique_id(x, "uniqueID", C16));
    }
    n
}

pub(crate) fn c16_chart_data_point_unique_id_map(v: &ChartDataPointUniqueIDMap, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["ptentry"]);
    for x in &v.ptentry {
        n.push(super::c16::c16_chart_data_point_unique_id_map_entry(x, "ptentry", C16));
    }
    n
}

pub(crate) fn c16_boolean_false(v: &BooleanFalse, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c16_category_filter_exception(v: &CategoryFilterException, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["uniqueId", "spPr", "explosion", "invertIfNegative", "bubble3D", "marker", "dLbl"]);
    if let Some(x) = &v.unique_id {
        n.push(super::c16::c16_chart_unique_id(x, "uniqueId", C16));
    }
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(C16, "spPr", x));
    }
    if let Some(x) = &v.explosion {
        n.push(super::c::c_unsigned_int(x, "explosion", C16));
    }
    if let Some(x) = &v.invert_if_negative {
        n.push(super::c::c_boolean(x, "invertIfNegative", C16));
    }
    if let Some(x) = &v.bubble3_d {
        n.push(super::c::c_boolean(x, "bubble3D", C16));
    }
    if let Some(x) = &v.marker {
        n.push(super::c::c_marker(x, "marker", C16));
    }
    if let Some(x) = &v.d_lbl {
        n.push(super::c::c_d_lbl(x, "dLbl", C16));
    }
    n
}

pub(crate) fn c16_category_filter_exceptions(v: &CategoryFilterExceptions, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["categoryFilterException"]);
    for x in &v.category_filter_exception {
        n.push(super::c16::c16_category_filter_exception(x, "categoryFilterException", C16));
    }
    n
}

pub(crate) fn c16_pivot_options16(v: &PivotOptions16, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["showExpandCollapseFieldButtons"]);
    if let Some(x) = &v.show_expand_collapse_field_buttons {
        n.push(super::c16::c16_boolean_false(x, "showExpandCollapseFieldButtons", C16));
    }
    n
}
