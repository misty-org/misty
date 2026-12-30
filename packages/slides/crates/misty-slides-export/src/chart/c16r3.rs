// Generated once from ms-odrawxml-31.xsd by a tool that is not in this repository. Edit by hand, with care.
//! What this namespace's values say the tree should hold.

#[allow(unused_imports)] // Each namespace uses its own few of these.
use misty_slides_model::chart::c16r3::*;
#[allow(unused_imports)]
use misty_slides_model::chart::{c, c14, c15, c16, c16r3, cdr, cdr14, cs, cx};

#[allow(unused_imports)]
use super::{C, C14, C15, C16, C16AC, C16R2, C16R3, CDR, CDR14, CS, CX, N, Space, dml};

pub(crate) fn c16r3_boolean_false(v: &BooleanFalse, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.qualified_attr(C16R3, "val", v.val.as_ref());
    n
}

pub(crate) fn c16r3_data_display_options16(v: &DataDisplayOptions16, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["dispNaAsBlank"]);
    if let Some(x) = &v.disp_na_as_blank {
        n.push(super::c16r3::c16r3_boolean_false(x, "dispNaAsBlank", C16R3));
    }
    n
}
