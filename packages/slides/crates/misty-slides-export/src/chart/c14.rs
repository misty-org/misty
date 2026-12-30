// Generated once from ms-odrawxml-10.xsd by a tool that is not in this repository. Edit by hand, with care.
//! What this namespace's values say the tree should hold.

#[allow(unused_imports)] // Each namespace uses its own few of these.
use misty_slides_model::chart::c14::*;
#[allow(unused_imports)]
use misty_slides_model::chart::{c, c14, c15, c16, c16r3, cdr, cdr14, cs, cx};

#[allow(unused_imports)]
use super::{C, C14, C15, C16, C16AC, C16R2, C16R3, CDR, CDR14, CS, CX, N, Space, dml};

pub(crate) fn c14_boolean_false(v: &BooleanFalse, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c14_invert_solid_fill_fmt(v: &InvertSolidFillFmt, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["spPr"]);
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(C14, "spPr", x));
    }
    n
}

pub(crate) fn c14_pivot_options(v: &PivotOptions, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["dropZoneFilter", "dropZoneCategories", "dropZoneData", "dropZoneSeries", "dropZonesVisible"]);
    if let Some(x) = &v.drop_zone_filter {
        n.push(super::c14::c14_boolean_false(x, "dropZoneFilter", C14));
    }
    if let Some(x) = &v.drop_zone_categories {
        n.push(super::c14::c14_boolean_false(x, "dropZoneCategories", C14));
    }
    if let Some(x) = &v.drop_zone_data {
        n.push(super::c14::c14_boolean_false(x, "dropZoneData", C14));
    }
    if let Some(x) = &v.drop_zone_series {
        n.push(super::c14::c14_boolean_false(x, "dropZoneSeries", C14));
    }
    if let Some(x) = &v.drop_zones_visible {
        n.push(super::c14::c14_boolean_false(x, "dropZonesVisible", C14));
    }
    n
}

pub(crate) fn c14_style(v: &Style, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}
