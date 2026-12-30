// Generated once from ms-odrawxml-08.xsd by a tool that is not in this repository. Edit by hand, with care.
//! What this namespace's values say the tree should hold.

#[allow(unused_imports)] // Each namespace uses its own few of these.
use misty_slides_model::chart::cdr14::*;
#[allow(unused_imports)]
use misty_slides_model::chart::{c, c14, c15, c16, c16r3, cdr, cdr14, cs, cx};

#[allow(unused_imports)]
use super::{C, C14, C15, C16, C16AC, C16R2, C16R3, CDR, CDR14, CS, CX, N, Space, dml};

pub(crate) fn cdr14_application_non_visual_drawing_props(v: &ApplicationNonVisualDrawingProps, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("macro", v.macro_.as_ref());
    n.attr("fPublished", v.f_published.as_ref());
    n
}

pub(crate) fn cdr14_content_part_non_visual(v: &ContentPartNonVisual, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["cNvPr", "cNvContentPartPr"]);
    if let Some(x) = &v.c_nv_pr {
        n.push(N::retained(x));
    }
    if let Some(x) = &v.c_nv_content_part_pr {
        n.push(N::retained(x));
    }
    n
}

pub(crate) fn cdr14_content_part(v: &ContentPart, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["nvContentPartPr", "nvPr", "xfrm", "extLst"]);
    n.rel_attr("id", v.id.as_ref());
    n.attr("bwMode", v.bw_mode.as_ref());
    if let Some(x) = &v.nv_content_part_pr {
        n.push(super::cdr14::cdr14_content_part_non_visual(x, "nvContentPartPr", CDR14));
    }
    if let Some(x) = &v.nv_pr {
        n.push(super::cdr14::cdr14_application_non_visual_drawing_props(x, "nvPr", CDR14));
    }
    if let Some(x) = &v.xfrm {
        n.push(N::retained(x));
    }
    if let Some(x) = &v.ext_lst {
        n.push(N::retained(x));
    }
    n
}
