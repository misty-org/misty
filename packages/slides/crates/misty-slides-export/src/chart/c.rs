// Generated once from dml-chart.xsd by a tool that is not in this repository. Edit by hand, with care.
//! What this namespace's values say the tree should hold.

#[allow(unused_imports)] // Each namespace uses its own few of these.
use misty_slides_model::chart::c::*;
#[allow(unused_imports)]
use misty_slides_model::chart::{c, c14, c15, c16, c16r3, cdr, cdr14, cs, cx};

#[allow(unused_imports)]
use super::{C, C14, C15, C16, C16AC, C16R2, C16R3, CDR, CDR14, CS, CX, N, Space, dml};

pub(crate) fn c_boolean(v: &Boolean, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_double(v: &Double, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_unsigned_int(v: &UnsignedInt, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_rel_id(v: &RelId, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.rel_attr("id", v.id.as_ref());
    n
}

pub(crate) fn c_extension(v: &Extension, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("uri", v.uri.as_ref());
    for x in &v.items {
        n.push(super::ext_item(x));
    }
    n
}

pub(crate) fn c_extension_list(v: &ExtensionList, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["ext"]);
    for x in &v.ext {
        n.push(super::c::c_extension(x, "ext", C));
    }
    n
}

pub(crate) fn c_num_val(v: &NumVal, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["v"]);
    n.attr("idx", v.idx.as_ref());
    n.attr("formatCode", v.format_code.as_ref());
    n.qualified_attr(C16R2, "formatcode2", v.formatcode2.as_ref());
    if let Some(x) = &v.v {
        n.push(N::text_element(C, "v", x));
    }
    n
}

pub(crate) fn c_num_data(v: &NumData, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["formatCode", "ptCount", "pt", "extLst"]);
    if let Some(x) = &v.format_code {
        n.push(N::text_element(C, "formatCode", x));
    }
    if let Some(x) = &v.pt_count {
        n.push(super::c::c_unsigned_int(x, "ptCount", C));
    }
    for x in &v.pt {
        n.push(super::c::c_num_val(x, "pt", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_num_ref(v: &NumRef, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["f", "numCache", "extLst"]);
    if let Some(x) = &v.f {
        n.push(N::text_element(C, "f", x));
    }
    if let Some(x) = &v.num_cache {
        n.push(super::c::c_num_data(x, "numCache", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_num_data_source(v: &NumDataSource, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["numRef", "numLit"]);
    if let Some(x) = &v.num_ref {
        n.push(super::c::c_num_ref(x, "numRef", C));
    }
    if let Some(x) = &v.num_lit {
        n.push(super::c::c_num_data(x, "numLit", C));
    }
    n
}

pub(crate) fn c_str_val(v: &StrVal, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["v"]);
    n.attr("idx", v.idx.as_ref());
    if let Some(x) = &v.v {
        n.push(N::text_element(C, "v", x));
    }
    n
}

pub(crate) fn c_str_data(v: &StrData, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["ptCount", "pt", "extLst"]);
    if let Some(x) = &v.pt_count {
        n.push(super::c::c_unsigned_int(x, "ptCount", C));
    }
    for x in &v.pt {
        n.push(super::c::c_str_val(x, "pt", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_str_ref(v: &StrRef, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["f", "strCache", "extLst"]);
    if let Some(x) = &v.f {
        n.push(N::text_element(C, "f", x));
    }
    if let Some(x) = &v.str_cache {
        n.push(super::c::c_str_data(x, "strCache", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_tx(v: &Tx, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["strRef", "rich"]);
    if let Some(x) = &v.str_ref {
        n.push(super::c::c_str_ref(x, "strRef", C));
    }
    if let Some(x) = &v.rich {
        n.push(N::text_body(C, "rich", x));
    }
    n
}

pub(crate) fn c_text_language_id(v: &TextLanguageID, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_lvl(v: &Lvl, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["pt"]);
    for x in &v.pt {
        n.push(super::c::c_str_val(x, "pt", C));
    }
    n
}

pub(crate) fn c_multi_lvl_str_data(v: &MultiLvlStrData, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["ptCount", "lvl", "extLst"]);
    if let Some(x) = &v.pt_count {
        n.push(super::c::c_unsigned_int(x, "ptCount", C));
    }
    for x in &v.lvl {
        n.push(super::c::c_lvl(x, "lvl", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_multi_lvl_str_ref(v: &MultiLvlStrRef, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["f", "multiLvlStrCache", "extLst"]);
    if let Some(x) = &v.f {
        n.push(N::text_element(C, "f", x));
    }
    if let Some(x) = &v.multi_lvl_str_cache {
        n.push(super::c::c_multi_lvl_str_data(x, "multiLvlStrCache", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_ax_data_source(v: &AxDataSource, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["multiLvlStrRef", "numRef", "numLit", "strRef", "strLit"]);
    if let Some(x) = &v.multi_lvl_str_ref {
        n.push(super::c::c_multi_lvl_str_ref(x, "multiLvlStrRef", C));
    }
    if let Some(x) = &v.num_ref {
        n.push(super::c::c_num_ref(x, "numRef", C));
    }
    if let Some(x) = &v.num_lit {
        n.push(super::c::c_num_data(x, "numLit", C));
    }
    if let Some(x) = &v.str_ref {
        n.push(super::c::c_str_ref(x, "strRef", C));
    }
    if let Some(x) = &v.str_lit {
        n.push(super::c::c_str_data(x, "strLit", C));
    }
    n
}

pub(crate) fn c_ser_tx(v: &SerTx, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["strRef", "v"]);
    if let Some(x) = &v.str_ref {
        n.push(super::c::c_str_ref(x, "strRef", C));
    }
    if let Some(x) = &v.v {
        n.push(N::text_element(C, "v", x));
    }
    n
}

pub(crate) fn c_layout_target(v: &LayoutTarget, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_layout_mode(v: &LayoutMode, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_manual_layout(v: &ManualLayout, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["layoutTarget", "xMode", "yMode", "wMode", "hMode", "x", "y", "w", "h", "extLst"]);
    if let Some(x) = &v.layout_target {
        n.push(super::c::c_layout_target(x, "layoutTarget", C));
    }
    if let Some(x) = &v.x_mode {
        n.push(super::c::c_layout_mode(x, "xMode", C));
    }
    if let Some(x) = &v.y_mode {
        n.push(super::c::c_layout_mode(x, "yMode", C));
    }
    if let Some(x) = &v.w_mode {
        n.push(super::c::c_layout_mode(x, "wMode", C));
    }
    if let Some(x) = &v.h_mode {
        n.push(super::c::c_layout_mode(x, "hMode", C));
    }
    if let Some(x) = &v.x {
        n.push(super::c::c_double(x, "x", C));
    }
    if let Some(x) = &v.y {
        n.push(super::c::c_double(x, "y", C));
    }
    if let Some(x) = &v.w {
        n.push(super::c::c_double(x, "w", C));
    }
    if let Some(x) = &v.h {
        n.push(super::c::c_double(x, "h", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_layout(v: &Layout, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["manualLayout", "extLst"]);
    if let Some(x) = &v.manual_layout {
        n.push(super::c::c_manual_layout(x, "manualLayout", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_title(v: &Title, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["tx", "layout", "overlay", "spPr", "txPr", "extLst"]);
    if let Some(x) = &v.tx {
        n.push(super::c::c_tx(x, "tx", C));
    }
    if let Some(x) = &v.layout {
        n.push(super::c::c_layout(x, "layout", C));
    }
    if let Some(x) = &v.overlay {
        n.push(super::c::c_boolean(x, "overlay", C));
    }
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(C, "spPr", x));
    }
    if let Some(x) = &v.tx_pr {
        n.push(N::text_body(C, "txPr", x));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_rot_x(v: &RotX, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_h_percent(v: &HPercent, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_rot_y(v: &RotY, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_depth_percent(v: &DepthPercent, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_perspective(v: &Perspective, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_view3_d(v: &View3D, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["rotX", "hPercent", "rotY", "depthPercent", "rAngAx", "perspective", "extLst"]);
    if let Some(x) = &v.rot_x {
        n.push(super::c::c_rot_x(x, "rotX", C));
    }
    if let Some(x) = &v.h_percent {
        n.push(super::c::c_h_percent(x, "hPercent", C));
    }
    if let Some(x) = &v.rot_y {
        n.push(super::c::c_rot_y(x, "rotY", C));
    }
    if let Some(x) = &v.depth_percent {
        n.push(super::c::c_depth_percent(x, "depthPercent", C));
    }
    if let Some(x) = &v.r_ang_ax {
        n.push(super::c::c_boolean(x, "rAngAx", C));
    }
    if let Some(x) = &v.perspective {
        n.push(super::c::c_perspective(x, "perspective", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_surface(v: &Surface, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["thickness", "spPr", "pictureOptions", "extLst"]);
    if let Some(x) = &v.thickness {
        n.push(super::c::c_thickness(x, "thickness", C));
    }
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(C, "spPr", x));
    }
    if let Some(x) = &v.picture_options {
        n.push(super::c::c_picture_options(x, "pictureOptions", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_thickness(v: &Thickness, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_d_table(v: &DTable, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["showHorzBorder", "showVertBorder", "showOutline", "showKeys", "spPr", "txPr", "extLst"]);
    if let Some(x) = &v.show_horz_border {
        n.push(super::c::c_boolean(x, "showHorzBorder", C));
    }
    if let Some(x) = &v.show_vert_border {
        n.push(super::c::c_boolean(x, "showVertBorder", C));
    }
    if let Some(x) = &v.show_outline {
        n.push(super::c::c_boolean(x, "showOutline", C));
    }
    if let Some(x) = &v.show_keys {
        n.push(super::c::c_boolean(x, "showKeys", C));
    }
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(C, "spPr", x));
    }
    if let Some(x) = &v.tx_pr {
        n.push(N::text_body(C, "txPr", x));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_gap_amount(v: &GapAmount, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_overlap(v: &Overlap, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_bubble_scale(v: &BubbleScale, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_size_represents(v: &SizeRepresents, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_first_slice_ang(v: &FirstSliceAng, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_hole_size(v: &HoleSize, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_split_type(v: &SplitType, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_cust_split(v: &CustSplit, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["secondPiePt"]);
    for x in &v.second_pie_pt {
        n.push(super::c::c_unsigned_int(x, "secondPiePt", C));
    }
    n
}

pub(crate) fn c_second_pie_size(v: &SecondPieSize, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_num_fmt(v: &NumFmt, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("formatCode", v.format_code.as_ref());
    n.attr("sourceLinked", v.source_linked.as_ref());
    n
}

pub(crate) fn c_lbl_algn(v: &LblAlgn, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_d_lbl_pos(v: &DLblPos, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_d_lbl(v: &DLbl, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["idx", "delete", "layout", "tx", "numFmt", "spPr", "txPr", "dLblPos", "showLegendKey", "showVal", "showCatName", "showSerName", "showPercent", "showBubbleSize", "separator", "extLst"]);
    if let Some(x) = &v.idx {
        n.push(super::c::c_unsigned_int(x, "idx", C));
    }
    if let Some(x) = &v.delete {
        n.push(super::c::c_boolean(x, "delete", C));
    }
    if let Some(x) = &v.layout {
        n.push(super::c::c_layout(x, "layout", C));
    }
    if let Some(x) = &v.tx {
        n.push(super::c::c_tx(x, "tx", C));
    }
    if let Some(x) = &v.num_fmt {
        n.push(super::c::c_num_fmt(x, "numFmt", C));
    }
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(C, "spPr", x));
    }
    if let Some(x) = &v.tx_pr {
        n.push(N::text_body(C, "txPr", x));
    }
    if let Some(x) = &v.d_lbl_pos {
        n.push(super::c::c_d_lbl_pos(x, "dLblPos", C));
    }
    if let Some(x) = &v.show_legend_key {
        n.push(super::c::c_boolean(x, "showLegendKey", C));
    }
    if let Some(x) = &v.show_val {
        n.push(super::c::c_boolean(x, "showVal", C));
    }
    if let Some(x) = &v.show_cat_name {
        n.push(super::c::c_boolean(x, "showCatName", C));
    }
    if let Some(x) = &v.show_ser_name {
        n.push(super::c::c_boolean(x, "showSerName", C));
    }
    if let Some(x) = &v.show_percent {
        n.push(super::c::c_boolean(x, "showPercent", C));
    }
    if let Some(x) = &v.show_bubble_size {
        n.push(super::c::c_boolean(x, "showBubbleSize", C));
    }
    if let Some(x) = &v.separator {
        n.push(N::text_element(C, "separator", x));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_d_lbls(v: &DLbls, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["dLbl", "delete", "numFmt", "spPr", "txPr", "dLblPos", "showLegendKey", "showVal", "showCatName", "showSerName", "showPercent", "showBubbleSize", "separator", "showLeaderLines", "leaderLines", "extLst"]);
    for x in &v.d_lbl {
        n.push(super::c::c_d_lbl(x, "dLbl", C));
    }
    if let Some(x) = &v.delete {
        n.push(super::c::c_boolean(x, "delete", C));
    }
    if let Some(x) = &v.num_fmt {
        n.push(super::c::c_num_fmt(x, "numFmt", C));
    }
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(C, "spPr", x));
    }
    if let Some(x) = &v.tx_pr {
        n.push(N::text_body(C, "txPr", x));
    }
    if let Some(x) = &v.d_lbl_pos {
        n.push(super::c::c_d_lbl_pos(x, "dLblPos", C));
    }
    if let Some(x) = &v.show_legend_key {
        n.push(super::c::c_boolean(x, "showLegendKey", C));
    }
    if let Some(x) = &v.show_val {
        n.push(super::c::c_boolean(x, "showVal", C));
    }
    if let Some(x) = &v.show_cat_name {
        n.push(super::c::c_boolean(x, "showCatName", C));
    }
    if let Some(x) = &v.show_ser_name {
        n.push(super::c::c_boolean(x, "showSerName", C));
    }
    if let Some(x) = &v.show_percent {
        n.push(super::c::c_boolean(x, "showPercent", C));
    }
    if let Some(x) = &v.show_bubble_size {
        n.push(super::c::c_boolean(x, "showBubbleSize", C));
    }
    if let Some(x) = &v.separator {
        n.push(N::text_element(C, "separator", x));
    }
    if let Some(x) = &v.show_leader_lines {
        n.push(super::c::c_boolean(x, "showLeaderLines", C));
    }
    if let Some(x) = &v.leader_lines {
        n.push(super::c::c_chart_lines(x, "leaderLines", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_marker_style(v: &MarkerStyle, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_marker_size(v: &MarkerSize, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_marker(v: &Marker, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["symbol", "size", "spPr", "extLst"]);
    if let Some(x) = &v.symbol {
        n.push(super::c::c_marker_style(x, "symbol", C));
    }
    if let Some(x) = &v.size {
        n.push(super::c::c_marker_size(x, "size", C));
    }
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(C, "spPr", x));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_d_pt(v: &DPt, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["idx", "invertIfNegative", "marker", "bubble3D", "explosion", "spPr", "pictureOptions", "extLst"]);
    if let Some(x) = &v.idx {
        n.push(super::c::c_unsigned_int(x, "idx", C));
    }
    if let Some(x) = &v.invert_if_negative {
        n.push(super::c::c_boolean(x, "invertIfNegative", C));
    }
    if let Some(x) = &v.marker {
        n.push(super::c::c_marker(x, "marker", C));
    }
    if let Some(x) = &v.bubble3_d {
        n.push(super::c::c_boolean(x, "bubble3D", C));
    }
    if let Some(x) = &v.explosion {
        n.push(super::c::c_unsigned_int(x, "explosion", C));
    }
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(C, "spPr", x));
    }
    if let Some(x) = &v.picture_options {
        n.push(super::c::c_picture_options(x, "pictureOptions", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_trendline_type(v: &TrendlineType, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_order(v: &Order, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_period(v: &Period, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_trendline_lbl(v: &TrendlineLbl, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["layout", "tx", "numFmt", "spPr", "txPr", "extLst"]);
    if let Some(x) = &v.layout {
        n.push(super::c::c_layout(x, "layout", C));
    }
    if let Some(x) = &v.tx {
        n.push(super::c::c_tx(x, "tx", C));
    }
    if let Some(x) = &v.num_fmt {
        n.push(super::c::c_num_fmt(x, "numFmt", C));
    }
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(C, "spPr", x));
    }
    if let Some(x) = &v.tx_pr {
        n.push(N::text_body(C, "txPr", x));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_trendline(v: &Trendline, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["name", "spPr", "trendlineType", "order", "period", "forward", "backward", "intercept", "dispRSqr", "dispEq", "trendlineLbl", "extLst"]);
    if let Some(x) = &v.name {
        n.push(N::text_element(C, "name", x));
    }
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(C, "spPr", x));
    }
    if let Some(x) = &v.trendline_type {
        n.push(super::c::c_trendline_type(x, "trendlineType", C));
    }
    if let Some(x) = &v.order {
        n.push(super::c::c_order(x, "order", C));
    }
    if let Some(x) = &v.period {
        n.push(super::c::c_period(x, "period", C));
    }
    if let Some(x) = &v.forward {
        n.push(super::c::c_double(x, "forward", C));
    }
    if let Some(x) = &v.backward {
        n.push(super::c::c_double(x, "backward", C));
    }
    if let Some(x) = &v.intercept {
        n.push(super::c::c_double(x, "intercept", C));
    }
    if let Some(x) = &v.disp_r_sqr {
        n.push(super::c::c_boolean(x, "dispRSqr", C));
    }
    if let Some(x) = &v.disp_eq {
        n.push(super::c::c_boolean(x, "dispEq", C));
    }
    if let Some(x) = &v.trendline_lbl {
        n.push(super::c::c_trendline_lbl(x, "trendlineLbl", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_err_dir(v: &ErrDir, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_err_bar_type(v: &ErrBarType, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_err_val_type(v: &ErrValType, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_err_bars(v: &ErrBars, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["errDir", "errBarType", "errValType", "noEndCap", "plus", "minus", "val", "spPr", "extLst"]);
    if let Some(x) = &v.err_dir {
        n.push(super::c::c_err_dir(x, "errDir", C));
    }
    if let Some(x) = &v.err_bar_type {
        n.push(super::c::c_err_bar_type(x, "errBarType", C));
    }
    if let Some(x) = &v.err_val_type {
        n.push(super::c::c_err_val_type(x, "errValType", C));
    }
    if let Some(x) = &v.no_end_cap {
        n.push(super::c::c_boolean(x, "noEndCap", C));
    }
    if let Some(x) = &v.plus {
        n.push(super::c::c_num_data_source(x, "plus", C));
    }
    if let Some(x) = &v.minus {
        n.push(super::c::c_num_data_source(x, "minus", C));
    }
    if let Some(x) = &v.val {
        n.push(super::c::c_double(x, "val", C));
    }
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(C, "spPr", x));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_up_down_bar(v: &UpDownBar, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["spPr"]);
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(C, "spPr", x));
    }
    n
}

pub(crate) fn c_up_down_bars(v: &UpDownBars, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["gapWidth", "upBars", "downBars", "extLst"]);
    if let Some(x) = &v.gap_width {
        n.push(super::c::c_gap_amount(x, "gapWidth", C));
    }
    if let Some(x) = &v.up_bars {
        n.push(super::c::c_up_down_bar(x, "upBars", C));
    }
    if let Some(x) = &v.down_bars {
        n.push(super::c::c_up_down_bar(x, "downBars", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_line_ser(v: &LineSer, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["idx", "order", "tx", "spPr", "marker", "dPt", "dLbls", "trendline", "errBars", "cat", "val", "smooth", "extLst"]);
    if let Some(x) = &v.idx {
        n.push(super::c::c_unsigned_int(x, "idx", C));
    }
    if let Some(x) = &v.order {
        n.push(super::c::c_unsigned_int(x, "order", C));
    }
    if let Some(x) = &v.tx {
        n.push(super::c::c_ser_tx(x, "tx", C));
    }
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(C, "spPr", x));
    }
    if let Some(x) = &v.marker {
        n.push(super::c::c_marker(x, "marker", C));
    }
    for x in &v.d_pt {
        n.push(super::c::c_d_pt(x, "dPt", C));
    }
    if let Some(x) = &v.d_lbls {
        n.push(super::c::c_d_lbls(x, "dLbls", C));
    }
    for x in &v.trendline {
        n.push(super::c::c_trendline(x, "trendline", C));
    }
    if let Some(x) = &v.err_bars {
        n.push(super::c::c_err_bars(x, "errBars", C));
    }
    if let Some(x) = &v.cat {
        n.push(super::c::c_ax_data_source(x, "cat", C));
    }
    if let Some(x) = &v.val {
        n.push(super::c::c_num_data_source(x, "val", C));
    }
    if let Some(x) = &v.smooth {
        n.push(super::c::c_boolean(x, "smooth", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_scatter_ser(v: &ScatterSer, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["idx", "order", "tx", "spPr", "marker", "dPt", "dLbls", "trendline", "errBars", "xVal", "yVal", "smooth", "extLst"]);
    if let Some(x) = &v.idx {
        n.push(super::c::c_unsigned_int(x, "idx", C));
    }
    if let Some(x) = &v.order {
        n.push(super::c::c_unsigned_int(x, "order", C));
    }
    if let Some(x) = &v.tx {
        n.push(super::c::c_ser_tx(x, "tx", C));
    }
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(C, "spPr", x));
    }
    if let Some(x) = &v.marker {
        n.push(super::c::c_marker(x, "marker", C));
    }
    for x in &v.d_pt {
        n.push(super::c::c_d_pt(x, "dPt", C));
    }
    if let Some(x) = &v.d_lbls {
        n.push(super::c::c_d_lbls(x, "dLbls", C));
    }
    for x in &v.trendline {
        n.push(super::c::c_trendline(x, "trendline", C));
    }
    for x in &v.err_bars {
        n.push(super::c::c_err_bars(x, "errBars", C));
    }
    if let Some(x) = &v.x_val {
        n.push(super::c::c_ax_data_source(x, "xVal", C));
    }
    if let Some(x) = &v.y_val {
        n.push(super::c::c_num_data_source(x, "yVal", C));
    }
    if let Some(x) = &v.smooth {
        n.push(super::c::c_boolean(x, "smooth", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_radar_ser(v: &RadarSer, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["idx", "order", "tx", "spPr", "marker", "dPt", "dLbls", "cat", "val", "extLst"]);
    if let Some(x) = &v.idx {
        n.push(super::c::c_unsigned_int(x, "idx", C));
    }
    if let Some(x) = &v.order {
        n.push(super::c::c_unsigned_int(x, "order", C));
    }
    if let Some(x) = &v.tx {
        n.push(super::c::c_ser_tx(x, "tx", C));
    }
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(C, "spPr", x));
    }
    if let Some(x) = &v.marker {
        n.push(super::c::c_marker(x, "marker", C));
    }
    for x in &v.d_pt {
        n.push(super::c::c_d_pt(x, "dPt", C));
    }
    if let Some(x) = &v.d_lbls {
        n.push(super::c::c_d_lbls(x, "dLbls", C));
    }
    if let Some(x) = &v.cat {
        n.push(super::c::c_ax_data_source(x, "cat", C));
    }
    if let Some(x) = &v.val {
        n.push(super::c::c_num_data_source(x, "val", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_bar_ser(v: &BarSer, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["idx", "order", "tx", "spPr", "invertIfNegative", "pictureOptions", "dPt", "dLbls", "trendline", "errBars", "cat", "val", "shape", "extLst"]);
    if let Some(x) = &v.idx {
        n.push(super::c::c_unsigned_int(x, "idx", C));
    }
    if let Some(x) = &v.order {
        n.push(super::c::c_unsigned_int(x, "order", C));
    }
    if let Some(x) = &v.tx {
        n.push(super::c::c_ser_tx(x, "tx", C));
    }
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(C, "spPr", x));
    }
    if let Some(x) = &v.invert_if_negative {
        n.push(super::c::c_boolean(x, "invertIfNegative", C));
    }
    if let Some(x) = &v.picture_options {
        n.push(super::c::c_picture_options(x, "pictureOptions", C));
    }
    for x in &v.d_pt {
        n.push(super::c::c_d_pt(x, "dPt", C));
    }
    if let Some(x) = &v.d_lbls {
        n.push(super::c::c_d_lbls(x, "dLbls", C));
    }
    for x in &v.trendline {
        n.push(super::c::c_trendline(x, "trendline", C));
    }
    if let Some(x) = &v.err_bars {
        n.push(super::c::c_err_bars(x, "errBars", C));
    }
    if let Some(x) = &v.cat {
        n.push(super::c::c_ax_data_source(x, "cat", C));
    }
    if let Some(x) = &v.val {
        n.push(super::c::c_num_data_source(x, "val", C));
    }
    if let Some(x) = &v.shape {
        n.push(super::c::c_shape(x, "shape", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_area_ser(v: &AreaSer, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["idx", "order", "tx", "spPr", "pictureOptions", "dPt", "dLbls", "trendline", "errBars", "cat", "val", "extLst"]);
    if let Some(x) = &v.idx {
        n.push(super::c::c_unsigned_int(x, "idx", C));
    }
    if let Some(x) = &v.order {
        n.push(super::c::c_unsigned_int(x, "order", C));
    }
    if let Some(x) = &v.tx {
        n.push(super::c::c_ser_tx(x, "tx", C));
    }
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(C, "spPr", x));
    }
    if let Some(x) = &v.picture_options {
        n.push(super::c::c_picture_options(x, "pictureOptions", C));
    }
    for x in &v.d_pt {
        n.push(super::c::c_d_pt(x, "dPt", C));
    }
    if let Some(x) = &v.d_lbls {
        n.push(super::c::c_d_lbls(x, "dLbls", C));
    }
    for x in &v.trendline {
        n.push(super::c::c_trendline(x, "trendline", C));
    }
    for x in &v.err_bars {
        n.push(super::c::c_err_bars(x, "errBars", C));
    }
    if let Some(x) = &v.cat {
        n.push(super::c::c_ax_data_source(x, "cat", C));
    }
    if let Some(x) = &v.val {
        n.push(super::c::c_num_data_source(x, "val", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_pie_ser(v: &PieSer, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["idx", "order", "tx", "spPr", "explosion", "dPt", "dLbls", "cat", "val", "extLst"]);
    if let Some(x) = &v.idx {
        n.push(super::c::c_unsigned_int(x, "idx", C));
    }
    if let Some(x) = &v.order {
        n.push(super::c::c_unsigned_int(x, "order", C));
    }
    if let Some(x) = &v.tx {
        n.push(super::c::c_ser_tx(x, "tx", C));
    }
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(C, "spPr", x));
    }
    if let Some(x) = &v.explosion {
        n.push(super::c::c_unsigned_int(x, "explosion", C));
    }
    for x in &v.d_pt {
        n.push(super::c::c_d_pt(x, "dPt", C));
    }
    if let Some(x) = &v.d_lbls {
        n.push(super::c::c_d_lbls(x, "dLbls", C));
    }
    if let Some(x) = &v.cat {
        n.push(super::c::c_ax_data_source(x, "cat", C));
    }
    if let Some(x) = &v.val {
        n.push(super::c::c_num_data_source(x, "val", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_bubble_ser(v: &BubbleSer, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["idx", "order", "tx", "spPr", "invertIfNegative", "dPt", "dLbls", "trendline", "errBars", "xVal", "yVal", "bubbleSize", "bubble3D", "extLst"]);
    if let Some(x) = &v.idx {
        n.push(super::c::c_unsigned_int(x, "idx", C));
    }
    if let Some(x) = &v.order {
        n.push(super::c::c_unsigned_int(x, "order", C));
    }
    if let Some(x) = &v.tx {
        n.push(super::c::c_ser_tx(x, "tx", C));
    }
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(C, "spPr", x));
    }
    if let Some(x) = &v.invert_if_negative {
        n.push(super::c::c_boolean(x, "invertIfNegative", C));
    }
    for x in &v.d_pt {
        n.push(super::c::c_d_pt(x, "dPt", C));
    }
    if let Some(x) = &v.d_lbls {
        n.push(super::c::c_d_lbls(x, "dLbls", C));
    }
    for x in &v.trendline {
        n.push(super::c::c_trendline(x, "trendline", C));
    }
    for x in &v.err_bars {
        n.push(super::c::c_err_bars(x, "errBars", C));
    }
    if let Some(x) = &v.x_val {
        n.push(super::c::c_ax_data_source(x, "xVal", C));
    }
    if let Some(x) = &v.y_val {
        n.push(super::c::c_num_data_source(x, "yVal", C));
    }
    if let Some(x) = &v.bubble_size {
        n.push(super::c::c_num_data_source(x, "bubbleSize", C));
    }
    if let Some(x) = &v.bubble3_d {
        n.push(super::c::c_boolean(x, "bubble3D", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_surface_ser(v: &SurfaceSer, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["idx", "order", "tx", "spPr", "cat", "val", "extLst"]);
    if let Some(x) = &v.idx {
        n.push(super::c::c_unsigned_int(x, "idx", C));
    }
    if let Some(x) = &v.order {
        n.push(super::c::c_unsigned_int(x, "order", C));
    }
    if let Some(x) = &v.tx {
        n.push(super::c::c_ser_tx(x, "tx", C));
    }
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(C, "spPr", x));
    }
    if let Some(x) = &v.cat {
        n.push(super::c::c_ax_data_source(x, "cat", C));
    }
    if let Some(x) = &v.val {
        n.push(super::c::c_num_data_source(x, "val", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_grouping(v: &Grouping, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_chart_lines(v: &ChartLines, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["spPr"]);
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(C, "spPr", x));
    }
    n
}

pub(crate) fn c_line_chart(v: &LineChart, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["grouping", "varyColors", "ser", "dLbls", "dropLines", "hiLowLines", "upDownBars", "marker", "smooth", "axId", "extLst"]);
    if let Some(x) = &v.grouping {
        n.push(super::c::c_grouping(x, "grouping", C));
    }
    if let Some(x) = &v.vary_colors {
        n.push(super::c::c_boolean(x, "varyColors", C));
    }
    for x in &v.ser {
        n.push(super::c::c_line_ser(x, "ser", C));
    }
    if let Some(x) = &v.d_lbls {
        n.push(super::c::c_d_lbls(x, "dLbls", C));
    }
    if let Some(x) = &v.drop_lines {
        n.push(super::c::c_chart_lines(x, "dropLines", C));
    }
    if let Some(x) = &v.hi_low_lines {
        n.push(super::c::c_chart_lines(x, "hiLowLines", C));
    }
    if let Some(x) = &v.up_down_bars {
        n.push(super::c::c_up_down_bars(x, "upDownBars", C));
    }
    if let Some(x) = &v.marker {
        n.push(super::c::c_boolean(x, "marker", C));
    }
    if let Some(x) = &v.smooth {
        n.push(super::c::c_boolean(x, "smooth", C));
    }
    for x in &v.ax_id {
        n.push(super::axis_id(x, "axId", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_line3_d_chart(v: &Line3DChart, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["grouping", "varyColors", "ser", "dLbls", "dropLines", "gapDepth", "axId", "extLst"]);
    if let Some(x) = &v.grouping {
        n.push(super::c::c_grouping(x, "grouping", C));
    }
    if let Some(x) = &v.vary_colors {
        n.push(super::c::c_boolean(x, "varyColors", C));
    }
    for x in &v.ser {
        n.push(super::c::c_line_ser(x, "ser", C));
    }
    if let Some(x) = &v.d_lbls {
        n.push(super::c::c_d_lbls(x, "dLbls", C));
    }
    if let Some(x) = &v.drop_lines {
        n.push(super::c::c_chart_lines(x, "dropLines", C));
    }
    if let Some(x) = &v.gap_depth {
        n.push(super::c::c_gap_amount(x, "gapDepth", C));
    }
    for x in &v.ax_id {
        n.push(super::axis_id(x, "axId", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_stock_chart(v: &StockChart, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["ser", "dLbls", "dropLines", "hiLowLines", "upDownBars", "axId", "extLst"]);
    for x in &v.ser {
        n.push(super::c::c_line_ser(x, "ser", C));
    }
    if let Some(x) = &v.d_lbls {
        n.push(super::c::c_d_lbls(x, "dLbls", C));
    }
    if let Some(x) = &v.drop_lines {
        n.push(super::c::c_chart_lines(x, "dropLines", C));
    }
    if let Some(x) = &v.hi_low_lines {
        n.push(super::c::c_chart_lines(x, "hiLowLines", C));
    }
    if let Some(x) = &v.up_down_bars {
        n.push(super::c::c_up_down_bars(x, "upDownBars", C));
    }
    for x in &v.ax_id {
        n.push(super::axis_id(x, "axId", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_scatter_style(v: &ScatterStyle, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_scatter_chart(v: &ScatterChart, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["scatterStyle", "varyColors", "ser", "dLbls", "axId", "extLst"]);
    if let Some(x) = &v.scatter_style {
        n.push(super::c::c_scatter_style(x, "scatterStyle", C));
    }
    if let Some(x) = &v.vary_colors {
        n.push(super::c::c_boolean(x, "varyColors", C));
    }
    for x in &v.ser {
        n.push(super::c::c_scatter_ser(x, "ser", C));
    }
    if let Some(x) = &v.d_lbls {
        n.push(super::c::c_d_lbls(x, "dLbls", C));
    }
    for x in &v.ax_id {
        n.push(super::axis_id(x, "axId", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_radar_style(v: &RadarStyle, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_radar_chart(v: &RadarChart, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["radarStyle", "varyColors", "ser", "dLbls", "axId", "extLst"]);
    if let Some(x) = &v.radar_style {
        n.push(super::c::c_radar_style(x, "radarStyle", C));
    }
    if let Some(x) = &v.vary_colors {
        n.push(super::c::c_boolean(x, "varyColors", C));
    }
    for x in &v.ser {
        n.push(super::c::c_radar_ser(x, "ser", C));
    }
    if let Some(x) = &v.d_lbls {
        n.push(super::c::c_d_lbls(x, "dLbls", C));
    }
    for x in &v.ax_id {
        n.push(super::axis_id(x, "axId", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_bar_grouping(v: &BarGrouping, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_bar_dir(v: &BarDir, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_shape(v: &Shape, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_bar_chart(v: &BarChart, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["barDir", "grouping", "varyColors", "ser", "dLbls", "gapWidth", "overlap", "serLines", "axId", "extLst"]);
    if let Some(x) = &v.bar_dir {
        n.push(super::c::c_bar_dir(x, "barDir", C));
    }
    if let Some(x) = &v.grouping {
        n.push(super::c::c_bar_grouping(x, "grouping", C));
    }
    if let Some(x) = &v.vary_colors {
        n.push(super::c::c_boolean(x, "varyColors", C));
    }
    for x in &v.ser {
        n.push(super::c::c_bar_ser(x, "ser", C));
    }
    if let Some(x) = &v.d_lbls {
        n.push(super::c::c_d_lbls(x, "dLbls", C));
    }
    if let Some(x) = &v.gap_width {
        n.push(super::c::c_gap_amount(x, "gapWidth", C));
    }
    if let Some(x) = &v.overlap {
        n.push(super::c::c_overlap(x, "overlap", C));
    }
    for x in &v.ser_lines {
        n.push(super::c::c_chart_lines(x, "serLines", C));
    }
    for x in &v.ax_id {
        n.push(super::axis_id(x, "axId", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_bar3_d_chart(v: &Bar3DChart, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["barDir", "grouping", "varyColors", "ser", "dLbls", "gapWidth", "gapDepth", "shape", "axId", "extLst"]);
    if let Some(x) = &v.bar_dir {
        n.push(super::c::c_bar_dir(x, "barDir", C));
    }
    if let Some(x) = &v.grouping {
        n.push(super::c::c_bar_grouping(x, "grouping", C));
    }
    if let Some(x) = &v.vary_colors {
        n.push(super::c::c_boolean(x, "varyColors", C));
    }
    for x in &v.ser {
        n.push(super::c::c_bar_ser(x, "ser", C));
    }
    if let Some(x) = &v.d_lbls {
        n.push(super::c::c_d_lbls(x, "dLbls", C));
    }
    if let Some(x) = &v.gap_width {
        n.push(super::c::c_gap_amount(x, "gapWidth", C));
    }
    if let Some(x) = &v.gap_depth {
        n.push(super::c::c_gap_amount(x, "gapDepth", C));
    }
    if let Some(x) = &v.shape {
        n.push(super::c::c_shape(x, "shape", C));
    }
    for x in &v.ax_id {
        n.push(super::axis_id(x, "axId", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_area_chart(v: &AreaChart, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["grouping", "varyColors", "ser", "dLbls", "dropLines", "axId", "extLst"]);
    if let Some(x) = &v.grouping {
        n.push(super::c::c_grouping(x, "grouping", C));
    }
    if let Some(x) = &v.vary_colors {
        n.push(super::c::c_boolean(x, "varyColors", C));
    }
    for x in &v.ser {
        n.push(super::c::c_area_ser(x, "ser", C));
    }
    if let Some(x) = &v.d_lbls {
        n.push(super::c::c_d_lbls(x, "dLbls", C));
    }
    if let Some(x) = &v.drop_lines {
        n.push(super::c::c_chart_lines(x, "dropLines", C));
    }
    for x in &v.ax_id {
        n.push(super::axis_id(x, "axId", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_area3_d_chart(v: &Area3DChart, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["grouping", "varyColors", "ser", "dLbls", "dropLines", "gapDepth", "axId", "extLst"]);
    if let Some(x) = &v.grouping {
        n.push(super::c::c_grouping(x, "grouping", C));
    }
    if let Some(x) = &v.vary_colors {
        n.push(super::c::c_boolean(x, "varyColors", C));
    }
    for x in &v.ser {
        n.push(super::c::c_area_ser(x, "ser", C));
    }
    if let Some(x) = &v.d_lbls {
        n.push(super::c::c_d_lbls(x, "dLbls", C));
    }
    if let Some(x) = &v.drop_lines {
        n.push(super::c::c_chart_lines(x, "dropLines", C));
    }
    if let Some(x) = &v.gap_depth {
        n.push(super::c::c_gap_amount(x, "gapDepth", C));
    }
    for x in &v.ax_id {
        n.push(super::axis_id(x, "axId", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_pie_chart(v: &PieChart, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["varyColors", "ser", "dLbls", "firstSliceAng", "extLst"]);
    if let Some(x) = &v.vary_colors {
        n.push(super::c::c_boolean(x, "varyColors", C));
    }
    for x in &v.ser {
        n.push(super::c::c_pie_ser(x, "ser", C));
    }
    if let Some(x) = &v.d_lbls {
        n.push(super::c::c_d_lbls(x, "dLbls", C));
    }
    if let Some(x) = &v.first_slice_ang {
        n.push(super::c::c_first_slice_ang(x, "firstSliceAng", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_pie3_d_chart(v: &Pie3DChart, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["varyColors", "ser", "dLbls", "extLst"]);
    if let Some(x) = &v.vary_colors {
        n.push(super::c::c_boolean(x, "varyColors", C));
    }
    for x in &v.ser {
        n.push(super::c::c_pie_ser(x, "ser", C));
    }
    if let Some(x) = &v.d_lbls {
        n.push(super::c::c_d_lbls(x, "dLbls", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_doughnut_chart(v: &DoughnutChart, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["varyColors", "ser", "dLbls", "firstSliceAng", "holeSize", "extLst"]);
    if let Some(x) = &v.vary_colors {
        n.push(super::c::c_boolean(x, "varyColors", C));
    }
    for x in &v.ser {
        n.push(super::c::c_pie_ser(x, "ser", C));
    }
    if let Some(x) = &v.d_lbls {
        n.push(super::c::c_d_lbls(x, "dLbls", C));
    }
    if let Some(x) = &v.first_slice_ang {
        n.push(super::c::c_first_slice_ang(x, "firstSliceAng", C));
    }
    if let Some(x) = &v.hole_size {
        n.push(super::c::c_hole_size(x, "holeSize", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_of_pie_type(v: &OfPieType, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_of_pie_chart(v: &OfPieChart, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["ofPieType", "varyColors", "ser", "dLbls", "gapWidth", "splitType", "splitPos", "custSplit", "secondPieSize", "serLines", "extLst"]);
    if let Some(x) = &v.of_pie_type {
        n.push(super::c::c_of_pie_type(x, "ofPieType", C));
    }
    if let Some(x) = &v.vary_colors {
        n.push(super::c::c_boolean(x, "varyColors", C));
    }
    for x in &v.ser {
        n.push(super::c::c_pie_ser(x, "ser", C));
    }
    if let Some(x) = &v.d_lbls {
        n.push(super::c::c_d_lbls(x, "dLbls", C));
    }
    if let Some(x) = &v.gap_width {
        n.push(super::c::c_gap_amount(x, "gapWidth", C));
    }
    if let Some(x) = &v.split_type {
        n.push(super::c::c_split_type(x, "splitType", C));
    }
    if let Some(x) = &v.split_pos {
        n.push(super::c::c_double(x, "splitPos", C));
    }
    if let Some(x) = &v.cust_split {
        n.push(super::c::c_cust_split(x, "custSplit", C));
    }
    if let Some(x) = &v.second_pie_size {
        n.push(super::c::c_second_pie_size(x, "secondPieSize", C));
    }
    for x in &v.ser_lines {
        n.push(super::c::c_chart_lines(x, "serLines", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_bubble_chart(v: &BubbleChart, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["varyColors", "ser", "dLbls", "bubble3D", "bubbleScale", "showNegBubbles", "sizeRepresents", "axId", "extLst"]);
    if let Some(x) = &v.vary_colors {
        n.push(super::c::c_boolean(x, "varyColors", C));
    }
    for x in &v.ser {
        n.push(super::c::c_bubble_ser(x, "ser", C));
    }
    if let Some(x) = &v.d_lbls {
        n.push(super::c::c_d_lbls(x, "dLbls", C));
    }
    if let Some(x) = &v.bubble3_d {
        n.push(super::c::c_boolean(x, "bubble3D", C));
    }
    if let Some(x) = &v.bubble_scale {
        n.push(super::c::c_bubble_scale(x, "bubbleScale", C));
    }
    if let Some(x) = &v.show_neg_bubbles {
        n.push(super::c::c_boolean(x, "showNegBubbles", C));
    }
    if let Some(x) = &v.size_represents {
        n.push(super::c::c_size_represents(x, "sizeRepresents", C));
    }
    for x in &v.ax_id {
        n.push(super::axis_id(x, "axId", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_band_fmt(v: &BandFmt, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["idx", "spPr"]);
    if let Some(x) = &v.idx {
        n.push(super::c::c_unsigned_int(x, "idx", C));
    }
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(C, "spPr", x));
    }
    n
}

pub(crate) fn c_band_fmts(v: &BandFmts, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["bandFmt"]);
    for x in &v.band_fmt {
        n.push(super::c::c_band_fmt(x, "bandFmt", C));
    }
    n
}

pub(crate) fn c_surface_chart(v: &SurfaceChart, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["wireframe", "ser", "bandFmts", "axId", "extLst"]);
    if let Some(x) = &v.wireframe {
        n.push(super::c::c_boolean(x, "wireframe", C));
    }
    for x in &v.ser {
        n.push(super::c::c_surface_ser(x, "ser", C));
    }
    if let Some(x) = &v.band_fmts {
        n.push(super::c::c_band_fmts(x, "bandFmts", C));
    }
    for x in &v.ax_id {
        n.push(super::axis_id(x, "axId", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_surface3_d_chart(v: &Surface3DChart, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["wireframe", "ser", "bandFmts", "axId", "extLst"]);
    if let Some(x) = &v.wireframe {
        n.push(super::c::c_boolean(x, "wireframe", C));
    }
    for x in &v.ser {
        n.push(super::c::c_surface_ser(x, "ser", C));
    }
    if let Some(x) = &v.band_fmts {
        n.push(super::c::c_band_fmts(x, "bandFmts", C));
    }
    for x in &v.ax_id {
        n.push(super::axis_id(x, "axId", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_ax_pos(v: &AxPos, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_crosses(v: &Crosses, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_cross_between(v: &CrossBetween, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_tick_mark(v: &TickMark, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_tick_lbl_pos(v: &TickLblPos, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_skip(v: &Skip, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_time_unit(v: &TimeUnit, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_axis_unit(v: &AxisUnit, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_built_in_unit(v: &BuiltInUnit, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_picture_format(v: &PictureFormat, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_picture_stack_unit(v: &PictureStackUnit, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_picture_options(v: &PictureOptions, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["applyToFront", "applyToSides", "applyToEnd", "pictureFormat", "pictureStackUnit"]);
    if let Some(x) = &v.apply_to_front {
        n.push(super::c::c_boolean(x, "applyToFront", C));
    }
    if let Some(x) = &v.apply_to_sides {
        n.push(super::c::c_boolean(x, "applyToSides", C));
    }
    if let Some(x) = &v.apply_to_end {
        n.push(super::c::c_boolean(x, "applyToEnd", C));
    }
    if let Some(x) = &v.picture_format {
        n.push(super::c::c_picture_format(x, "pictureFormat", C));
    }
    if let Some(x) = &v.picture_stack_unit {
        n.push(super::c::c_picture_stack_unit(x, "pictureStackUnit", C));
    }
    n
}

pub(crate) fn c_disp_units_lbl(v: &DispUnitsLbl, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["layout", "tx", "spPr", "txPr"]);
    if let Some(x) = &v.layout {
        n.push(super::c::c_layout(x, "layout", C));
    }
    if let Some(x) = &v.tx {
        n.push(super::c::c_tx(x, "tx", C));
    }
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(C, "spPr", x));
    }
    if let Some(x) = &v.tx_pr {
        n.push(N::text_body(C, "txPr", x));
    }
    n
}

pub(crate) fn c_disp_units(v: &DispUnits, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["custUnit", "builtInUnit", "dispUnitsLbl", "extLst"]);
    if let Some(x) = &v.cust_unit {
        n.push(super::c::c_double(x, "custUnit", C));
    }
    if let Some(x) = &v.built_in_unit {
        n.push(super::c::c_built_in_unit(x, "builtInUnit", C));
    }
    if let Some(x) = &v.disp_units_lbl {
        n.push(super::c::c_disp_units_lbl(x, "dispUnitsLbl", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_orientation(v: &Orientation, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_log_base(v: &LogBase, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_scaling(v: &Scaling, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["logBase", "orientation", "max", "min", "extLst"]);
    if let Some(x) = &v.log_base {
        n.push(super::c::c_log_base(x, "logBase", C));
    }
    if let Some(x) = &v.orientation {
        n.push(super::c::c_orientation(x, "orientation", C));
    }
    if let Some(x) = &v.max {
        n.push(super::c::c_double(x, "max", C));
    }
    if let Some(x) = &v.min {
        n.push(super::c::c_double(x, "min", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_lbl_offset(v: &LblOffset, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_cat_ax(v: &CatAx, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["axId", "scaling", "delete", "axPos", "majorGridlines", "minorGridlines", "title", "numFmt", "majorTickMark", "minorTickMark", "tickLblPos", "spPr", "txPr", "crossAx", "crosses", "crossesAt", "auto", "lblAlgn", "lblOffset", "tickLblSkip", "tickMarkSkip", "noMultiLvlLbl", "extLst"]);
    if let Some(x) = &v.ax_id {
        n.push(super::axis_id(x, "axId", C));
    }
    if let Some(x) = &v.scaling {
        n.push(super::c::c_scaling(x, "scaling", C));
    }
    if let Some(x) = &v.delete {
        n.push(super::c::c_boolean(x, "delete", C));
    }
    if let Some(x) = &v.ax_pos {
        n.push(super::c::c_ax_pos(x, "axPos", C));
    }
    if let Some(x) = &v.major_gridlines {
        n.push(super::c::c_chart_lines(x, "majorGridlines", C));
    }
    if let Some(x) = &v.minor_gridlines {
        n.push(super::c::c_chart_lines(x, "minorGridlines", C));
    }
    if let Some(x) = &v.title {
        n.push(super::c::c_title(x, "title", C));
    }
    if let Some(x) = &v.num_fmt {
        n.push(super::c::c_num_fmt(x, "numFmt", C));
    }
    if let Some(x) = &v.major_tick_mark {
        n.push(super::c::c_tick_mark(x, "majorTickMark", C));
    }
    if let Some(x) = &v.minor_tick_mark {
        n.push(super::c::c_tick_mark(x, "minorTickMark", C));
    }
    if let Some(x) = &v.tick_lbl_pos {
        n.push(super::c::c_tick_lbl_pos(x, "tickLblPos", C));
    }
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(C, "spPr", x));
    }
    if let Some(x) = &v.tx_pr {
        n.push(N::text_body(C, "txPr", x));
    }
    if let Some(x) = &v.cross_ax {
        n.push(super::axis_id(x, "crossAx", C));
    }
    if let Some(x) = &v.crosses {
        n.push(super::c::c_crosses(x, "crosses", C));
    }
    if let Some(x) = &v.crosses_at {
        n.push(super::c::c_double(x, "crossesAt", C));
    }
    if let Some(x) = &v.auto {
        n.push(super::c::c_boolean(x, "auto", C));
    }
    if let Some(x) = &v.lbl_algn {
        n.push(super::c::c_lbl_algn(x, "lblAlgn", C));
    }
    if let Some(x) = &v.lbl_offset {
        n.push(super::c::c_lbl_offset(x, "lblOffset", C));
    }
    if let Some(x) = &v.tick_lbl_skip {
        n.push(super::c::c_skip(x, "tickLblSkip", C));
    }
    if let Some(x) = &v.tick_mark_skip {
        n.push(super::c::c_skip(x, "tickMarkSkip", C));
    }
    if let Some(x) = &v.no_multi_lvl_lbl {
        n.push(super::c::c_boolean(x, "noMultiLvlLbl", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_date_ax(v: &DateAx, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["axId", "scaling", "delete", "axPos", "majorGridlines", "minorGridlines", "title", "numFmt", "majorTickMark", "minorTickMark", "tickLblPos", "spPr", "txPr", "crossAx", "crosses", "crossesAt", "auto", "lblOffset", "baseTimeUnit", "majorUnit", "majorTimeUnit", "minorUnit", "minorTimeUnit", "extLst"]);
    if let Some(x) = &v.ax_id {
        n.push(super::axis_id(x, "axId", C));
    }
    if let Some(x) = &v.scaling {
        n.push(super::c::c_scaling(x, "scaling", C));
    }
    if let Some(x) = &v.delete {
        n.push(super::c::c_boolean(x, "delete", C));
    }
    if let Some(x) = &v.ax_pos {
        n.push(super::c::c_ax_pos(x, "axPos", C));
    }
    if let Some(x) = &v.major_gridlines {
        n.push(super::c::c_chart_lines(x, "majorGridlines", C));
    }
    if let Some(x) = &v.minor_gridlines {
        n.push(super::c::c_chart_lines(x, "minorGridlines", C));
    }
    if let Some(x) = &v.title {
        n.push(super::c::c_title(x, "title", C));
    }
    if let Some(x) = &v.num_fmt {
        n.push(super::c::c_num_fmt(x, "numFmt", C));
    }
    if let Some(x) = &v.major_tick_mark {
        n.push(super::c::c_tick_mark(x, "majorTickMark", C));
    }
    if let Some(x) = &v.minor_tick_mark {
        n.push(super::c::c_tick_mark(x, "minorTickMark", C));
    }
    if let Some(x) = &v.tick_lbl_pos {
        n.push(super::c::c_tick_lbl_pos(x, "tickLblPos", C));
    }
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(C, "spPr", x));
    }
    if let Some(x) = &v.tx_pr {
        n.push(N::text_body(C, "txPr", x));
    }
    if let Some(x) = &v.cross_ax {
        n.push(super::axis_id(x, "crossAx", C));
    }
    if let Some(x) = &v.crosses {
        n.push(super::c::c_crosses(x, "crosses", C));
    }
    if let Some(x) = &v.crosses_at {
        n.push(super::c::c_double(x, "crossesAt", C));
    }
    if let Some(x) = &v.auto {
        n.push(super::c::c_boolean(x, "auto", C));
    }
    if let Some(x) = &v.lbl_offset {
        n.push(super::c::c_lbl_offset(x, "lblOffset", C));
    }
    if let Some(x) = &v.base_time_unit {
        n.push(super::c::c_time_unit(x, "baseTimeUnit", C));
    }
    if let Some(x) = &v.major_unit {
        n.push(super::c::c_axis_unit(x, "majorUnit", C));
    }
    if let Some(x) = &v.major_time_unit {
        n.push(super::c::c_time_unit(x, "majorTimeUnit", C));
    }
    if let Some(x) = &v.minor_unit {
        n.push(super::c::c_axis_unit(x, "minorUnit", C));
    }
    if let Some(x) = &v.minor_time_unit {
        n.push(super::c::c_time_unit(x, "minorTimeUnit", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_ser_ax(v: &SerAx, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["axId", "scaling", "delete", "axPos", "majorGridlines", "minorGridlines", "title", "numFmt", "majorTickMark", "minorTickMark", "tickLblPos", "spPr", "txPr", "crossAx", "crosses", "crossesAt", "tickLblSkip", "tickMarkSkip", "extLst"]);
    if let Some(x) = &v.ax_id {
        n.push(super::axis_id(x, "axId", C));
    }
    if let Some(x) = &v.scaling {
        n.push(super::c::c_scaling(x, "scaling", C));
    }
    if let Some(x) = &v.delete {
        n.push(super::c::c_boolean(x, "delete", C));
    }
    if let Some(x) = &v.ax_pos {
        n.push(super::c::c_ax_pos(x, "axPos", C));
    }
    if let Some(x) = &v.major_gridlines {
        n.push(super::c::c_chart_lines(x, "majorGridlines", C));
    }
    if let Some(x) = &v.minor_gridlines {
        n.push(super::c::c_chart_lines(x, "minorGridlines", C));
    }
    if let Some(x) = &v.title {
        n.push(super::c::c_title(x, "title", C));
    }
    if let Some(x) = &v.num_fmt {
        n.push(super::c::c_num_fmt(x, "numFmt", C));
    }
    if let Some(x) = &v.major_tick_mark {
        n.push(super::c::c_tick_mark(x, "majorTickMark", C));
    }
    if let Some(x) = &v.minor_tick_mark {
        n.push(super::c::c_tick_mark(x, "minorTickMark", C));
    }
    if let Some(x) = &v.tick_lbl_pos {
        n.push(super::c::c_tick_lbl_pos(x, "tickLblPos", C));
    }
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(C, "spPr", x));
    }
    if let Some(x) = &v.tx_pr {
        n.push(N::text_body(C, "txPr", x));
    }
    if let Some(x) = &v.cross_ax {
        n.push(super::axis_id(x, "crossAx", C));
    }
    if let Some(x) = &v.crosses {
        n.push(super::c::c_crosses(x, "crosses", C));
    }
    if let Some(x) = &v.crosses_at {
        n.push(super::c::c_double(x, "crossesAt", C));
    }
    if let Some(x) = &v.tick_lbl_skip {
        n.push(super::c::c_skip(x, "tickLblSkip", C));
    }
    if let Some(x) = &v.tick_mark_skip {
        n.push(super::c::c_skip(x, "tickMarkSkip", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_val_ax(v: &ValAx, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["axId", "scaling", "delete", "axPos", "majorGridlines", "minorGridlines", "title", "numFmt", "majorTickMark", "minorTickMark", "tickLblPos", "spPr", "txPr", "crossAx", "crosses", "crossesAt", "crossBetween", "majorUnit", "minorUnit", "dispUnits", "extLst"]);
    if let Some(x) = &v.ax_id {
        n.push(super::axis_id(x, "axId", C));
    }
    if let Some(x) = &v.scaling {
        n.push(super::c::c_scaling(x, "scaling", C));
    }
    if let Some(x) = &v.delete {
        n.push(super::c::c_boolean(x, "delete", C));
    }
    if let Some(x) = &v.ax_pos {
        n.push(super::c::c_ax_pos(x, "axPos", C));
    }
    if let Some(x) = &v.major_gridlines {
        n.push(super::c::c_chart_lines(x, "majorGridlines", C));
    }
    if let Some(x) = &v.minor_gridlines {
        n.push(super::c::c_chart_lines(x, "minorGridlines", C));
    }
    if let Some(x) = &v.title {
        n.push(super::c::c_title(x, "title", C));
    }
    if let Some(x) = &v.num_fmt {
        n.push(super::c::c_num_fmt(x, "numFmt", C));
    }
    if let Some(x) = &v.major_tick_mark {
        n.push(super::c::c_tick_mark(x, "majorTickMark", C));
    }
    if let Some(x) = &v.minor_tick_mark {
        n.push(super::c::c_tick_mark(x, "minorTickMark", C));
    }
    if let Some(x) = &v.tick_lbl_pos {
        n.push(super::c::c_tick_lbl_pos(x, "tickLblPos", C));
    }
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(C, "spPr", x));
    }
    if let Some(x) = &v.tx_pr {
        n.push(N::text_body(C, "txPr", x));
    }
    if let Some(x) = &v.cross_ax {
        n.push(super::axis_id(x, "crossAx", C));
    }
    if let Some(x) = &v.crosses {
        n.push(super::c::c_crosses(x, "crosses", C));
    }
    if let Some(x) = &v.crosses_at {
        n.push(super::c::c_double(x, "crossesAt", C));
    }
    if let Some(x) = &v.cross_between {
        n.push(super::c::c_cross_between(x, "crossBetween", C));
    }
    if let Some(x) = &v.major_unit {
        n.push(super::c::c_axis_unit(x, "majorUnit", C));
    }
    if let Some(x) = &v.minor_unit {
        n.push(super::c::c_axis_unit(x, "minorUnit", C));
    }
    if let Some(x) = &v.disp_units {
        n.push(super::c::c_disp_units(x, "dispUnits", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_plot_area(v: &PlotArea, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["layout", "areaChart", "area3DChart", "lineChart", "line3DChart", "stockChart", "radarChart", "scatterChart", "pieChart", "pie3DChart", "doughnutChart", "barChart", "bar3DChart", "ofPieChart", "surfaceChart", "surface3DChart", "bubbleChart", "valAx", "catAx", "dateAx", "serAx", "dTable", "spPr", "extLst"]);
    if let Some(x) = &v.layout {
        n.push(super::c::c_layout(x, "layout", C));
    }
    for x in &v.charts {
        n.push(match x {
            PlotAreaCharts::AreaChart(x) => super::c::c_area_chart(x, "areaChart", C),
            PlotAreaCharts::Area3DChart(x) => super::c::c_area3_d_chart(x, "area3DChart", C),
            PlotAreaCharts::LineChart(x) => super::c::c_line_chart(x, "lineChart", C),
            PlotAreaCharts::Line3DChart(x) => super::c::c_line3_d_chart(x, "line3DChart", C),
            PlotAreaCharts::StockChart(x) => super::c::c_stock_chart(x, "stockChart", C),
            PlotAreaCharts::RadarChart(x) => super::c::c_radar_chart(x, "radarChart", C),
            PlotAreaCharts::ScatterChart(x) => super::c::c_scatter_chart(x, "scatterChart", C),
            PlotAreaCharts::PieChart(x) => super::c::c_pie_chart(x, "pieChart", C),
            PlotAreaCharts::Pie3DChart(x) => super::c::c_pie3_d_chart(x, "pie3DChart", C),
            PlotAreaCharts::DoughnutChart(x) => super::c::c_doughnut_chart(x, "doughnutChart", C),
            PlotAreaCharts::BarChart(x) => super::c::c_bar_chart(x, "barChart", C),
            PlotAreaCharts::Bar3DChart(x) => super::c::c_bar3_d_chart(x, "bar3DChart", C),
            PlotAreaCharts::OfPieChart(x) => super::c::c_of_pie_chart(x, "ofPieChart", C),
            PlotAreaCharts::SurfaceChart(x) => super::c::c_surface_chart(x, "surfaceChart", C),
            PlotAreaCharts::Surface3DChart(x) => super::c::c_surface3_d_chart(x, "surface3DChart", C),
            PlotAreaCharts::BubbleChart(x) => super::c::c_bubble_chart(x, "bubbleChart", C),
        });
    }
    for x in &v.axes {
        n.push(match x {
            PlotAreaAxes::ValAx(x) => super::c::c_val_ax(x, "valAx", C),
            PlotAreaAxes::CatAx(x) => super::c::c_cat_ax(x, "catAx", C),
            PlotAreaAxes::DateAx(x) => super::c::c_date_ax(x, "dateAx", C),
            PlotAreaAxes::SerAx(x) => super::c::c_ser_ax(x, "serAx", C),
        });
    }
    if let Some(x) = &v.d_table {
        n.push(super::c::c_d_table(x, "dTable", C));
    }
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(C, "spPr", x));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_pivot_fmt(v: &PivotFmt, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["idx", "spPr", "txPr", "marker", "dLbl", "extLst"]);
    if let Some(x) = &v.idx {
        n.push(super::c::c_unsigned_int(x, "idx", C));
    }
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(C, "spPr", x));
    }
    if let Some(x) = &v.tx_pr {
        n.push(N::text_body(C, "txPr", x));
    }
    if let Some(x) = &v.marker {
        n.push(super::c::c_marker(x, "marker", C));
    }
    if let Some(x) = &v.d_lbl {
        n.push(super::c::c_d_lbl(x, "dLbl", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_pivot_fmts(v: &PivotFmts, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["pivotFmt"]);
    for x in &v.pivot_fmt {
        n.push(super::c::c_pivot_fmt(x, "pivotFmt", C));
    }
    n
}

pub(crate) fn c_legend_pos(v: &LegendPos, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_legend_entry(v: &LegendEntry, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["idx", "delete", "txPr", "extLst"]);
    if let Some(x) = &v.idx {
        n.push(super::c::c_unsigned_int(x, "idx", C));
    }
    if let Some(x) = &v.delete {
        n.push(super::c::c_boolean(x, "delete", C));
    }
    if let Some(x) = &v.tx_pr {
        n.push(N::text_body(C, "txPr", x));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_legend(v: &Legend, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["legendPos", "legendEntry", "layout", "overlay", "spPr", "txPr", "extLst"]);
    if let Some(x) = &v.legend_pos {
        n.push(super::c::c_legend_pos(x, "legendPos", C));
    }
    for x in &v.legend_entry {
        n.push(super::c::c_legend_entry(x, "legendEntry", C));
    }
    if let Some(x) = &v.layout {
        n.push(super::c::c_layout(x, "layout", C));
    }
    if let Some(x) = &v.overlay {
        n.push(super::c::c_boolean(x, "overlay", C));
    }
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(C, "spPr", x));
    }
    if let Some(x) = &v.tx_pr {
        n.push(N::text_body(C, "txPr", x));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_disp_blanks_as(v: &DispBlanksAs, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_chart(v: &Chart, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["title", "autoTitleDeleted", "pivotFmts", "view3D", "floor", "sideWall", "backWall", "plotArea", "legend", "plotVisOnly", "dispBlanksAs", "showDLblsOverMax", "extLst"]);
    if let Some(x) = &v.title {
        n.push(super::c::c_title(x, "title", C));
    }
    if let Some(x) = &v.auto_title_deleted {
        n.push(super::c::c_boolean(x, "autoTitleDeleted", C));
    }
    if let Some(x) = &v.pivot_fmts {
        n.push(super::c::c_pivot_fmts(x, "pivotFmts", C));
    }
    if let Some(x) = &v.view3_d {
        n.push(super::c::c_view3_d(x, "view3D", C));
    }
    if let Some(x) = &v.floor {
        n.push(super::c::c_surface(x, "floor", C));
    }
    if let Some(x) = &v.side_wall {
        n.push(super::c::c_surface(x, "sideWall", C));
    }
    if let Some(x) = &v.back_wall {
        n.push(super::c::c_surface(x, "backWall", C));
    }
    if let Some(x) = &v.plot_area {
        n.push(super::c::c_plot_area(x, "plotArea", C));
    }
    if let Some(x) = &v.legend {
        n.push(super::c::c_legend(x, "legend", C));
    }
    if let Some(x) = &v.plot_vis_only {
        n.push(super::c::c_boolean(x, "plotVisOnly", C));
    }
    if let Some(x) = &v.disp_blanks_as {
        n.push(super::c::c_disp_blanks_as(x, "dispBlanksAs", C));
    }
    if let Some(x) = &v.show_d_lbls_over_max {
        n.push(super::c::c_boolean(x, "showDLblsOverMax", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_style(v: &Style, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("val", v.val.as_ref());
    n
}

pub(crate) fn c_pivot_source(v: &PivotSource, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["name", "fmtId", "extLst"]);
    if let Some(x) = &v.name {
        n.push(N::text_element(C, "name", x));
    }
    if let Some(x) = &v.fmt_id {
        n.push(super::c::c_unsigned_int(x, "fmtId", C));
    }
    for x in &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}

pub(crate) fn c_protection(v: &Protection, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["chartObject", "data", "formatting", "selection", "userInterface"]);
    if let Some(x) = &v.chart_object {
        n.push(super::c::c_boolean(x, "chartObject", C));
    }
    if let Some(x) = &v.data {
        n.push(super::c::c_boolean(x, "data", C));
    }
    if let Some(x) = &v.formatting {
        n.push(super::c::c_boolean(x, "formatting", C));
    }
    if let Some(x) = &v.selection {
        n.push(super::c::c_boolean(x, "selection", C));
    }
    if let Some(x) = &v.user_interface {
        n.push(super::c::c_boolean(x, "userInterface", C));
    }
    n
}

pub(crate) fn c_header_footer(v: &HeaderFooter, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["oddHeader", "oddFooter", "evenHeader", "evenFooter", "firstHeader", "firstFooter"]);
    n.attr("alignWithMargins", v.align_with_margins.as_ref());
    n.attr("differentOddEven", v.different_odd_even.as_ref());
    n.attr("differentFirst", v.different_first.as_ref());
    if let Some(x) = &v.odd_header {
        n.push(N::text_element(C, "oddHeader", x));
    }
    if let Some(x) = &v.odd_footer {
        n.push(N::text_element(C, "oddFooter", x));
    }
    if let Some(x) = &v.even_header {
        n.push(N::text_element(C, "evenHeader", x));
    }
    if let Some(x) = &v.even_footer {
        n.push(N::text_element(C, "evenFooter", x));
    }
    if let Some(x) = &v.first_header {
        n.push(N::text_element(C, "firstHeader", x));
    }
    if let Some(x) = &v.first_footer {
        n.push(N::text_element(C, "firstFooter", x));
    }
    n
}

pub(crate) fn c_page_margins(v: &PageMargins, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("l", v.l.as_ref());
    n.attr("r", v.r.as_ref());
    n.attr("t", v.t.as_ref());
    n.attr("b", v.b.as_ref());
    n.attr("header", v.header.as_ref());
    n.attr("footer", v.footer.as_ref());
    n
}

pub(crate) fn c_external_data(v: &ExternalData, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["autoUpdate"]);
    n.rel_attr("id", v.id.as_ref());
    if let Some(x) = &v.auto_update {
        n.push(super::c::c_boolean(x, "autoUpdate", C));
    }
    n
}

pub(crate) fn c_page_setup(v: &PageSetup, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &[]);
    n.attr("paperSize", v.paper_size.as_ref());
    n.attr("paperHeight", v.paper_height.as_ref());
    n.attr("paperWidth", v.paper_width.as_ref());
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

pub(crate) fn c_print_settings(v: &PrintSettings, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["headerFooter", "pageMargins", "pageSetup", "legacyDrawingHF"]);
    if let Some(x) = &v.header_footer {
        n.push(super::c::c_header_footer(x, "headerFooter", C));
    }
    if let Some(x) = &v.page_margins {
        n.push(super::c::c_page_margins(x, "pageMargins", C));
    }
    if let Some(x) = &v.page_setup {
        n.push(super::c::c_page_setup(x, "pageSetup", C));
    }
    if let Some(x) = &v.legacy_drawing_hf {
        n.push(super::c::c_rel_id(x, "legacyDrawingHF", C));
    }
    n
}

pub(crate) fn c_chart_space(v: &ChartSpace, name: &'static str, space: Space) -> N {
    let mut n = N::new(space, name, &["date1904", "lang", "roundedCorners", "AlternateContent", "style", "clrMapOvr", "pivotSource", "protection", "chart", "spPr", "txPr", "externalData", "printSettings", "userShapes", "extLst"]);
    if let Some(x) = &v.date1904 {
        n.push(super::c::c_boolean(x, "date1904", C));
    }
    if let Some(x) = &v.lang {
        n.push(super::c::c_text_language_id(x, "lang", C));
    }
    if let Some(x) = &v.rounded_corners {
        n.push(super::c::c_boolean(x, "roundedCorners", C));
    }
    if let Some(x) = &v.alternate_style {
        n.push(super::alternate_style(x));
    }
    if let Some(x) = &v.style {
        n.push(super::c::c_style(x, "style", C));
    }
    if let Some(x) = &v.clr_map_ovr {
        n.push(N::retained(x));
    }
    if let Some(x) = &v.pivot_source {
        n.push(super::c::c_pivot_source(x, "pivotSource", C));
    }
    if let Some(x) = &v.protection {
        n.push(super::c::c_protection(x, "protection", C));
    }
    if let Some(x) = &v.chart {
        n.push(super::c::c_chart(x, "chart", C));
    }
    if let Some(x) = &v.sp_pr {
        n.push(N::shape(C, "spPr", x));
    }
    if let Some(x) = &v.tx_pr {
        n.push(N::text_body(C, "txPr", x));
    }
    if let Some(x) = &v.external_data {
        n.push(super::c::c_external_data(x, "externalData", C));
    }
    if let Some(x) = &v.print_settings {
        n.push(super::c::c_print_settings(x, "printSettings", C));
    }
    if let Some(x) = &v.user_shapes {
        n.push(super::c::c_rel_id(x, "userShapes", C));
    }
    if let Some(x) = &v.ext_lst {
        n.push(super::c::c_extension_list(x, "extLst", C));
    }
    n
}
