// Generated once from the schema by a tool that is not in this repository. Edit by hand, with care.
//! Read `diagram` from a tree, element by element.

use crate::diagram::prelude::*;
use misty_slides_model::diagram::schema as m;

/// `dgm:`.
pub const NS_DGM: &[&str] = &[
    "http://schemas.openxmlformats.org/drawingml/2006/diagram",
    "http://purl.oclc.org/ooxml/drawingml/diagram",
];

/// `dsp:`.
pub const NS_DSP: &[&str] = &["http://schemas.microsoft.com/office/drawing/2008/diagram"];

/// `dgm14:`.
pub const NS_DGM14: &[&str] = &["http://schemas.microsoft.com/office/drawing/2010/diagram"];

/// `dgm1611:`.
pub const NS_DGM1611: &[&str] = &["http://schemas.microsoft.com/office/drawing/2016/11/diagram"];

/// `dgm1612:`.
pub const NS_DGM1612: &[&str] = &["http://schemas.microsoft.com/office/drawing/2016/12/diagram"];

/// What `ST_AxisTypes` admits, on the attributes that hold it.
pub(crate) fn member_st_axis_types(attribute: &str, value: &str) -> bool {
    (attribute == "axis")
        && (matches!(
            value,
            "ancst"
                | "ancstOrSelf"
                | "ch"
                | "des"
                | "desOrSelf"
                | "follow"
                | "followSib"
                | "none"
                | "par"
                | "preced"
                | "precedSib"
                | "root"
                | "self"
        ))
}

/// What `ST_ElementTypes` admits, on the attributes that hold it.
pub(crate) fn member_st_element_types(attribute: &str, value: &str) -> bool {
    (attribute == "ptType")
        && (matches!(
            value,
            "all"
                | "asst"
                | "doc"
                | "node"
                | "nonAsst"
                | "nonNorm"
                | "norm"
                | "parTrans"
                | "pres"
                | "sibTrans"
        ))
}

/// What `ST_FunctionArgument` admits, on the attributes that hold it.
pub(crate) fn member_st_function_argument(attribute: &str, value: &str) -> bool {
    (attribute == "arg")
        && (matches!(
            value,
            "animLvl"
                | "animOne"
                | "bulEnabled"
                | "chMax"
                | "chPref"
                | "dir"
                | "hierBranch"
                | "none"
                | "orgChart"
                | "resizeHandles"
        ))
}

/// What `ST_FunctionValue` admits, on the attributes that hold it.
pub(crate) fn member_st_function_value(attribute: &str, value: &str) -> bool {
    (attribute == "val")
        && (matches!(
            value,
            "branch"
                | "ctr"
                | "exact"
                | "hang"
                | "init"
                | "l"
                | "lvl"
                | "none"
                | "norm"
                | "one"
                | "r"
                | "rel"
                | "rev"
                | "std"
        ) || bool::parse_lexical(value).is_some()
            || i32::parse_lexical(value).is_some())
}

/// What `ST_LayoutShapeType` admits, on the attributes that hold it.
#[allow(clippy::overly_complex_bool_expr)] // A free member admits any value; the schema's own stay named, so each can be seen here.
pub(crate) fn member_st_layout_shape_type(attribute: &str, value: &str) -> bool {
    (attribute == "type") && (matches!(value, "conn" | "none") || true)
}

/// What `ST_ModelId` admits, on the attributes that hold it.
pub(crate) fn member_st_model_id(attribute: &str, _value: &str) -> bool {
    attribute == "cxnId"
        || attribute == "destId"
        || attribute == "modelId"
        || attribute == "parTransId"
        || attribute == "presAssocID"
        || attribute == "sibTransId"
        || attribute == "srcId"
}

/// What `ST_ParameterVal` admits, on the attributes that hold it.
#[allow(clippy::overly_complex_bool_expr)] // A free member admits any value; the schema's own stay named, so each can be seen here.
pub(crate) fn member_st_parameter_val(attribute: &str, value: &str) -> bool {
    (attribute == "val")
        && (matches!(
            value,
            "1D" | "2D"
                | "aft"
                | "alongPath"
                | "arr"
                | "auto"
                | "b"
                | "bCtr"
                | "bCtrCh"
                | "bCtrDes"
                | "bL"
                | "bR"
                | "bal"
                | "bef"
                | "beg"
                | "bend"
                | "col"
                | "ctr"
                | "curve"
                | "cust"
                | "def"
                | "end"
                | "endCnv"
                | "fNode"
                | "fixed"
                | "fromB"
                | "fromL"
                | "fromR"
                | "fromT"
                | "grav"
                | "horz"
                | "l"
                | "lB"
                | "lCtrCh"
                | "lCtrDes"
                | "lT"
                | "longCurve"
                | "mid"
                | "midL"
                | "midR"
                | "noArr"
                | "node"
                | "none"
                | "off"
                | "r"
                | "rB"
                | "rCtrCh"
                | "rCtrDes"
                | "rT"
                | "radial"
                | "revDir"
                | "row"
                | "sameDir"
                | "stack"
                | "step"
                | "stra"
                | "t"
                | "tCtr"
                | "tCtrCh"
                | "tCtrDes"
                | "tL"
                | "tR"
                | "trans"
                | "upr"
                | "vert"
        ) || true)
}

/// What `ST_PrSetCustVal` admits, on the attributes that hold it.
pub(crate) fn member_st_pr_set_cust_val(attribute: &str, _value: &str) -> bool {
    attribute == "custLinFactNeighborX"
        || attribute == "custLinFactNeighborY"
        || attribute == "custLinFactX"
        || attribute == "custLinFactY"
        || attribute == "custRadScaleInc"
        || attribute == "custRadScaleRad"
        || attribute == "custScaleX"
        || attribute == "custScaleY"
}

pub(crate) fn read_ct_name(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::CTName> {
    c.enter()?;
    let mut e = el.clone();
    let out = m::CTName {
        lang: c.attr(&mut e, "lang")?,
        val: c.attr_required(&mut e, "val")?,
    };
    c.finish(&e);
    for child in c.children(&e)? {
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_ct_description(
    c: &mut SchemaReader<'_, '_>,
    el: &Elem,
) -> Res<m::CTDescription> {
    c.enter()?;
    let mut e = el.clone();
    let out = m::CTDescription {
        lang: c.attr(&mut e, "lang")?,
        val: c.attr_required(&mut e, "val")?,
    };
    c.finish(&e);
    for child in c.children(&e)? {
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_ct_category(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::CTCategory> {
    c.enter()?;
    let mut e = el.clone();
    let out = m::CTCategory {
        type_: c.attr_required(&mut e, "type")?,
        pri: c.attr_required(&mut e, "pri")?,
    };
    c.finish(&e);
    for child in c.children(&e)? {
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_ct_categories(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::CTCategories> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::CTCategories::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_DGM) && child.local == "cat" {
            out.items
                .push(m::CTCategoriesItem::Cat(Box::new(read_ct_category(
                    c, &child,
                )?)));
            continue;
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_colors(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::Colors> {
    c.enter()?;
    let mut e = el.clone();
    let mut out = m::Colors {
        meth: c.attr(&mut e, "meth")?,
        hue_dir: c.attr(&mut e, "hueDir")?,
        ..Default::default()
    };
    c.finish(&e);
    for child in c.children(&e)? {
        if is_color(c, &child) {
            if let Some(v) = read_color_item(c, &child)? {
                out.colors.push(v);
            }
            continue;
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_ct_style_label(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::CTStyleLabel> {
    c.enter()?;
    let mut e = el.clone();
    let mut out = m::CTStyleLabel {
        name: c.attr_required(&mut e, "name")?,
        ..Default::default()
    };
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_DGM) {
            match child.local.as_str() {
                "fillClrLst" => {
                    if out.fill_clr_lst.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.fill_clr_lst = Some(Box::new(read_colors(c, &child)?));
                    }
                    continue;
                }
                "linClrLst" => {
                    if out.lin_clr_lst.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.lin_clr_lst = Some(Box::new(read_colors(c, &child)?));
                    }
                    continue;
                }
                "effectClrLst" => {
                    if out.effect_clr_lst.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.effect_clr_lst = Some(Box::new(read_colors(c, &child)?));
                    }
                    continue;
                }
                "txLinClrLst" => {
                    if out.tx_lin_clr_lst.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.tx_lin_clr_lst = Some(Box::new(read_colors(c, &child)?));
                    }
                    continue;
                }
                "txFillClrLst" => {
                    if out.tx_fill_clr_lst.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.tx_fill_clr_lst = Some(Box::new(read_colors(c, &child)?));
                    }
                    continue;
                }
                "txEffectClrLst" => {
                    if out.tx_effect_clr_lst.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.tx_effect_clr_lst = Some(Box::new(read_colors(c, &child)?));
                    }
                    continue;
                }
                "extLst" => {
                    if out.ext_lst.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.ext_lst = Some(Box::new(read_ext_lst(c, &child)?));
                    }
                    continue;
                }
                _ => {}
            }
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_color_transform(
    c: &mut SchemaReader<'_, '_>,
    el: &Elem,
) -> Res<m::ColorTransform> {
    c.enter()?;
    let mut e = el.clone();
    let mut out = m::ColorTransform {
        unique_id: c.attr(&mut e, "uniqueId")?,
        min_ver: c.attr(&mut e, "minVer")?,
        ..Default::default()
    };
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_DGM) {
            match child.local.as_str() {
                "title" => {
                    out.title.push(read_ct_name(c, &child)?);
                    continue;
                }
                "desc" => {
                    out.desc.push(read_ct_description(c, &child)?);
                    continue;
                }
                "catLst" => {
                    if out.cat_lst.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.cat_lst = Some(Box::new(read_ct_categories(c, &child)?));
                    }
                    continue;
                }
                "styleLbl" => {
                    out.style_lbl.push(read_ct_style_label(c, &child)?);
                    continue;
                }
                "extLst" => {
                    if out.ext_lst.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.ext_lst = Some(Box::new(read_ext_lst(c, &child)?));
                    }
                    continue;
                }
                _ => {}
            }
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_color_transform_header(
    c: &mut SchemaReader<'_, '_>,
    el: &Elem,
) -> Res<m::ColorTransformHeader> {
    c.enter()?;
    let mut e = el.clone();
    let mut out = m::ColorTransformHeader {
        unique_id: c.attr_required(&mut e, "uniqueId")?,
        min_ver: c.attr(&mut e, "minVer")?,
        res_id: c.attr(&mut e, "resId")?,
        ..Default::default()
    };
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_DGM) {
            match child.local.as_str() {
                "title" => {
                    out.title.push(read_ct_name(c, &child)?);
                    continue;
                }
                "desc" => {
                    out.desc.push(read_ct_description(c, &child)?);
                    continue;
                }
                "catLst" => {
                    if out.cat_lst.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.cat_lst = Some(Box::new(read_ct_categories(c, &child)?));
                    }
                    continue;
                }
                "extLst" => {
                    if out.ext_lst.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.ext_lst = Some(Box::new(read_ext_lst(c, &child)?));
                    }
                    continue;
                }
                _ => {}
            }
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_color_transform_header_lst(
    c: &mut SchemaReader<'_, '_>,
    el: &Elem,
) -> Res<m::ColorTransformHeaderLst> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::ColorTransformHeaderLst::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_DGM) && child.local == "colorsDefHdr" {
            out.colors_def_hdr
                .push(read_color_transform_header(c, &child)?);
            continue;
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_pt(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::Pt> {
    c.charge(GraphicBound::Points)?;
    c.enter()?;
    let mut e = el.clone();
    let mut out = m::Pt {
        model_id: c.attr_member(&mut e, "modelId", true, member_st_model_id)?,
        type_: c.attr(&mut e, "type")?,
        cxn_id: c.attr_member(&mut e, "cxnId", false, member_st_model_id)?,
        ..Default::default()
    };
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_DGM) {
            match child.local.as_str() {
                "prSet" => {
                    if out.pr_set.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.pr_set = Some(Box::new(read_elem_prop_set(c, &child)?));
                    }
                    continue;
                }
                "spPr" => {
                    if out.sp_pr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.sp_pr = Some(Box::new(read_sp_pr(c, &child)?));
                    }
                    continue;
                }
                "t" => {
                    if out.t.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.t = Some(Box::new(read_text_body(c, &child)?));
                    }
                    continue;
                }
                "extLst" => {
                    if out.ext_lst.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.ext_lst = Some(Box::new(read_ext_lst(c, &child)?));
                    }
                    continue;
                }
                _ => {}
            }
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_pt_list(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::PtList> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::PtList::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_DGM) && child.local == "pt" {
            out.pt.push(read_pt(c, &child)?);
            continue;
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_cxn(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::Cxn> {
    c.charge(GraphicBound::Connections)?;
    c.enter()?;
    let mut e = el.clone();
    let mut out = m::Cxn {
        model_id: c.attr_member(&mut e, "modelId", true, member_st_model_id)?,
        type_: c.attr(&mut e, "type")?,
        src_id: c.attr_member(&mut e, "srcId", true, member_st_model_id)?,
        dest_id: c.attr_member(&mut e, "destId", true, member_st_model_id)?,
        src_ord: c.attr_required(&mut e, "srcOrd")?,
        dest_ord: c.attr_required(&mut e, "destOrd")?,
        par_trans_id: c.attr_member(&mut e, "parTransId", false, member_st_model_id)?,
        sib_trans_id: c.attr_member(&mut e, "sibTransId", false, member_st_model_id)?,
        pres_id: c.attr(&mut e, "presId")?,
        ..Default::default()
    };
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_DGM) && child.local == "extLst" {
            if out.ext_lst.is_some() {
                c.duplicate(&child);
            } else {
                out.ext_lst = Some(Box::new(read_ext_lst(c, &child)?));
            }
            continue;
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_cxn_list(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::CxnList> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::CxnList::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_DGM) && child.local == "cxn" {
            out.cxn.push(read_cxn(c, &child)?);
            continue;
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_data_model(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::DataModel> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::DataModel::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_DGM) {
            match child.local.as_str() {
                "ptLst" => {
                    if out.pt_lst.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.pt_lst = Some(Box::new(read_pt_list(c, &child)?));
                    }
                    continue;
                }
                "cxnLst" => {
                    if out.cxn_lst.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.cxn_lst = Some(Box::new(read_cxn_list(c, &child)?));
                    }
                    continue;
                }
                "bg" => {
                    if out.bg.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.bg = Some(Box::new(read_formatting(c, &child)?));
                    }
                    continue;
                }
                "whole" => {
                    if out.whole.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.whole = Some(Box::new(read_formatting(c, &child)?));
                    }
                    continue;
                }
                "extLst" => {
                    if out.ext_lst.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.ext_lst = Some(Box::new(read_ext_lst(c, &child)?));
                    }
                    continue;
                }
                _ => {}
            }
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_constraint(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::Constraint> {
    c.enter()?;
    let mut e = el.clone();
    let mut out = m::Constraint {
        type_: c.attr_required(&mut e, "type")?,
        for_: c.attr(&mut e, "for")?,
        for_name: c.attr(&mut e, "forName")?,
        pt_type: c.attr(&mut e, "ptType")?,
        ref_type: c.attr(&mut e, "refType")?,
        ref_for: c.attr(&mut e, "refFor")?,
        ref_for_name: c.attr(&mut e, "refForName")?,
        ref_pt_type: c.attr(&mut e, "refPtType")?,
        op: c.attr(&mut e, "op")?,
        val: c.attr(&mut e, "val")?,
        fact: c.attr(&mut e, "fact")?,
        ..Default::default()
    };
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_DGM) && child.local == "extLst" {
            if out.ext_lst.is_some() {
                c.duplicate(&child);
            } else {
                out.ext_lst = Some(Box::new(read_ext_lst(c, &child)?));
            }
            continue;
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_constraints(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::Constraints> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::Constraints::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_DGM) && child.local == "constr" {
            out.constr.push(read_constraint(c, &child)?);
            continue;
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_numeric_rule(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::NumericRule> {
    c.enter()?;
    let mut e = el.clone();
    let mut out = m::NumericRule {
        type_: c.attr_required(&mut e, "type")?,
        for_: c.attr(&mut e, "for")?,
        for_name: c.attr(&mut e, "forName")?,
        pt_type: c.attr(&mut e, "ptType")?,
        val: c.attr(&mut e, "val")?,
        fact: c.attr(&mut e, "fact")?,
        max: c.attr(&mut e, "max")?,
        ..Default::default()
    };
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_DGM) && child.local == "extLst" {
            if out.ext_lst.is_some() {
                c.duplicate(&child);
            } else {
                out.ext_lst = Some(Box::new(read_ext_lst(c, &child)?));
            }
            continue;
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_rules(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::Rules> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::Rules::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_DGM) && child.local == "rule" {
            out.rule.push(read_numeric_rule(c, &child)?);
            continue;
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_presentation_of(
    c: &mut SchemaReader<'_, '_>,
    el: &Elem,
) -> Res<m::PresentationOf> {
    c.enter()?;
    let mut e = el.clone();
    let mut out = m::PresentationOf {
        axis: c.attr_member(&mut e, "axis", false, member_st_axis_types)?,
        pt_type: c.attr_member(&mut e, "ptType", false, member_st_element_types)?,
        hide_last_trans: c.attr(&mut e, "hideLastTrans")?,
        st: c.attr(&mut e, "st")?,
        cnt: c.attr(&mut e, "cnt")?,
        step: c.attr(&mut e, "step")?,
        ..Default::default()
    };
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_DGM) && child.local == "extLst" {
            if out.ext_lst.is_some() {
                c.duplicate(&child);
            } else {
                out.ext_lst = Some(Box::new(read_ext_lst(c, &child)?));
            }
            continue;
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_adj(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::Adj> {
    c.enter()?;
    let mut e = el.clone();
    let out = m::Adj {
        idx: c.attr_range(&mut e, "idx", true, 1..)?,
        val: c.attr_required(&mut e, "val")?,
    };
    c.finish(&e);
    for child in c.children(&e)? {
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_adj_lst(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::AdjLst> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::AdjLst::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_DGM) && child.local == "adj" {
            out.adj.push(read_adj(c, &child)?);
            continue;
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_shape(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::Shape> {
    c.enter()?;
    let mut e = el.clone();
    let mut out = m::Shape {
        rot: c.attr(&mut e, "rot")?,
        type_: c.attr_member(&mut e, "type", false, member_st_layout_shape_type)?,
        blip: c.rel_attr(&mut e, "blip"),
        z_order_off: c.attr(&mut e, "zOrderOff")?,
        hide_geom: c.attr(&mut e, "hideGeom")?,
        lk_tx_entry: c.attr(&mut e, "lkTxEntry")?,
        blip_phldr: c.attr(&mut e, "blipPhldr")?,
        ..Default::default()
    };
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_DGM) {
            match child.local.as_str() {
                "adjLst" => {
                    if out.adj_lst.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.adj_lst = Some(Box::new(read_adj_lst(c, &child)?));
                    }
                    continue;
                }
                "extLst" => {
                    if out.ext_lst.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.ext_lst = Some(Box::new(read_ext_lst(c, &child)?));
                    }
                    continue;
                }
                _ => {}
            }
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_parameter(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::Parameter> {
    c.enter()?;
    let mut e = el.clone();
    let out = m::Parameter {
        type_: c.attr_required(&mut e, "type")?,
        val: c.attr_member(&mut e, "val", true, member_st_parameter_val)?,
    };
    c.finish(&e);
    for child in c.children(&e)? {
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_algorithm(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::Algorithm> {
    c.enter()?;
    let mut e = el.clone();
    let mut out = m::Algorithm {
        type_: c.attr_required(&mut e, "type")?,
        rev: c.attr(&mut e, "rev")?,
        ..Default::default()
    };
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_DGM) {
            match child.local.as_str() {
                "param" => {
                    out.param.push(read_parameter(c, &child)?);
                    continue;
                }
                "extLst" => {
                    if out.ext_lst.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.ext_lst = Some(Box::new(read_ext_lst(c, &child)?));
                    }
                    continue;
                }
                _ => {}
            }
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_layout_node(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::LayoutNode> {
    c.charge(GraphicBound::LayoutNodes)?;
    c.enter()?;
    let mut e = el.clone();
    let mut out = m::LayoutNode {
        name: c.attr(&mut e, "name")?,
        style_lbl: c.attr(&mut e, "styleLbl")?,
        ch_order: c.attr(&mut e, "chOrder")?,
        move_with: c.attr(&mut e, "moveWith")?,
        ..Default::default()
    };
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_DGM) {
            match child.local.as_str() {
                "alg" => {
                    out.items
                        .push(m::LayoutNodeItem::Alg(Box::new(read_algorithm(c, &child)?)));
                    continue;
                }
                "shape" => {
                    out.items
                        .push(m::LayoutNodeItem::Shape(Box::new(read_shape(c, &child)?)));
                    continue;
                }
                "presOf" => {
                    out.items
                        .push(m::LayoutNodeItem::PresOf(Box::new(read_presentation_of(
                            c, &child,
                        )?)));
                    continue;
                }
                "constrLst" => {
                    out.items
                        .push(m::LayoutNodeItem::ConstrLst(Box::new(read_constraints(
                            c, &child,
                        )?)));
                    continue;
                }
                "ruleLst" => {
                    out.items
                        .push(m::LayoutNodeItem::RuleLst(Box::new(read_rules(c, &child)?)));
                    continue;
                }
                "varLst" => {
                    out.items.push(m::LayoutNodeItem::VarLst(Box::new(
                        read_layout_variable_property_set(c, &child)?,
                    )));
                    continue;
                }
                "forEach" => {
                    out.items
                        .push(m::LayoutNodeItem::ForEach(Box::new(read_for_each(
                            c, &child,
                        )?)));
                    continue;
                }
                "layoutNode" => {
                    out.items
                        .push(m::LayoutNodeItem::LayoutNode(Box::new(read_layout_node(
                            c, &child,
                        )?)));
                    continue;
                }
                "choose" => {
                    out.items
                        .push(m::LayoutNodeItem::Choose(Box::new(read_choose(c, &child)?)));
                    continue;
                }
                "extLst" => {
                    out.items
                        .push(m::LayoutNodeItem::ExtLst(Box::new(read_ext_lst(
                            c, &child,
                        )?)));
                    continue;
                }
                _ => {}
            }
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_for_each(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::ForEach> {
    c.enter()?;
    let mut e = el.clone();
    let mut out = m::ForEach {
        name: c.attr(&mut e, "name")?,
        ref_: c.attr(&mut e, "ref")?,
        axis: c.attr_member(&mut e, "axis", false, member_st_axis_types)?,
        pt_type: c.attr_member(&mut e, "ptType", false, member_st_element_types)?,
        hide_last_trans: c.attr(&mut e, "hideLastTrans")?,
        st: c.attr(&mut e, "st")?,
        cnt: c.attr(&mut e, "cnt")?,
        step: c.attr(&mut e, "step")?,
        ..Default::default()
    };
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_DGM) {
            match child.local.as_str() {
                "alg" => {
                    out.items
                        .push(m::ForEachItem::Alg(Box::new(read_algorithm(c, &child)?)));
                    continue;
                }
                "shape" => {
                    out.items
                        .push(m::ForEachItem::Shape(Box::new(read_shape(c, &child)?)));
                    continue;
                }
                "presOf" => {
                    out.items
                        .push(m::ForEachItem::PresOf(Box::new(read_presentation_of(
                            c, &child,
                        )?)));
                    continue;
                }
                "constrLst" => {
                    out.items
                        .push(m::ForEachItem::ConstrLst(Box::new(read_constraints(
                            c, &child,
                        )?)));
                    continue;
                }
                "ruleLst" => {
                    out.items
                        .push(m::ForEachItem::RuleLst(Box::new(read_rules(c, &child)?)));
                    continue;
                }
                "forEach" => {
                    out.items
                        .push(m::ForEachItem::ForEach(Box::new(read_for_each(c, &child)?)));
                    continue;
                }
                "layoutNode" => {
                    out.items
                        .push(m::ForEachItem::LayoutNode(Box::new(read_layout_node(
                            c, &child,
                        )?)));
                    continue;
                }
                "choose" => {
                    out.items
                        .push(m::ForEachItem::Choose(Box::new(read_choose(c, &child)?)));
                    continue;
                }
                "extLst" => {
                    out.items
                        .push(m::ForEachItem::ExtLst(Box::new(read_ext_lst(c, &child)?)));
                    continue;
                }
                _ => {}
            }
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_when(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::When> {
    c.enter()?;
    let mut e = el.clone();
    let mut out = m::When {
        name: c.attr(&mut e, "name")?,
        axis: c.attr_member(&mut e, "axis", false, member_st_axis_types)?,
        pt_type: c.attr_member(&mut e, "ptType", false, member_st_element_types)?,
        hide_last_trans: c.attr(&mut e, "hideLastTrans")?,
        st: c.attr(&mut e, "st")?,
        cnt: c.attr(&mut e, "cnt")?,
        step: c.attr(&mut e, "step")?,
        func: c.attr_required(&mut e, "func")?,
        arg: c.attr_member(&mut e, "arg", false, member_st_function_argument)?,
        op: c.attr_required(&mut e, "op")?,
        val: c.attr_member(&mut e, "val", true, member_st_function_value)?,
        ..Default::default()
    };
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_DGM) {
            match child.local.as_str() {
                "alg" => {
                    out.items
                        .push(m::WhenItem::Alg(Box::new(read_algorithm(c, &child)?)));
                    continue;
                }
                "shape" => {
                    out.items
                        .push(m::WhenItem::Shape(Box::new(read_shape(c, &child)?)));
                    continue;
                }
                "presOf" => {
                    out.items
                        .push(m::WhenItem::PresOf(Box::new(read_presentation_of(
                            c, &child,
                        )?)));
                    continue;
                }
                "constrLst" => {
                    out.items
                        .push(m::WhenItem::ConstrLst(Box::new(read_constraints(
                            c, &child,
                        )?)));
                    continue;
                }
                "ruleLst" => {
                    out.items
                        .push(m::WhenItem::RuleLst(Box::new(read_rules(c, &child)?)));
                    continue;
                }
                "forEach" => {
                    out.items
                        .push(m::WhenItem::ForEach(Box::new(read_for_each(c, &child)?)));
                    continue;
                }
                "layoutNode" => {
                    out.items
                        .push(m::WhenItem::LayoutNode(Box::new(read_layout_node(
                            c, &child,
                        )?)));
                    continue;
                }
                "choose" => {
                    out.items
                        .push(m::WhenItem::Choose(Box::new(read_choose(c, &child)?)));
                    continue;
                }
                "extLst" => {
                    out.items
                        .push(m::WhenItem::ExtLst(Box::new(read_ext_lst(c, &child)?)));
                    continue;
                }
                _ => {}
            }
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_otherwise(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::Otherwise> {
    c.enter()?;
    let mut e = el.clone();
    let mut out = m::Otherwise {
        name: c.attr(&mut e, "name")?,
        ..Default::default()
    };
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_DGM) {
            match child.local.as_str() {
                "alg" => {
                    out.items
                        .push(m::OtherwiseItem::Alg(Box::new(read_algorithm(c, &child)?)));
                    continue;
                }
                "shape" => {
                    out.items
                        .push(m::OtherwiseItem::Shape(Box::new(read_shape(c, &child)?)));
                    continue;
                }
                "presOf" => {
                    out.items
                        .push(m::OtherwiseItem::PresOf(Box::new(read_presentation_of(
                            c, &child,
                        )?)));
                    continue;
                }
                "constrLst" => {
                    out.items
                        .push(m::OtherwiseItem::ConstrLst(Box::new(read_constraints(
                            c, &child,
                        )?)));
                    continue;
                }
                "ruleLst" => {
                    out.items
                        .push(m::OtherwiseItem::RuleLst(Box::new(read_rules(c, &child)?)));
                    continue;
                }
                "forEach" => {
                    out.items
                        .push(m::OtherwiseItem::ForEach(Box::new(read_for_each(
                            c, &child,
                        )?)));
                    continue;
                }
                "layoutNode" => {
                    out.items
                        .push(m::OtherwiseItem::LayoutNode(Box::new(read_layout_node(
                            c, &child,
                        )?)));
                    continue;
                }
                "choose" => {
                    out.items
                        .push(m::OtherwiseItem::Choose(Box::new(read_choose(c, &child)?)));
                    continue;
                }
                "extLst" => {
                    out.items
                        .push(m::OtherwiseItem::ExtLst(Box::new(read_ext_lst(c, &child)?)));
                    continue;
                }
                _ => {}
            }
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_choose(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::Choose> {
    c.enter()?;
    let mut e = el.clone();
    let mut out = m::Choose {
        name: c.attr(&mut e, "name")?,
        ..Default::default()
    };
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_DGM) {
            match child.local.as_str() {
                "if" => {
                    out.if_.push(read_when(c, &child)?);
                    continue;
                }
                "else" => {
                    if out.else_.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.else_ = Some(Box::new(read_otherwise(c, &child)?));
                    }
                    continue;
                }
                _ => {}
            }
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_sample_data(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::SampleData> {
    c.enter()?;
    let mut e = el.clone();
    let mut out = m::SampleData {
        use_def: c.attr(&mut e, "useDef")?,
        ..Default::default()
    };
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_DGM) && child.local == "dataModel" {
            if out.data_model.is_some() {
                c.duplicate(&child);
            } else {
                out.data_model = Some(Box::new(read_data_model(c, &child)?));
            }
            continue;
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_category(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::Category> {
    c.enter()?;
    let mut e = el.clone();
    let out = m::Category {
        type_: c.attr_required(&mut e, "type")?,
        pri: c.attr_required(&mut e, "pri")?,
    };
    c.finish(&e);
    for child in c.children(&e)? {
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_categories(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::Categories> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::Categories::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_DGM) && child.local == "cat" {
            out.cat.push(read_category(c, &child)?);
            continue;
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_name(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::Name> {
    c.enter()?;
    let mut e = el.clone();
    let out = m::Name {
        lang: c.attr(&mut e, "lang")?,
        val: c.attr_required(&mut e, "val")?,
    };
    c.finish(&e);
    for child in c.children(&e)? {
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_description(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::Description> {
    c.enter()?;
    let mut e = el.clone();
    let out = m::Description {
        lang: c.attr(&mut e, "lang")?,
        val: c.attr_required(&mut e, "val")?,
    };
    c.finish(&e);
    for child in c.children(&e)? {
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_diagram_definition(
    c: &mut SchemaReader<'_, '_>,
    el: &Elem,
) -> Res<m::DiagramDefinition> {
    c.enter()?;
    let mut e = el.clone();
    let mut out = m::DiagramDefinition {
        unique_id: c.attr(&mut e, "uniqueId")?,
        min_ver: c.attr(&mut e, "minVer")?,
        def_style: c.attr(&mut e, "defStyle")?,
        ..Default::default()
    };
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_DGM) {
            match child.local.as_str() {
                "title" => {
                    out.title.push(read_name(c, &child)?);
                    continue;
                }
                "desc" => {
                    out.desc.push(read_description(c, &child)?);
                    continue;
                }
                "catLst" => {
                    if out.cat_lst.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.cat_lst = Some(Box::new(read_categories(c, &child)?));
                    }
                    continue;
                }
                "sampData" => {
                    if out.samp_data.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.samp_data = Some(Box::new(read_sample_data(c, &child)?));
                    }
                    continue;
                }
                "styleData" => {
                    if out.style_data.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.style_data = Some(Box::new(read_sample_data(c, &child)?));
                    }
                    continue;
                }
                "clrData" => {
                    if out.clr_data.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.clr_data = Some(Box::new(read_sample_data(c, &child)?));
                    }
                    continue;
                }
                "layoutNode" => {
                    if out.layout_node.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.layout_node = Some(Box::new(read_layout_node(c, &child)?));
                    }
                    continue;
                }
                "extLst" => {
                    if out.ext_lst.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.ext_lst = Some(Box::new(read_ext_lst(c, &child)?));
                    }
                    continue;
                }
                _ => {}
            }
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_diagram_definition_header(
    c: &mut SchemaReader<'_, '_>,
    el: &Elem,
) -> Res<m::DiagramDefinitionHeader> {
    c.enter()?;
    let mut e = el.clone();
    let mut out = m::DiagramDefinitionHeader {
        unique_id: c.attr_required(&mut e, "uniqueId")?,
        min_ver: c.attr(&mut e, "minVer")?,
        def_style: c.attr(&mut e, "defStyle")?,
        res_id: c.attr(&mut e, "resId")?,
        ..Default::default()
    };
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_DGM) {
            match child.local.as_str() {
                "title" => {
                    out.title.push(read_name(c, &child)?);
                    continue;
                }
                "desc" => {
                    out.desc.push(read_description(c, &child)?);
                    continue;
                }
                "catLst" => {
                    if out.cat_lst.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.cat_lst = Some(Box::new(read_categories(c, &child)?));
                    }
                    continue;
                }
                "extLst" => {
                    if out.ext_lst.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.ext_lst = Some(Box::new(read_ext_lst(c, &child)?));
                    }
                    continue;
                }
                _ => {}
            }
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_diagram_definition_header_lst(
    c: &mut SchemaReader<'_, '_>,
    el: &Elem,
) -> Res<m::DiagramDefinitionHeaderLst> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::DiagramDefinitionHeaderLst::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_DGM) && child.local == "layoutDefHdr" {
            out.layout_def_hdr
                .push(read_diagram_definition_header(c, &child)?);
            continue;
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_rel_ids(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::RelIds> {
    c.enter()?;
    let mut e = el.clone();
    let out = m::RelIds {
        dm: c.rel_attr(&mut e, "dm"),
        lo: c.rel_attr(&mut e, "lo"),
        qs: c.rel_attr(&mut e, "qs"),
        cs: c.rel_attr(&mut e, "cs"),
    };
    c.finish(&e);
    for child in c.children(&e)? {
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_elem_prop_set(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::ElemPropSet> {
    c.enter()?;
    let mut e = el.clone();
    let mut out = m::ElemPropSet {
        pres_assoc_id: c.attr_member(&mut e, "presAssocID", false, member_st_model_id)?,
        pres_name: c.attr(&mut e, "presName")?,
        pres_style_lbl: c.attr(&mut e, "presStyleLbl")?,
        pres_style_idx: c.attr(&mut e, "presStyleIdx")?,
        pres_style_cnt: c.attr(&mut e, "presStyleCnt")?,
        lo_type_id: c.attr(&mut e, "loTypeId")?,
        lo_cat_id: c.attr(&mut e, "loCatId")?,
        qs_type_id: c.attr(&mut e, "qsTypeId")?,
        qs_cat_id: c.attr(&mut e, "qsCatId")?,
        cs_type_id: c.attr(&mut e, "csTypeId")?,
        cs_cat_id: c.attr(&mut e, "csCatId")?,
        coherent3_d_off: c.attr(&mut e, "coherent3DOff")?,
        phldr_t: c.attr(&mut e, "phldrT")?,
        phldr: c.attr(&mut e, "phldr")?,
        cust_ang: c.attr(&mut e, "custAng")?,
        cust_flip_vert: c.attr(&mut e, "custFlipVert")?,
        cust_flip_hor: c.attr(&mut e, "custFlipHor")?,
        cust_sz_x: c.attr(&mut e, "custSzX")?,
        cust_sz_y: c.attr(&mut e, "custSzY")?,
        cust_scale_x: c.attr_member(&mut e, "custScaleX", false, member_st_pr_set_cust_val)?,
        cust_scale_y: c.attr_member(&mut e, "custScaleY", false, member_st_pr_set_cust_val)?,
        cust_t: c.attr(&mut e, "custT")?,
        cust_lin_fact_x: c.attr_member(&mut e, "custLinFactX", false, member_st_pr_set_cust_val)?,
        cust_lin_fact_y: c.attr_member(&mut e, "custLinFactY", false, member_st_pr_set_cust_val)?,
        cust_lin_fact_neighbor_x: c.attr_member(
            &mut e,
            "custLinFactNeighborX",
            false,
            member_st_pr_set_cust_val,
        )?,
        cust_lin_fact_neighbor_y: c.attr_member(
            &mut e,
            "custLinFactNeighborY",
            false,
            member_st_pr_set_cust_val,
        )?,
        cust_rad_scale_rad: c.attr_member(
            &mut e,
            "custRadScaleRad",
            false,
            member_st_pr_set_cust_val,
        )?,
        cust_rad_scale_inc: c.attr_member(
            &mut e,
            "custRadScaleInc",
            false,
            member_st_pr_set_cust_val,
        )?,
        ..Default::default()
    };
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_DGM) {
            match child.local.as_str() {
                "presLayoutVars" => {
                    if out.pres_layout_vars.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.pres_layout_vars =
                            Some(Box::new(read_layout_variable_property_set(c, &child)?));
                    }
                    continue;
                }
                "style" => {
                    if out.style.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.style = Some(Box::new(read_style(c, &child)?));
                    }
                    continue;
                }
                _ => {}
            }
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_org_chart(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::OrgChart> {
    c.enter()?;
    let mut e = el.clone();
    let out = m::OrgChart {
        val: c.attr(&mut e, "val")?,
    };
    c.finish(&e);
    for child in c.children(&e)? {
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_child_max(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::ChildMax> {
    c.enter()?;
    let mut e = el.clone();
    let out = m::ChildMax {
        val: c.attr_range(&mut e, "val", false, -1..)?,
    };
    c.finish(&e);
    for child in c.children(&e)? {
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_child_pref(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::ChildPref> {
    c.enter()?;
    let mut e = el.clone();
    let out = m::ChildPref {
        val: c.attr_range(&mut e, "val", false, -1..)?,
    };
    c.finish(&e);
    for child in c.children(&e)? {
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_bullet_enabled(
    c: &mut SchemaReader<'_, '_>,
    el: &Elem,
) -> Res<m::BulletEnabled> {
    c.enter()?;
    let mut e = el.clone();
    let out = m::BulletEnabled {
        val: c.attr(&mut e, "val")?,
    };
    c.finish(&e);
    for child in c.children(&e)? {
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_direction(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::Direction> {
    c.enter()?;
    let mut e = el.clone();
    let out = m::Direction {
        val: c.attr(&mut e, "val")?,
    };
    c.finish(&e);
    for child in c.children(&e)? {
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_hier_branch_style(
    c: &mut SchemaReader<'_, '_>,
    el: &Elem,
) -> Res<m::HierBranchStyle> {
    c.enter()?;
    let mut e = el.clone();
    let out = m::HierBranchStyle {
        val: c.attr(&mut e, "val")?,
    };
    c.finish(&e);
    for child in c.children(&e)? {
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_anim_one(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::AnimOne> {
    c.enter()?;
    let mut e = el.clone();
    let out = m::AnimOne {
        val: c.attr(&mut e, "val")?,
    };
    c.finish(&e);
    for child in c.children(&e)? {
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_anim_lvl(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::AnimLvl> {
    c.enter()?;
    let mut e = el.clone();
    let out = m::AnimLvl {
        val: c.attr(&mut e, "val")?,
    };
    c.finish(&e);
    for child in c.children(&e)? {
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_resize_handles(
    c: &mut SchemaReader<'_, '_>,
    el: &Elem,
) -> Res<m::ResizeHandles> {
    c.enter()?;
    let mut e = el.clone();
    let out = m::ResizeHandles {
        val: c.attr(&mut e, "val")?,
    };
    c.finish(&e);
    for child in c.children(&e)? {
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_layout_variable_property_set(
    c: &mut SchemaReader<'_, '_>,
    el: &Elem,
) -> Res<m::LayoutVariablePropertySet> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::LayoutVariablePropertySet::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_DGM) {
            match child.local.as_str() {
                "orgChart" => {
                    if out.org_chart.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.org_chart = Some(Box::new(read_org_chart(c, &child)?));
                    }
                    continue;
                }
                "chMax" => {
                    if out.ch_max.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.ch_max = Some(Box::new(read_child_max(c, &child)?));
                    }
                    continue;
                }
                "chPref" => {
                    if out.ch_pref.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.ch_pref = Some(Box::new(read_child_pref(c, &child)?));
                    }
                    continue;
                }
                "bulletEnabled" => {
                    if out.bullet_enabled.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.bullet_enabled = Some(Box::new(read_bullet_enabled(c, &child)?));
                    }
                    continue;
                }
                "dir" => {
                    if out.dir.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.dir = Some(Box::new(read_direction(c, &child)?));
                    }
                    continue;
                }
                "hierBranch" => {
                    if out.hier_branch.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.hier_branch = Some(Box::new(read_hier_branch_style(c, &child)?));
                    }
                    continue;
                }
                "animOne" => {
                    if out.anim_one.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.anim_one = Some(Box::new(read_anim_one(c, &child)?));
                    }
                    continue;
                }
                "animLvl" => {
                    if out.anim_lvl.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.anim_lvl = Some(Box::new(read_anim_lvl(c, &child)?));
                    }
                    continue;
                }
                "resizeHandles" => {
                    if out.resize_handles.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.resize_handles = Some(Box::new(read_resize_handles(c, &child)?));
                    }
                    continue;
                }
                _ => {}
            }
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_sd_name(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::SDName> {
    c.enter()?;
    let mut e = el.clone();
    let out = m::SDName {
        lang: c.attr(&mut e, "lang")?,
        val: c.attr_required(&mut e, "val")?,
    };
    c.finish(&e);
    for child in c.children(&e)? {
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_sd_description(
    c: &mut SchemaReader<'_, '_>,
    el: &Elem,
) -> Res<m::SDDescription> {
    c.enter()?;
    let mut e = el.clone();
    let out = m::SDDescription {
        lang: c.attr(&mut e, "lang")?,
        val: c.attr_required(&mut e, "val")?,
    };
    c.finish(&e);
    for child in c.children(&e)? {
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_sd_category(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::SDCategory> {
    c.enter()?;
    let mut e = el.clone();
    let out = m::SDCategory {
        type_: c.attr_required(&mut e, "type")?,
        pri: c.attr_required(&mut e, "pri")?,
    };
    c.finish(&e);
    for child in c.children(&e)? {
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_sd_categories(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::SDCategories> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::SDCategories::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_DGM) && child.local == "cat" {
            out.items
                .push(m::SDCategoriesItem::Cat(Box::new(read_sd_category(
                    c, &child,
                )?)));
            continue;
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_text_props(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::TextProps> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::TextProps::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if is_text3d(c, &child) {
            if out.text3d.is_some() {
                c.duplicate(&child);
            } else {
                out.text3d = read_text3d(c, &child)?;
            }
            continue;
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_style_label(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::StyleLabel> {
    c.enter()?;
    let mut e = el.clone();
    let mut out = m::StyleLabel {
        name: c.attr_required(&mut e, "name")?,
        ..Default::default()
    };
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_DGM) {
            match child.local.as_str() {
                "scene3d" => {
                    if out.scene3d.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.scene3d = Some(Box::new(read_scene3d(c, &child)?));
                    }
                    continue;
                }
                "sp3d" => {
                    if out.sp3d.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.sp3d = Some(Box::new(read_sp3d(c, &child)?));
                    }
                    continue;
                }
                "txPr" => {
                    if out.tx_pr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.tx_pr = Some(Box::new(read_text_props(c, &child)?));
                    }
                    continue;
                }
                "style" => {
                    if out.style.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.style = Some(Box::new(read_style(c, &child)?));
                    }
                    continue;
                }
                "extLst" => {
                    if out.ext_lst.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.ext_lst = Some(Box::new(read_ext_lst(c, &child)?));
                    }
                    continue;
                }
                _ => {}
            }
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_style_definition(
    c: &mut SchemaReader<'_, '_>,
    el: &Elem,
) -> Res<m::StyleDefinition> {
    c.enter()?;
    let mut e = el.clone();
    let mut out = m::StyleDefinition {
        unique_id: c.attr(&mut e, "uniqueId")?,
        min_ver: c.attr(&mut e, "minVer")?,
        ..Default::default()
    };
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_DGM) {
            match child.local.as_str() {
                "title" => {
                    out.title.push(read_sd_name(c, &child)?);
                    continue;
                }
                "desc" => {
                    out.desc.push(read_sd_description(c, &child)?);
                    continue;
                }
                "catLst" => {
                    if out.cat_lst.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.cat_lst = Some(Box::new(read_sd_categories(c, &child)?));
                    }
                    continue;
                }
                "scene3d" => {
                    if out.scene3d.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.scene3d = Some(Box::new(read_scene3d(c, &child)?));
                    }
                    continue;
                }
                "styleLbl" => {
                    out.style_lbl.push(read_style_label(c, &child)?);
                    continue;
                }
                "extLst" => {
                    if out.ext_lst.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.ext_lst = Some(Box::new(read_ext_lst(c, &child)?));
                    }
                    continue;
                }
                _ => {}
            }
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_style_definition_header(
    c: &mut SchemaReader<'_, '_>,
    el: &Elem,
) -> Res<m::StyleDefinitionHeader> {
    c.enter()?;
    let mut e = el.clone();
    let mut out = m::StyleDefinitionHeader {
        unique_id: c.attr_required(&mut e, "uniqueId")?,
        min_ver: c.attr(&mut e, "minVer")?,
        res_id: c.attr(&mut e, "resId")?,
        ..Default::default()
    };
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_DGM) {
            match child.local.as_str() {
                "title" => {
                    out.title.push(read_sd_name(c, &child)?);
                    continue;
                }
                "desc" => {
                    out.desc.push(read_sd_description(c, &child)?);
                    continue;
                }
                "catLst" => {
                    if out.cat_lst.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.cat_lst = Some(Box::new(read_sd_categories(c, &child)?));
                    }
                    continue;
                }
                "extLst" => {
                    if out.ext_lst.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.ext_lst = Some(Box::new(read_ext_lst(c, &child)?));
                    }
                    continue;
                }
                _ => {}
            }
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_style_definition_header_lst(
    c: &mut SchemaReader<'_, '_>,
    el: &Elem,
) -> Res<m::StyleDefinitionHeaderLst> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::StyleDefinitionHeaderLst::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_DGM) && child.local == "styleDefHdr" {
            out.style_def_hdr
                .push(read_style_definition_header(c, &child)?);
            continue;
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_dsp_shape_non_visual(
    c: &mut SchemaReader<'_, '_>,
    el: &Elem,
) -> Res<m::DspShapeNonVisual> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::DspShapeNonVisual::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_DSP) {
            match child.local.as_str() {
                "cNvPr" => {
                    if out.c_nv_pr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.c_nv_pr = Some(Box::new(read_identity(c, &child)?));
                    }
                    continue;
                }
                "cNvSpPr" => {
                    if out.c_nv_sp_pr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.c_nv_sp_pr = Some(Box::new(read_nv_shape(c, &child)?));
                    }
                    continue;
                }
                _ => {}
            }
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_dsp_shape(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::DspShape> {
    c.charge(GraphicBound::DrawingShapes)?;
    c.enter()?;
    let mut e = el.clone();
    let mut out = m::DspShape {
        model_id: c.attr_member(&mut e, "modelId", true, member_st_model_id)?,
        ..Default::default()
    };
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_DSP) {
            match child.local.as_str() {
                "nvSpPr" => {
                    if out.nv_sp_pr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.nv_sp_pr = Some(Box::new(read_dsp_shape_non_visual(c, &child)?));
                    }
                    continue;
                }
                "spPr" => {
                    if out.sp_pr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.sp_pr = Some(Box::new(read_sp_pr(c, &child)?));
                    }
                    continue;
                }
                "style" => {
                    if out.style.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.style = Some(Box::new(read_style(c, &child)?));
                    }
                    continue;
                }
                "txBody" => {
                    if out.tx_body.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.tx_body = Some(Box::new(read_text_body(c, &child)?));
                    }
                    continue;
                }
                "txXfrm" => {
                    if out.tx_xfrm.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.tx_xfrm = Some(Box::new(read_transform(c, &child)?));
                    }
                    continue;
                }
                "extLst" => {
                    if out.ext_lst.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.ext_lst = Some(Box::new(read_ext_lst(c, &child)?));
                    }
                    continue;
                }
                _ => {}
            }
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_dsp_group_shape_non_visual(
    c: &mut SchemaReader<'_, '_>,
    el: &Elem,
) -> Res<m::DspGroupShapeNonVisual> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::DspGroupShapeNonVisual::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_DSP) {
            match child.local.as_str() {
                "cNvPr" => {
                    if out.c_nv_pr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.c_nv_pr = Some(Box::new(read_identity(c, &child)?));
                    }
                    continue;
                }
                "cNvGrpSpPr" => {
                    if out.c_nv_grp_sp_pr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.c_nv_grp_sp_pr = Some(Box::new(read_nv_group(c, &child)?));
                    }
                    continue;
                }
                _ => {}
            }
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_dsp_group_shape(
    c: &mut SchemaReader<'_, '_>,
    el: &Elem,
) -> Res<m::DspGroupShape> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::DspGroupShape::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_DSP) {
            match child.local.as_str() {
                "nvGrpSpPr" => {
                    if out.nv_grp_sp_pr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.nv_grp_sp_pr =
                            Some(Box::new(read_dsp_group_shape_non_visual(c, &child)?));
                    }
                    continue;
                }
                "grpSpPr" => {
                    if out.grp_sp_pr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.grp_sp_pr = Some(Box::new(read_sp_pr(c, &child)?));
                    }
                    continue;
                }
                "sp" => {
                    out.items
                        .push(m::DspGroupShapeItem::Sp(Box::new(read_dsp_shape(
                            c, &child,
                        )?)));
                    continue;
                }
                "grpSp" => {
                    out.items
                        .push(m::DspGroupShapeItem::GrpSp(Box::new(read_dsp_group_shape(
                            c, &child,
                        )?)));
                    continue;
                }
                "extLst" => {
                    if out.ext_lst.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.ext_lst = Some(Box::new(read_ext_lst(c, &child)?));
                    }
                    continue;
                }
                _ => {}
            }
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_dsp_drawing(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::DspDrawing> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::DspDrawing::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_DSP) && child.local == "spTree" {
            if out.sp_tree.is_some() {
                c.duplicate(&child);
            } else {
                out.sp_tree = Some(Box::new(read_dsp_group_shape(c, &child)?));
            }
            continue;
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_dsp_data_model_ext_block(
    c: &mut SchemaReader<'_, '_>,
    el: &Elem,
) -> Res<m::DspDataModelExtBlock> {
    c.enter()?;
    let mut e = el.clone();
    let out = m::DspDataModelExtBlock {
        rel_id: c.attr(&mut e, "relId")?,
        min_ver: c.attr(&mut e, "minVer")?,
    };
    c.finish(&e);
    for child in c.children(&e)? {
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_dgm14_boolean(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::Dgm14Boolean> {
    c.enter()?;
    let mut e = el.clone();
    let out = m::Dgm14Boolean {
        val: c.attr(&mut e, "val")?,
    };
    c.finish(&e);
    for child in c.children(&e)? {
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_dgm1611_diagram_auto_bullet(
    c: &mut SchemaReader<'_, '_>,
    el: &Elem,
) -> Res<m::Dgm1611DiagramAutoBullet> {
    c.enter()?;
    let mut e = el.clone();
    let out = m::Dgm1611DiagramAutoBullet {
        prefix: c.attr(&mut e, "prefix")?,
        lead_zeros: c.attr(&mut e, "leadZeros")?,
    };
    c.finish(&e);
    for child in c.children(&e)? {
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_dgm1611_number_diagram_info(
    c: &mut SchemaReader<'_, '_>,
    el: &Elem,
) -> Res<m::Dgm1611NumberDiagramInfo> {
    c.enter()?;
    let mut e = el.clone();
    let mut out = m::Dgm1611NumberDiagramInfo {
        lvl: c.attr_required(&mut e, "lvl")?,
        pt_type: c.attr_required(&mut e, "ptType")?,
        ..Default::default()
    };
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_DGM1611) && child.local == "buPr" {
            if out.bu_pr.is_some() {
                c.duplicate(&child);
            } else {
                out.bu_pr = Some(Box::new(read_dgm1611_diagram_auto_bullet(c, &child)?));
            }
            continue;
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_dgm1611_number_diagram_info_list(
    c: &mut SchemaReader<'_, '_>,
    el: &Elem,
) -> Res<m::Dgm1611NumberDiagramInfoList> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::Dgm1611NumberDiagramInfoList::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_DGM1611) && child.local == "autoBuNodeInfo" {
            out.auto_bu_node_info
                .push(read_dgm1611_number_diagram_info(c, &child)?);
            continue;
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

/// Read a standalone element of `diagram`, by its root. `None` if it is none of them.
pub(crate) fn read_root(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<Option<m::Root>> {
    if el.is(NS_DGM, "colorsDef") {
        return Ok(Some(m::Root::ColorsDef(Box::new(read_color_transform(
            c, el,
        )?))));
    }
    if el.is(NS_DGM, "colorsDefHdr") {
        return Ok(Some(m::Root::ColorsDefHdr(Box::new(
            read_color_transform_header(c, el)?,
        ))));
    }
    if el.is(NS_DGM, "colorsDefHdrLst") {
        return Ok(Some(m::Root::ColorsDefHdrLst(Box::new(
            read_color_transform_header_lst(c, el)?,
        ))));
    }
    if el.is(NS_DGM, "dataModel") {
        return Ok(Some(m::Root::DataModel(Box::new(read_data_model(c, el)?))));
    }
    if el.is(NS_DGM, "layoutDef") {
        return Ok(Some(m::Root::LayoutDef(Box::new(read_diagram_definition(
            c, el,
        )?))));
    }
    if el.is(NS_DGM, "layoutDefHdr") {
        return Ok(Some(m::Root::LayoutDefHdr(Box::new(
            read_diagram_definition_header(c, el)?,
        ))));
    }
    if el.is(NS_DGM, "layoutDefHdrLst") {
        return Ok(Some(m::Root::LayoutDefHdrLst(Box::new(
            read_diagram_definition_header_lst(c, el)?,
        ))));
    }
    if el.is(NS_DGM, "relIds") {
        return Ok(Some(m::Root::RelIds(Box::new(read_rel_ids(c, el)?))));
    }
    if el.is(NS_DGM, "styleDef") {
        return Ok(Some(m::Root::StyleDef(Box::new(read_style_definition(
            c, el,
        )?))));
    }
    if el.is(NS_DGM, "styleDefHdr") {
        return Ok(Some(m::Root::StyleDefHdr(Box::new(
            read_style_definition_header(c, el)?,
        ))));
    }
    if el.is(NS_DGM, "styleDefHdrLst") {
        return Ok(Some(m::Root::StyleDefHdrLst(Box::new(
            read_style_definition_header_lst(c, el)?,
        ))));
    }
    if el.is(NS_DSP, "drawing") {
        return Ok(Some(m::Root::DspDrawing(Box::new(read_dsp_drawing(
            c, el,
        )?))));
    }
    if el.is(NS_DSP, "dataModelExt") {
        return Ok(Some(m::Root::DspDataModelExt(Box::new(
            read_dsp_data_model_ext_block(c, el)?,
        ))));
    }
    if el.is(NS_DGM14, "cNvPr") {
        return Ok(Some(m::Root::Dgm14CNvPr(Box::new(read_identity(c, el)?))));
    }
    if el.is(NS_DGM14, "recolorImg") {
        return Ok(Some(m::Root::Dgm14RecolorImg(Box::new(
            read_dgm14_boolean(c, el)?,
        ))));
    }
    if el.is(NS_DGM1611, "autoBuNodeInfoLst") {
        return Ok(Some(m::Root::Dgm1611AutoBuNodeInfoLst(Box::new(
            read_dgm1611_number_diagram_info_list(c, el)?,
        ))));
    }
    if el.is(NS_DGM1612, "spPr") {
        return Ok(Some(m::Root::Dgm1612SpPr(Box::new(read_sp_pr(c, el)?))));
    }
    if el.is(NS_DGM1612, "lstStyle") {
        return Ok(Some(m::Root::Dgm1612LstStyle(Box::new(read_list_style(
            c, el,
        )?))));
    }
    Ok(None)
}

/// Whether an element is one that `read_root` reads.
pub fn is_root(el: &Elem) -> bool {
    el.is(NS_DGM, "colorsDef")
        || el.is(NS_DGM, "colorsDefHdr")
        || el.is(NS_DGM, "colorsDefHdrLst")
        || el.is(NS_DGM, "dataModel")
        || el.is(NS_DGM, "layoutDef")
        || el.is(NS_DGM, "layoutDefHdr")
        || el.is(NS_DGM, "layoutDefHdrLst")
        || el.is(NS_DGM, "relIds")
        || el.is(NS_DGM, "styleDef")
        || el.is(NS_DGM, "styleDefHdr")
        || el.is(NS_DGM, "styleDefHdrLst")
        || el.is(NS_DSP, "drawing")
        || el.is(NS_DSP, "dataModelExt")
        || el.is(NS_DGM14, "cNvPr")
        || el.is(NS_DGM14, "recolorImg")
        || el.is(NS_DGM1611, "autoBuNodeInfoLst")
        || el.is(NS_DGM1612, "spPr")
        || el.is(NS_DGM1612, "lstStyle")
}
