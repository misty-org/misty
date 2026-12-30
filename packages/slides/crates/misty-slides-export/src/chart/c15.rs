// Generated once from ms-odrawxml-13.xsd by a tool that is not in this repository. Edit by hand, with care.
//! What this namespace's values say the tree should hold.

#[allow(unused_imports)] // Each namespace uses its own few of these.
use misty_slides_model::chart::c15::*;
#[allow(unused_imports)]
use misty_slides_model::chart::{c, c14, c15, c16, c16r3, cdr, cdr14, cs, cx};

#[allow(unused_imports)]
use super::{C, C14, C15, C16, C16AC, C16R2, C16R3, CDR, CDR14, CS, CX, N, Space, dml};

pub(crate) fn c15_full_ref(v: &FullRef, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["sqref"]);
    if let Some(x) = &v.sqref {
        n.push(N::text_element(C15, "sqref", x));
    }
    n
}

pub(crate) fn c15_level_ref(v: &LevelRef, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["sqref"]);
    if let Some(x) = &v.sqref {
        n.push(N::text_element(C15, "sqref", x));
    }
    n
}

pub(crate) fn c15_formula_ref(v: &FormulaRef, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["sqref"]);
    if let Some(x) = &v.sqref {
        n.push(N::text_element(C15, "sqref", x));
    }
    n
}

pub(crate) fn c15_filtered_series_title(v: &FilteredSeriesTitle, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["tx"]);
    if let Some(x) = &v.tx {
        n.push(super::c::c_ser_tx(x, "tx", C15));
    }
    n
}

pub(crate) fn c15_filtered_category_title(v: &FilteredCategoryTitle, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["cat"]);
    if let Some(x) = &v.cat {
        n.push(super::c::c_ax_data_source(x, "cat", C15));
    }
    n
}

pub(crate) fn c15_filtered_bar_ser(v: &FilteredBarSer, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["ser"]);
    if let Some(x) = &v.ser {
        n.push(super::c::c_bar_ser(x, "ser", C15));
    }
    n
}

pub(crate) fn c15_filtered_line_ser(v: &FilteredLineSer, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["ser"]);
    if let Some(x) = &v.ser {
        n.push(super::c::c_line_ser(x, "ser", C15));
    }
    n
}

pub(crate) fn c15_filtered_scatter_ser(v: &FilteredScatterSer, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["ser"]);
    if let Some(x) = &v.ser {
        n.push(super::c::c_scatter_ser(x, "ser", C15));
    }
    n
}

pub(crate) fn c15_filtered_area_ser(v: &FilteredAreaSer, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["ser"]);
    if let Some(x) = &v.ser {
        n.push(super::c::c_area_ser(x, "ser", C15));
    }
    n
}

pub(crate) fn c15_filtered_pie_ser(v: &FilteredPieSer, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["ser"]);
    if let Some(x) = &v.ser {
        n.push(super::c::c_pie_ser(x, "ser", C15));
    }
    n
}

pub(crate) fn c15_filtered_bubble_ser(v: &FilteredBubbleSer, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["ser"]);
    if let Some(x) = &v.ser {
        n.push(super::c::c_bubble_ser(x, "ser", C15));
    }
    n
}

pub(crate) fn c15_filtered_radar_ser(v: &FilteredRadarSer, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["ser"]);
    if let Some(x) = &v.ser {
        n.push(super::c::c_radar_ser(x, "ser", C15));
    }
    n
}

pub(crate) fn c15_filtered_surface_ser(v: &FilteredSurfaceSer, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["ser"]);
    if let Some(x) = &v.ser {
        n.push(super::c::c_surface_ser(x, "ser", C15));
    }
    n
}

pub(crate) fn c15_series_data_labels_range(v: &SeriesDataLabelsRange, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["f", "dlblRangeCache"]);
    if let Some(x) = &v.f {
        n.push(N::text_element(C15, "f", x));
    }
    if let Some(x) = &v.dlbl_range_cache {
        n.push(super::c::c_str_data(x, "dlblRangeCache", C15));
    }
    n
}

pub(crate) fn c15_category_filter_exception(v: &CategoryFilterException, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["sqref", "spPr", "explosion", "invertIfNegative", "bubble3D", "marker", "dLbl"]);
    if let Some(x) = &v.sqref {
        n.push(N::text_element(C15, "sqref", x));
    }
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(C15, "spPr", x));
    }
    if let Some(x) = &v.explosion {
        n.push(super::c::c_unsigned_int(x, "explosion", C15));
    }
    if let Some(x) = &v.invert_if_negative {
        n.push(super::c::c_boolean(x, "invertIfNegative", C15));
    }
    if let Some(x) = &v.bubble3_d {
        n.push(super::c::c_boolean(x, "bubble3D", C15));
    }
    if let Some(x) = &v.marker {
        n.push(super::c::c_marker(x, "marker", C15));
    }
    if let Some(x) = &v.d_lbl {
        n.push(super::c::c_d_lbl(x, "dLbl", C15));
    }
    n
}

pub(crate) fn c15_category_filter_exceptions(v: &CategoryFilterExceptions, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["categoryFilterException"]);
    for x in &v.category_filter_exception {
        n.push(super::c15::c15_category_filter_exception(x, "categoryFilterException", C15));
    }
    n
}

pub(crate) fn c15_data_label_field_table_entry(v: &DataLabelFieldTableEntry, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["txfldGUID", "f", "dlblFieldTableCache"]);
    if let Some(x) = &v.txfld_guid {
        n.push(N::text_element(C15, "txfldGUID", x));
    }
    if let Some(x) = &v.f {
        n.push(N::text_element(C15, "f", x));
    }
    if let Some(x) = &v.dlbl_field_table_cache {
        n.push(super::c::c_str_data(x, "dlblFieldTableCache", C15));
    }
    n
}

pub(crate) fn c15_data_label_field_table(v: &DataLabelFieldTable, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["dlblFTEntry"]);
    for x in &v.dlbl_ft_entry {
        n.push(super::c15::c15_data_label_field_table_entry(x, "dlblFTEntry", C15));
    }
    n
}
