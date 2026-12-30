// Generated once from dml-chartDrawing.xsd by a tool that is not in this repository. Edit by hand, with care.
//! What this namespace's values say the tree should hold.

#[allow(unused_imports)] // Each namespace uses its own few of these.
use misty_slides_model::chart::cdr::*;
#[allow(unused_imports)]
use misty_slides_model::chart::{c, c14, c15, c16, c16r3, cdr, cdr14, cs, cx};

#[allow(unused_imports)]
use super::{C, C14, C15, C16, C16AC, C16R2, C16R3, CDR, CDR14, CS, CX, N, Space, dml};

pub(crate) fn cdr_shape_non_visual(v: &ShapeNonVisual, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["cNvPr", "cNvSpPr"]);
    if let Some(x) = &v.c_nv_pr {
        n.push(N::retained(x));
    }
    if let Some(x) = &v.c_nv_sp_pr {
        n.push(N::retained(x));
    }
    n
}

pub(crate) fn cdr_shape(v: &Shape, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["nvSpPr", "spPr", "style", "txBody"]);
    n.attr("macro", v.macro_.as_ref());
    n.attr("textlink", v.textlink.as_ref());
    n.attr("fLocksText", v.f_locks_text.as_ref());
    n.attr("fPublished", v.f_published.as_ref());
    if let Some(x) = &v.nv_sp_pr {
        n.push(super::cdr::cdr_shape_non_visual(x, "nvSpPr", CDR));
    }
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(CDR, "spPr", x));
    }
    if let Some(x) = &v.style {
        n.push(N::retained(x));
    }
    if let Some(x) = &v.tx_body {
        n.push(N::text_body(CDR, "txBody", x));
    }
    n
}

pub(crate) fn cdr_connector_non_visual(v: &ConnectorNonVisual, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["cNvPr", "cNvCxnSpPr"]);
    if let Some(x) = &v.c_nv_pr {
        n.push(N::retained(x));
    }
    if let Some(x) = &v.c_nv_cxn_sp_pr {
        n.push(N::retained(x));
    }
    n
}

pub(crate) fn cdr_connector(v: &Connector, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["nvCxnSpPr", "spPr", "style"]);
    n.attr("macro", v.macro_.as_ref());
    n.attr("fPublished", v.f_published.as_ref());
    if let Some(x) = &v.nv_cxn_sp_pr {
        n.push(super::cdr::cdr_connector_non_visual(x, "nvCxnSpPr", CDR));
    }
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(CDR, "spPr", x));
    }
    if let Some(x) = &v.style {
        n.push(N::retained(x));
    }
    n
}

pub(crate) fn cdr_picture_non_visual(v: &PictureNonVisual, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["cNvPr", "cNvPicPr"]);
    if let Some(x) = &v.c_nv_pr {
        n.push(N::retained(x));
    }
    if let Some(x) = &v.c_nv_pic_pr {
        n.push(N::retained(x));
    }
    n
}

pub(crate) fn cdr_picture(v: &Picture, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["nvPicPr", "blipFill", "spPr", "style"]);
    n.attr("macro", v.macro_.as_ref());
    n.attr("fPublished", v.f_published.as_ref());
    if let Some(x) = &v.nv_pic_pr {
        n.push(super::cdr::cdr_picture_non_visual(x, "nvPicPr", CDR));
    }
    if let Some(x) = &v.blip_fill {
        n.push(N::retained(x));
    }
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(CDR, "spPr", x));
    }
    if let Some(x) = &v.style {
        n.push(N::retained(x));
    }
    n
}

pub(crate) fn cdr_graphic_frame_non_visual(v: &GraphicFrameNonVisual, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["cNvPr", "cNvGraphicFramePr"]);
    if let Some(x) = &v.c_nv_pr {
        n.push(N::retained(x));
    }
    if let Some(x) = &v.c_nv_graphic_frame_pr {
        n.push(N::retained(x));
    }
    n
}

pub(crate) fn cdr_graphic_frame(v: &GraphicFrame, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["nvGraphicFramePr", "xfrm", "graphic"]);
    n.attr("macro", v.macro_.as_ref());
    n.attr("fPublished", v.f_published.as_ref());
    if let Some(x) = &v.nv_graphic_frame_pr {
        n.push(super::cdr::cdr_graphic_frame_non_visual(x, "nvGraphicFramePr", CDR));
    }
    if let Some(x) = &v.xfrm {
        n.push(N::retained(x));
    }
    if let Some(x) = &v.graphic {
        n.push(N::retained(x));
    }
    n
}

pub(crate) fn cdr_group_shape_non_visual(v: &GroupShapeNonVisual, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["cNvPr", "cNvGrpSpPr"]);
    if let Some(x) = &v.c_nv_pr {
        n.push(N::retained(x));
    }
    if let Some(x) = &v.c_nv_grp_sp_pr {
        n.push(N::retained(x));
    }
    n
}

pub(crate) fn cdr_group_shape(v: &GroupShape, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["nvGrpSpPr", "grpSpPr", "sp", "grpSp", "graphicFrame", "cxnSp", "pic"]);
    if let Some(x) = &v.nv_grp_sp_pr {
        n.push(super::cdr::cdr_group_shape_non_visual(x, "nvGrpSpPr", CDR));
    }
    if let Some(x) = &v.grp_sp_pr {
        n.push(N::retained(x));
    }
    for x in &v.choice {
        n.push(match x {
            GroupShapeChoice::Sp(x) => super::cdr::cdr_shape(x, "sp", CDR),
            GroupShapeChoice::GrpSp(x) => super::cdr::cdr_group_shape(x, "grpSp", CDR),
            GroupShapeChoice::GraphicFrame(x) => super::cdr::cdr_graphic_frame(x, "graphicFrame", CDR),
            GroupShapeChoice::CxnSp(x) => super::cdr::cdr_connector(x, "cxnSp", CDR),
            GroupShapeChoice::Pic(x) => super::cdr::cdr_picture(x, "pic", CDR),
        });
    }
    n
}

pub(crate) fn cdr_marker(v: &Marker, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["x", "y"]);
    if let Some(x) = &v.x {
        n.push(N::text_element(CDR, "x", x));
    }
    if let Some(x) = &v.y {
        n.push(N::text_element(CDR, "y", x));
    }
    n
}

pub(crate) fn cdr_rel_size_anchor(v: &RelSizeAnchor, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["from", "to", "sp", "grpSp", "graphicFrame", "cxnSp", "pic", "AlternateContent"]);
    if let Some(x) = &v.from {
        n.push(super::cdr::cdr_marker(x, "from", CDR));
    }
    if let Some(x) = &v.to {
        n.push(super::cdr::cdr_marker(x, "to", CDR));
    }
    if let Some(x) = &v.sp {
        n.push(super::cdr::cdr_shape(x, "sp", CDR));
    }
    if let Some(x) = &v.grp_sp {
        n.push(super::cdr::cdr_group_shape(x, "grpSp", CDR));
    }
    if let Some(x) = &v.graphic_frame {
        n.push(super::cdr::cdr_graphic_frame(x, "graphicFrame", CDR));
    }
    if let Some(x) = &v.cxn_sp {
        n.push(super::cdr::cdr_connector(x, "cxnSp", CDR));
    }
    if let Some(x) = &v.pic {
        n.push(super::cdr::cdr_picture(x, "pic", CDR));
    }
    for x in &v.alternate_content_part {
        n.push(super::alternate_content_part(x));
    }
    n
}

pub(crate) fn cdr_abs_size_anchor(v: &AbsSizeAnchor, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["from", "ext", "sp", "grpSp", "graphicFrame", "cxnSp", "pic", "AlternateContent"]);
    if let Some(x) = &v.from {
        n.push(super::cdr::cdr_marker(x, "from", CDR));
    }
    if let Some(x) = &v.ext {
        n.push(N::retained(x));
    }
    if let Some(x) = &v.sp {
        n.push(super::cdr::cdr_shape(x, "sp", CDR));
    }
    if let Some(x) = &v.grp_sp {
        n.push(super::cdr::cdr_group_shape(x, "grpSp", CDR));
    }
    if let Some(x) = &v.graphic_frame {
        n.push(super::cdr::cdr_graphic_frame(x, "graphicFrame", CDR));
    }
    if let Some(x) = &v.cxn_sp {
        n.push(super::cdr::cdr_connector(x, "cxnSp", CDR));
    }
    if let Some(x) = &v.pic {
        n.push(super::cdr::cdr_picture(x, "pic", CDR));
    }
    for x in &v.alternate_content_part {
        n.push(super::alternate_content_part(x));
    }
    n
}

pub(crate) fn cdr_drawing(v: &Drawing, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["relSizeAnchor", "absSizeAnchor"]);
    for x in &v.choice {
        n.push(match x {
            DrawingChoice::RelSizeAnchor(x) => super::cdr::cdr_rel_size_anchor(x, "relSizeAnchor", CDR),
            DrawingChoice::AbsSizeAnchor(x) => super::cdr::cdr_abs_size_anchor(x, "absSizeAnchor", CDR),
        });
    }
    n
}
