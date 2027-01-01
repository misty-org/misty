// Generated once from the schema by a tool that is not in this repository. Edit by hand, with care.
//! Patch `math` in a tree, node by node.

use crate::slides::export::diagram::prelude::*;
use crate::slides::import::math::schema as read;
use crate::slides::model::math::schema as m;

const NS_M: &[&str] = read::NS_M;

pub(crate) fn patch_integer255(
    w: &mut Writer<'_>,
    el: &Elem,
    b: Option<&m::Integer255>,
    a: &m::Integer255,
) -> R {
    let name = attr_name(w, el, NS_M, "m", "val", a.val.is_some())?;
    w.attr(el, &name, b.and_then(|b| b.val.as_ref()), a.val.as_ref())?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_integer2(
    w: &mut Writer<'_>,
    el: &Elem,
    b: Option<&m::Integer2>,
    a: &m::Integer2,
) -> R {
    let name = attr_name(w, el, NS_M, "m", "val", a.val.is_some())?;
    w.attr(el, &name, b.and_then(|b| b.val.as_ref()), a.val.as_ref())?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_spacing_rule(
    w: &mut Writer<'_>,
    el: &Elem,
    b: Option<&m::SpacingRule>,
    a: &m::SpacingRule,
) -> R {
    let name = attr_name(w, el, NS_M, "m", "val", a.val.is_some())?;
    w.attr(el, &name, b.and_then(|b| b.val.as_ref()), a.val.as_ref())?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_un_signed_integer(
    w: &mut Writer<'_>,
    el: &Elem,
    b: Option<&m::UnSignedInteger>,
    a: &m::UnSignedInteger,
) -> R {
    let name = attr_name(w, el, NS_M, "m", "val", a.val.is_some())?;
    w.attr(el, &name, b.and_then(|b| b.val.as_ref()), a.val.as_ref())?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_char(w: &mut Writer<'_>, el: &Elem, b: Option<&m::Char>, a: &m::Char) -> R {
    let name = attr_name(w, el, NS_M, "m", "val", a.val.is_some())?;
    w.attr(el, &name, b.and_then(|b| b.val.as_ref()), a.val.as_ref())?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_on_off(w: &mut Writer<'_>, el: &Elem, b: Option<&m::OnOff>, a: &m::OnOff) -> R {
    let name = attr_name(w, el, NS_M, "m", "val", a.val.is_some())?;
    w.attr(el, &name, b.and_then(|b| b.val.as_ref()), a.val.as_ref())?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_x_align(
    w: &mut Writer<'_>,
    el: &Elem,
    b: Option<&m::XAlign>,
    a: &m::XAlign,
) -> R {
    let name = attr_name(w, el, NS_M, "m", "val", a.val.is_some())?;
    w.attr(el, &name, b.and_then(|b| b.val.as_ref()), a.val.as_ref())?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_y_align(
    w: &mut Writer<'_>,
    el: &Elem,
    b: Option<&m::YAlign>,
    a: &m::YAlign,
) -> R {
    let name = attr_name(w, el, NS_M, "m", "val", a.val.is_some())?;
    w.attr(el, &name, b.and_then(|b| b.val.as_ref()), a.val.as_ref())?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_shp(w: &mut Writer<'_>, el: &Elem, b: Option<&m::Shp>, a: &m::Shp) -> R {
    let name = attr_name(w, el, NS_M, "m", "val", a.val.is_some())?;
    w.attr(el, &name, b.and_then(|b| b.val.as_ref()), a.val.as_ref())?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_f_type(w: &mut Writer<'_>, el: &Elem, b: Option<&m::FType>, a: &m::FType) -> R {
    let name = attr_name(w, el, NS_M, "m", "val", a.val.is_some())?;
    w.attr(el, &name, b.and_then(|b| b.val.as_ref()), a.val.as_ref())?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_lim_loc(
    w: &mut Writer<'_>,
    el: &Elem,
    b: Option<&m::LimLoc>,
    a: &m::LimLoc,
) -> R {
    let name = attr_name(w, el, NS_M, "m", "val", a.val.is_some())?;
    w.attr(el, &name, b.and_then(|b| b.val.as_ref()), a.val.as_ref())?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_top_bot(
    w: &mut Writer<'_>,
    el: &Elem,
    b: Option<&m::TopBot>,
    a: &m::TopBot,
) -> R {
    let name = attr_name(w, el, NS_M, "m", "val", a.val.is_some())?;
    w.attr(el, &name, b.and_then(|b| b.val.as_ref()), a.val.as_ref())?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_script(
    w: &mut Writer<'_>,
    el: &Elem,
    b: Option<&m::Script>,
    a: &m::Script,
) -> R {
    let name = attr_name(w, el, NS_M, "m", "val", a.val.is_some())?;
    w.attr(el, &name, b.and_then(|b| b.val.as_ref()), a.val.as_ref())?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_style(w: &mut Writer<'_>, el: &Elem, b: Option<&m::Style>, a: &m::Style) -> R {
    let name = attr_name(w, el, NS_M, "m", "val", a.val.is_some())?;
    w.attr(el, &name, b.and_then(|b| b.val.as_ref()), a.val.as_ref())?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_manual_break(
    w: &mut Writer<'_>,
    el: &Elem,
    b: Option<&m::ManualBreak>,
    a: &m::ManualBreak,
) -> R {
    let name = attr_name(w, el, NS_M, "m", "alnAt", a.aln_at.is_some())?;
    w.attr(
        el,
        &name,
        b.and_then(|b| b.aln_at.as_ref()),
        a.aln_at.as_ref(),
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_rpr(w: &mut Writer<'_>, el: &Elem, b: Option<&m::RPR>, a: &m::RPR) -> R {
    const ORDER: &[&str] = &["lit", "nor", "scr", "sty", "brk", "aln"];
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "lit",
        b.and_then(|b| b.lit.as_deref()),
        a.lit.as_deref(),
        patch_on_off,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "nor",
        b.and_then(|b| b.nor.as_deref()),
        a.nor.as_deref(),
        patch_on_off,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "scr",
        b.and_then(|b| b.scr.as_deref()),
        a.scr.as_deref(),
        patch_script,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "sty",
        b.and_then(|b| b.sty.as_deref()),
        a.sty.as_deref(),
        patch_style,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "brk",
        b.and_then(|b| b.brk.as_deref()),
        a.brk.as_deref(),
        patch_manual_break,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "aln",
        b.and_then(|b| b.aln.as_deref()),
        a.aln.as_deref(),
        patch_on_off,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_text(w: &mut Writer<'_>, el: &Elem, b: Option<&m::Text>, a: &m::Text) -> R {
    w.attr(
        el,
        "xml:space",
        b.and_then(|b| b.space.as_ref()),
        a.space.as_ref(),
    )?;
    sync_own_text(w, el, b.and_then(|b| b.text.as_ref()), a.text.as_ref())?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_r(w: &mut Writer<'_>, el: &Elem, b: Option<&m::R>, a: &m::R) -> R {
    const ORDER: &[&str] = &["rPr", "t"];
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "rPr",
        b.and_then(|b| b.r_pr.as_deref()),
        a.r_pr.as_deref(),
        patch_rpr,
    )?;
    w.sync_child(
        el,
        ns::DML,
        "a",
        ORDER,
        "rPr",
        b.and_then(|b| b.a_r_pr.as_deref()),
        a.a_r_pr.as_deref(),
        patch_character_part,
    )?;
    sync_items(
        w,
        el,
        ORDER,
        &[(NS_M, "m", "t")],
        b.map_or(&[], |b| b.items.as_slice()),
        &a.items,
        r_item_name,
        patch_r_item,
    )?;
    let _ = (&b, &a);
    Ok(())
}

fn r_item_name(i: &m::RItem) -> (&'static [&'static str], &'static str, &'static str) {
    match i {
        m::RItem::T(_) => (NS_M, "m", "t"),
    }
}

fn patch_r_item(w: &mut Writer<'_>, el: &Elem, b: Option<&m::RItem>, a: &m::RItem) -> R {
    match a {
        m::RItem::T(a) => patch_text(
            w,
            el,
            match b {
                Some(m::RItem::T(b)) => Some(&**b),
                _ => None,
            },
            a,
        ),
    }
}

pub(crate) fn patch_ctrl_pr(
    w: &mut Writer<'_>,
    el: &Elem,
    b: Option<&m::CtrlPr>,
    a: &m::CtrlPr,
) -> R {
    const ORDER: &[&str] = &[];
    w.sync_child(
        el,
        ns::DML,
        "a",
        ORDER,
        "rPr",
        b.and_then(|b| b.a_r_pr.as_deref()),
        a.a_r_pr.as_deref(),
        patch_character_part,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_acc_pr(w: &mut Writer<'_>, el: &Elem, b: Option<&m::AccPr>, a: &m::AccPr) -> R {
    const ORDER: &[&str] = &["chr", "ctrlPr"];
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "chr",
        b.and_then(|b| b.chr.as_deref()),
        a.chr.as_deref(),
        patch_char,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "ctrlPr",
        b.and_then(|b| b.ctrl_pr.as_deref()),
        a.ctrl_pr.as_deref(),
        patch_ctrl_pr,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_acc(w: &mut Writer<'_>, el: &Elem, b: Option<&m::Acc>, a: &m::Acc) -> R {
    const ORDER: &[&str] = &["accPr", "e"];
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "accPr",
        b.and_then(|b| b.acc_pr.as_deref()),
        a.acc_pr.as_deref(),
        patch_acc_pr,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "e",
        b.and_then(|b| b.e.as_deref()),
        a.e.as_deref(),
        patch_o_math_arg,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_bar_pr(w: &mut Writer<'_>, el: &Elem, b: Option<&m::BarPr>, a: &m::BarPr) -> R {
    const ORDER: &[&str] = &["pos", "ctrlPr"];
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "pos",
        b.and_then(|b| b.pos.as_deref()),
        a.pos.as_deref(),
        patch_top_bot,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "ctrlPr",
        b.and_then(|b| b.ctrl_pr.as_deref()),
        a.ctrl_pr.as_deref(),
        patch_ctrl_pr,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_bar(w: &mut Writer<'_>, el: &Elem, b: Option<&m::Bar>, a: &m::Bar) -> R {
    const ORDER: &[&str] = &["barPr", "e"];
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "barPr",
        b.and_then(|b| b.bar_pr.as_deref()),
        a.bar_pr.as_deref(),
        patch_bar_pr,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "e",
        b.and_then(|b| b.e.as_deref()),
        a.e.as_deref(),
        patch_o_math_arg,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_box_pr(w: &mut Writer<'_>, el: &Elem, b: Option<&m::BoxPr>, a: &m::BoxPr) -> R {
    const ORDER: &[&str] = &["opEmu", "noBreak", "diff", "brk", "aln", "ctrlPr"];
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "opEmu",
        b.and_then(|b| b.op_emu.as_deref()),
        a.op_emu.as_deref(),
        patch_on_off,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "noBreak",
        b.and_then(|b| b.no_break.as_deref()),
        a.no_break.as_deref(),
        patch_on_off,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "diff",
        b.and_then(|b| b.diff.as_deref()),
        a.diff.as_deref(),
        patch_on_off,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "brk",
        b.and_then(|b| b.brk.as_deref()),
        a.brk.as_deref(),
        patch_manual_break,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "aln",
        b.and_then(|b| b.aln.as_deref()),
        a.aln.as_deref(),
        patch_on_off,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "ctrlPr",
        b.and_then(|b| b.ctrl_pr.as_deref()),
        a.ctrl_pr.as_deref(),
        patch_ctrl_pr,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_box_type(
    w: &mut Writer<'_>,
    el: &Elem,
    b: Option<&m::BoxType>,
    a: &m::BoxType,
) -> R {
    const ORDER: &[&str] = &["boxPr", "e"];
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "boxPr",
        b.and_then(|b| b.box_pr.as_deref()),
        a.box_pr.as_deref(),
        patch_box_pr,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "e",
        b.and_then(|b| b.e.as_deref()),
        a.e.as_deref(),
        patch_o_math_arg,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_border_box_pr(
    w: &mut Writer<'_>,
    el: &Elem,
    b: Option<&m::BorderBoxPr>,
    a: &m::BorderBoxPr,
) -> R {
    const ORDER: &[&str] = &[
        "hideTop",
        "hideBot",
        "hideLeft",
        "hideRight",
        "strikeH",
        "strikeV",
        "strikeBLTR",
        "strikeTLBR",
        "ctrlPr",
    ];
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "hideTop",
        b.and_then(|b| b.hide_top.as_deref()),
        a.hide_top.as_deref(),
        patch_on_off,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "hideBot",
        b.and_then(|b| b.hide_bot.as_deref()),
        a.hide_bot.as_deref(),
        patch_on_off,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "hideLeft",
        b.and_then(|b| b.hide_left.as_deref()),
        a.hide_left.as_deref(),
        patch_on_off,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "hideRight",
        b.and_then(|b| b.hide_right.as_deref()),
        a.hide_right.as_deref(),
        patch_on_off,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "strikeH",
        b.and_then(|b| b.strike_h.as_deref()),
        a.strike_h.as_deref(),
        patch_on_off,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "strikeV",
        b.and_then(|b| b.strike_v.as_deref()),
        a.strike_v.as_deref(),
        patch_on_off,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "strikeBLTR",
        b.and_then(|b| b.strike_bltr.as_deref()),
        a.strike_bltr.as_deref(),
        patch_on_off,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "strikeTLBR",
        b.and_then(|b| b.strike_tlbr.as_deref()),
        a.strike_tlbr.as_deref(),
        patch_on_off,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "ctrlPr",
        b.and_then(|b| b.ctrl_pr.as_deref()),
        a.ctrl_pr.as_deref(),
        patch_ctrl_pr,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_border_box(
    w: &mut Writer<'_>,
    el: &Elem,
    b: Option<&m::BorderBox>,
    a: &m::BorderBox,
) -> R {
    const ORDER: &[&str] = &["borderBoxPr", "e"];
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "borderBoxPr",
        b.and_then(|b| b.border_box_pr.as_deref()),
        a.border_box_pr.as_deref(),
        patch_border_box_pr,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "e",
        b.and_then(|b| b.e.as_deref()),
        a.e.as_deref(),
        patch_o_math_arg,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_d_pr(w: &mut Writer<'_>, el: &Elem, b: Option<&m::DPr>, a: &m::DPr) -> R {
    const ORDER: &[&str] = &["begChr", "sepChr", "endChr", "grow", "shp", "ctrlPr"];
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "begChr",
        b.and_then(|b| b.beg_chr.as_deref()),
        a.beg_chr.as_deref(),
        patch_char,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "sepChr",
        b.and_then(|b| b.sep_chr.as_deref()),
        a.sep_chr.as_deref(),
        patch_char,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "endChr",
        b.and_then(|b| b.end_chr.as_deref()),
        a.end_chr.as_deref(),
        patch_char,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "grow",
        b.and_then(|b| b.grow.as_deref()),
        a.grow.as_deref(),
        patch_on_off,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "shp",
        b.and_then(|b| b.shp.as_deref()),
        a.shp.as_deref(),
        patch_shp,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "ctrlPr",
        b.and_then(|b| b.ctrl_pr.as_deref()),
        a.ctrl_pr.as_deref(),
        patch_ctrl_pr,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_d(w: &mut Writer<'_>, el: &Elem, b: Option<&m::D>, a: &m::D) -> R {
    const ORDER: &[&str] = &["dPr", "e"];
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "dPr",
        b.and_then(|b| b.d_pr.as_deref()),
        a.d_pr.as_deref(),
        patch_d_pr,
    )?;
    sync_many(
        w,
        el,
        NS_M,
        "m",
        ORDER,
        "e",
        b.map_or(&[], |b| b.e.as_slice()),
        &a.e,
        patch_o_math_arg,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_eq_arr_pr(
    w: &mut Writer<'_>,
    el: &Elem,
    b: Option<&m::EqArrPr>,
    a: &m::EqArrPr,
) -> R {
    const ORDER: &[&str] = &["baseJc", "maxDist", "objDist", "rSpRule", "rSp", "ctrlPr"];
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "baseJc",
        b.and_then(|b| b.base_jc.as_deref()),
        a.base_jc.as_deref(),
        patch_y_align,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "maxDist",
        b.and_then(|b| b.max_dist.as_deref()),
        a.max_dist.as_deref(),
        patch_on_off,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "objDist",
        b.and_then(|b| b.obj_dist.as_deref()),
        a.obj_dist.as_deref(),
        patch_on_off,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "rSpRule",
        b.and_then(|b| b.r_sp_rule.as_deref()),
        a.r_sp_rule.as_deref(),
        patch_spacing_rule,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "rSp",
        b.and_then(|b| b.r_sp.as_deref()),
        a.r_sp.as_deref(),
        patch_un_signed_integer,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "ctrlPr",
        b.and_then(|b| b.ctrl_pr.as_deref()),
        a.ctrl_pr.as_deref(),
        patch_ctrl_pr,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_eq_arr(w: &mut Writer<'_>, el: &Elem, b: Option<&m::EqArr>, a: &m::EqArr) -> R {
    const ORDER: &[&str] = &["eqArrPr", "e"];
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "eqArrPr",
        b.and_then(|b| b.eq_arr_pr.as_deref()),
        a.eq_arr_pr.as_deref(),
        patch_eq_arr_pr,
    )?;
    sync_many(
        w,
        el,
        NS_M,
        "m",
        ORDER,
        "e",
        b.map_or(&[], |b| b.e.as_slice()),
        &a.e,
        patch_o_math_arg,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_f_pr(w: &mut Writer<'_>, el: &Elem, b: Option<&m::FPr>, a: &m::FPr) -> R {
    const ORDER: &[&str] = &["type", "ctrlPr"];
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "type",
        b.and_then(|b| b.type_.as_deref()),
        a.type_.as_deref(),
        patch_f_type,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "ctrlPr",
        b.and_then(|b| b.ctrl_pr.as_deref()),
        a.ctrl_pr.as_deref(),
        patch_ctrl_pr,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_f(w: &mut Writer<'_>, el: &Elem, b: Option<&m::F>, a: &m::F) -> R {
    const ORDER: &[&str] = &["fPr", "num", "den"];
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "fPr",
        b.and_then(|b| b.f_pr.as_deref()),
        a.f_pr.as_deref(),
        patch_f_pr,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "num",
        b.and_then(|b| b.num.as_deref()),
        a.num.as_deref(),
        patch_o_math_arg,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "den",
        b.and_then(|b| b.den.as_deref()),
        a.den.as_deref(),
        patch_o_math_arg,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_func_pr(
    w: &mut Writer<'_>,
    el: &Elem,
    b: Option<&m::FuncPr>,
    a: &m::FuncPr,
) -> R {
    const ORDER: &[&str] = &["ctrlPr"];
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "ctrlPr",
        b.and_then(|b| b.ctrl_pr.as_deref()),
        a.ctrl_pr.as_deref(),
        patch_ctrl_pr,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_func(w: &mut Writer<'_>, el: &Elem, b: Option<&m::Func>, a: &m::Func) -> R {
    const ORDER: &[&str] = &["funcPr", "fName", "e"];
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "funcPr",
        b.and_then(|b| b.func_pr.as_deref()),
        a.func_pr.as_deref(),
        patch_func_pr,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "fName",
        b.and_then(|b| b.f_name.as_deref()),
        a.f_name.as_deref(),
        patch_o_math_arg,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "e",
        b.and_then(|b| b.e.as_deref()),
        a.e.as_deref(),
        patch_o_math_arg,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_group_chr_pr(
    w: &mut Writer<'_>,
    el: &Elem,
    b: Option<&m::GroupChrPr>,
    a: &m::GroupChrPr,
) -> R {
    const ORDER: &[&str] = &["chr", "pos", "vertJc", "ctrlPr"];
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "chr",
        b.and_then(|b| b.chr.as_deref()),
        a.chr.as_deref(),
        patch_char,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "pos",
        b.and_then(|b| b.pos.as_deref()),
        a.pos.as_deref(),
        patch_top_bot,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "vertJc",
        b.and_then(|b| b.vert_jc.as_deref()),
        a.vert_jc.as_deref(),
        patch_top_bot,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "ctrlPr",
        b.and_then(|b| b.ctrl_pr.as_deref()),
        a.ctrl_pr.as_deref(),
        patch_ctrl_pr,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_group_chr(
    w: &mut Writer<'_>,
    el: &Elem,
    b: Option<&m::GroupChr>,
    a: &m::GroupChr,
) -> R {
    const ORDER: &[&str] = &["groupChrPr", "e"];
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "groupChrPr",
        b.and_then(|b| b.group_chr_pr.as_deref()),
        a.group_chr_pr.as_deref(),
        patch_group_chr_pr,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "e",
        b.and_then(|b| b.e.as_deref()),
        a.e.as_deref(),
        patch_o_math_arg,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_lim_low_pr(
    w: &mut Writer<'_>,
    el: &Elem,
    b: Option<&m::LimLowPr>,
    a: &m::LimLowPr,
) -> R {
    const ORDER: &[&str] = &["ctrlPr"];
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "ctrlPr",
        b.and_then(|b| b.ctrl_pr.as_deref()),
        a.ctrl_pr.as_deref(),
        patch_ctrl_pr,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_lim_low(
    w: &mut Writer<'_>,
    el: &Elem,
    b: Option<&m::LimLow>,
    a: &m::LimLow,
) -> R {
    const ORDER: &[&str] = &["limLowPr", "e", "lim"];
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "limLowPr",
        b.and_then(|b| b.lim_low_pr.as_deref()),
        a.lim_low_pr.as_deref(),
        patch_lim_low_pr,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "e",
        b.and_then(|b| b.e.as_deref()),
        a.e.as_deref(),
        patch_o_math_arg,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "lim",
        b.and_then(|b| b.lim.as_deref()),
        a.lim.as_deref(),
        patch_o_math_arg,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_lim_upp_pr(
    w: &mut Writer<'_>,
    el: &Elem,
    b: Option<&m::LimUppPr>,
    a: &m::LimUppPr,
) -> R {
    const ORDER: &[&str] = &["ctrlPr"];
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "ctrlPr",
        b.and_then(|b| b.ctrl_pr.as_deref()),
        a.ctrl_pr.as_deref(),
        patch_ctrl_pr,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_lim_upp(
    w: &mut Writer<'_>,
    el: &Elem,
    b: Option<&m::LimUpp>,
    a: &m::LimUpp,
) -> R {
    const ORDER: &[&str] = &["limUppPr", "e", "lim"];
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "limUppPr",
        b.and_then(|b| b.lim_upp_pr.as_deref()),
        a.lim_upp_pr.as_deref(),
        patch_lim_upp_pr,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "e",
        b.and_then(|b| b.e.as_deref()),
        a.e.as_deref(),
        patch_o_math_arg,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "lim",
        b.and_then(|b| b.lim.as_deref()),
        a.lim.as_deref(),
        patch_o_math_arg,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_mc_pr(w: &mut Writer<'_>, el: &Elem, b: Option<&m::MCPr>, a: &m::MCPr) -> R {
    const ORDER: &[&str] = &["count", "mcJc"];
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "count",
        b.and_then(|b| b.count.as_deref()),
        a.count.as_deref(),
        patch_integer255,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "mcJc",
        b.and_then(|b| b.mc_jc.as_deref()),
        a.mc_jc.as_deref(),
        patch_x_align,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_mc(w: &mut Writer<'_>, el: &Elem, b: Option<&m::MC>, a: &m::MC) -> R {
    const ORDER: &[&str] = &["mcPr"];
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "mcPr",
        b.and_then(|b| b.mc_pr.as_deref()),
        a.mc_pr.as_deref(),
        patch_mc_pr,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_mcs(w: &mut Writer<'_>, el: &Elem, b: Option<&m::MCS>, a: &m::MCS) -> R {
    const ORDER: &[&str] = &["mc"];
    sync_many(
        w,
        el,
        NS_M,
        "m",
        ORDER,
        "mc",
        b.map_or(&[], |b| b.mc.as_slice()),
        &a.mc,
        patch_mc,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_m_pr(w: &mut Writer<'_>, el: &Elem, b: Option<&m::MPr>, a: &m::MPr) -> R {
    const ORDER: &[&str] = &[
        "baseJc", "plcHide", "rSpRule", "cGpRule", "rSp", "cSp", "cGp", "mcs", "ctrlPr",
    ];
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "baseJc",
        b.and_then(|b| b.base_jc.as_deref()),
        a.base_jc.as_deref(),
        patch_y_align,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "plcHide",
        b.and_then(|b| b.plc_hide.as_deref()),
        a.plc_hide.as_deref(),
        patch_on_off,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "rSpRule",
        b.and_then(|b| b.r_sp_rule.as_deref()),
        a.r_sp_rule.as_deref(),
        patch_spacing_rule,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "cGpRule",
        b.and_then(|b| b.c_gp_rule.as_deref()),
        a.c_gp_rule.as_deref(),
        patch_spacing_rule,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "rSp",
        b.and_then(|b| b.r_sp.as_deref()),
        a.r_sp.as_deref(),
        patch_un_signed_integer,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "cSp",
        b.and_then(|b| b.c_sp.as_deref()),
        a.c_sp.as_deref(),
        patch_un_signed_integer,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "cGp",
        b.and_then(|b| b.c_gp.as_deref()),
        a.c_gp.as_deref(),
        patch_un_signed_integer,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "mcs",
        b.and_then(|b| b.mcs.as_deref()),
        a.mcs.as_deref(),
        patch_mcs,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "ctrlPr",
        b.and_then(|b| b.ctrl_pr.as_deref()),
        a.ctrl_pr.as_deref(),
        patch_ctrl_pr,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_mr(w: &mut Writer<'_>, el: &Elem, b: Option<&m::MR>, a: &m::MR) -> R {
    const ORDER: &[&str] = &["e"];
    sync_many(
        w,
        el,
        NS_M,
        "m",
        ORDER,
        "e",
        b.map_or(&[], |b| b.e.as_slice()),
        &a.e,
        patch_o_math_arg,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_m(w: &mut Writer<'_>, el: &Elem, b: Option<&m::M>, a: &m::M) -> R {
    const ORDER: &[&str] = &["mPr", "mr"];
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "mPr",
        b.and_then(|b| b.m_pr.as_deref()),
        a.m_pr.as_deref(),
        patch_m_pr,
    )?;
    sync_many(
        w,
        el,
        NS_M,
        "m",
        ORDER,
        "mr",
        b.map_or(&[], |b| b.mr.as_slice()),
        &a.mr,
        patch_mr,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_nary_pr(
    w: &mut Writer<'_>,
    el: &Elem,
    b: Option<&m::NaryPr>,
    a: &m::NaryPr,
) -> R {
    const ORDER: &[&str] = &["chr", "limLoc", "grow", "subHide", "supHide", "ctrlPr"];
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "chr",
        b.and_then(|b| b.chr.as_deref()),
        a.chr.as_deref(),
        patch_char,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "limLoc",
        b.and_then(|b| b.lim_loc.as_deref()),
        a.lim_loc.as_deref(),
        patch_lim_loc,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "grow",
        b.and_then(|b| b.grow.as_deref()),
        a.grow.as_deref(),
        patch_on_off,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "subHide",
        b.and_then(|b| b.sub_hide.as_deref()),
        a.sub_hide.as_deref(),
        patch_on_off,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "supHide",
        b.and_then(|b| b.sup_hide.as_deref()),
        a.sup_hide.as_deref(),
        patch_on_off,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "ctrlPr",
        b.and_then(|b| b.ctrl_pr.as_deref()),
        a.ctrl_pr.as_deref(),
        patch_ctrl_pr,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_nary(w: &mut Writer<'_>, el: &Elem, b: Option<&m::Nary>, a: &m::Nary) -> R {
    const ORDER: &[&str] = &["naryPr", "sub", "sup", "e"];
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "naryPr",
        b.and_then(|b| b.nary_pr.as_deref()),
        a.nary_pr.as_deref(),
        patch_nary_pr,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "sub",
        b.and_then(|b| b.sub.as_deref()),
        a.sub.as_deref(),
        patch_o_math_arg,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "sup",
        b.and_then(|b| b.sup.as_deref()),
        a.sup.as_deref(),
        patch_o_math_arg,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "e",
        b.and_then(|b| b.e.as_deref()),
        a.e.as_deref(),
        patch_o_math_arg,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_phant_pr(
    w: &mut Writer<'_>,
    el: &Elem,
    b: Option<&m::PhantPr>,
    a: &m::PhantPr,
) -> R {
    const ORDER: &[&str] = &["show", "zeroWid", "zeroAsc", "zeroDesc", "transp", "ctrlPr"];
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "show",
        b.and_then(|b| b.show.as_deref()),
        a.show.as_deref(),
        patch_on_off,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "zeroWid",
        b.and_then(|b| b.zero_wid.as_deref()),
        a.zero_wid.as_deref(),
        patch_on_off,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "zeroAsc",
        b.and_then(|b| b.zero_asc.as_deref()),
        a.zero_asc.as_deref(),
        patch_on_off,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "zeroDesc",
        b.and_then(|b| b.zero_desc.as_deref()),
        a.zero_desc.as_deref(),
        patch_on_off,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "transp",
        b.and_then(|b| b.transp.as_deref()),
        a.transp.as_deref(),
        patch_on_off,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "ctrlPr",
        b.and_then(|b| b.ctrl_pr.as_deref()),
        a.ctrl_pr.as_deref(),
        patch_ctrl_pr,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_phant(w: &mut Writer<'_>, el: &Elem, b: Option<&m::Phant>, a: &m::Phant) -> R {
    const ORDER: &[&str] = &["phantPr", "e"];
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "phantPr",
        b.and_then(|b| b.phant_pr.as_deref()),
        a.phant_pr.as_deref(),
        patch_phant_pr,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "e",
        b.and_then(|b| b.e.as_deref()),
        a.e.as_deref(),
        patch_o_math_arg,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_rad_pr(w: &mut Writer<'_>, el: &Elem, b: Option<&m::RadPr>, a: &m::RadPr) -> R {
    const ORDER: &[&str] = &["degHide", "ctrlPr"];
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "degHide",
        b.and_then(|b| b.deg_hide.as_deref()),
        a.deg_hide.as_deref(),
        patch_on_off,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "ctrlPr",
        b.and_then(|b| b.ctrl_pr.as_deref()),
        a.ctrl_pr.as_deref(),
        patch_ctrl_pr,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_rad(w: &mut Writer<'_>, el: &Elem, b: Option<&m::Rad>, a: &m::Rad) -> R {
    const ORDER: &[&str] = &["radPr", "deg", "e"];
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "radPr",
        b.and_then(|b| b.rad_pr.as_deref()),
        a.rad_pr.as_deref(),
        patch_rad_pr,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "deg",
        b.and_then(|b| b.deg.as_deref()),
        a.deg.as_deref(),
        patch_o_math_arg,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "e",
        b.and_then(|b| b.e.as_deref()),
        a.e.as_deref(),
        patch_o_math_arg,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_s_pre_pr(
    w: &mut Writer<'_>,
    el: &Elem,
    b: Option<&m::SPrePr>,
    a: &m::SPrePr,
) -> R {
    const ORDER: &[&str] = &["ctrlPr"];
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "ctrlPr",
        b.and_then(|b| b.ctrl_pr.as_deref()),
        a.ctrl_pr.as_deref(),
        patch_ctrl_pr,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_s_pre(w: &mut Writer<'_>, el: &Elem, b: Option<&m::SPre>, a: &m::SPre) -> R {
    const ORDER: &[&str] = &["sPrePr", "sub", "sup", "e"];
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "sPrePr",
        b.and_then(|b| b.s_pre_pr.as_deref()),
        a.s_pre_pr.as_deref(),
        patch_s_pre_pr,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "sub",
        b.and_then(|b| b.sub.as_deref()),
        a.sub.as_deref(),
        patch_o_math_arg,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "sup",
        b.and_then(|b| b.sup.as_deref()),
        a.sup.as_deref(),
        patch_o_math_arg,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "e",
        b.and_then(|b| b.e.as_deref()),
        a.e.as_deref(),
        patch_o_math_arg,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_s_sub_pr(
    w: &mut Writer<'_>,
    el: &Elem,
    b: Option<&m::SSubPr>,
    a: &m::SSubPr,
) -> R {
    const ORDER: &[&str] = &["ctrlPr"];
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "ctrlPr",
        b.and_then(|b| b.ctrl_pr.as_deref()),
        a.ctrl_pr.as_deref(),
        patch_ctrl_pr,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_s_sub(w: &mut Writer<'_>, el: &Elem, b: Option<&m::SSub>, a: &m::SSub) -> R {
    const ORDER: &[&str] = &["sSubPr", "e", "sub"];
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "sSubPr",
        b.and_then(|b| b.s_sub_pr.as_deref()),
        a.s_sub_pr.as_deref(),
        patch_s_sub_pr,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "e",
        b.and_then(|b| b.e.as_deref()),
        a.e.as_deref(),
        patch_o_math_arg,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "sub",
        b.and_then(|b| b.sub.as_deref()),
        a.sub.as_deref(),
        patch_o_math_arg,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_s_sub_sup_pr(
    w: &mut Writer<'_>,
    el: &Elem,
    b: Option<&m::SSubSupPr>,
    a: &m::SSubSupPr,
) -> R {
    const ORDER: &[&str] = &["alnScr", "ctrlPr"];
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "alnScr",
        b.and_then(|b| b.aln_scr.as_deref()),
        a.aln_scr.as_deref(),
        patch_on_off,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "ctrlPr",
        b.and_then(|b| b.ctrl_pr.as_deref()),
        a.ctrl_pr.as_deref(),
        patch_ctrl_pr,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_s_sub_sup(
    w: &mut Writer<'_>,
    el: &Elem,
    b: Option<&m::SSubSup>,
    a: &m::SSubSup,
) -> R {
    const ORDER: &[&str] = &["sSubSupPr", "e", "sub", "sup"];
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "sSubSupPr",
        b.and_then(|b| b.s_sub_sup_pr.as_deref()),
        a.s_sub_sup_pr.as_deref(),
        patch_s_sub_sup_pr,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "e",
        b.and_then(|b| b.e.as_deref()),
        a.e.as_deref(),
        patch_o_math_arg,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "sub",
        b.and_then(|b| b.sub.as_deref()),
        a.sub.as_deref(),
        patch_o_math_arg,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "sup",
        b.and_then(|b| b.sup.as_deref()),
        a.sup.as_deref(),
        patch_o_math_arg,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_s_sup_pr(
    w: &mut Writer<'_>,
    el: &Elem,
    b: Option<&m::SSupPr>,
    a: &m::SSupPr,
) -> R {
    const ORDER: &[&str] = &["ctrlPr"];
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "ctrlPr",
        b.and_then(|b| b.ctrl_pr.as_deref()),
        a.ctrl_pr.as_deref(),
        patch_ctrl_pr,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_s_sup(w: &mut Writer<'_>, el: &Elem, b: Option<&m::SSup>, a: &m::SSup) -> R {
    const ORDER: &[&str] = &["sSupPr", "e", "sup"];
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "sSupPr",
        b.and_then(|b| b.s_sup_pr.as_deref()),
        a.s_sup_pr.as_deref(),
        patch_s_sup_pr,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "e",
        b.and_then(|b| b.e.as_deref()),
        a.e.as_deref(),
        patch_o_math_arg,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "sup",
        b.and_then(|b| b.sup.as_deref()),
        a.sup.as_deref(),
        patch_o_math_arg,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_o_math_arg_pr(
    w: &mut Writer<'_>,
    el: &Elem,
    b: Option<&m::OMathArgPr>,
    a: &m::OMathArgPr,
) -> R {
    const ORDER: &[&str] = &["argSz"];
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "argSz",
        b.and_then(|b| b.arg_sz.as_deref()),
        a.arg_sz.as_deref(),
        patch_integer2,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_o_math_arg(
    w: &mut Writer<'_>,
    el: &Elem,
    b: Option<&m::OMathArg>,
    a: &m::OMathArg,
) -> R {
    const ORDER: &[&str] = &[
        "argPr",
        "acc",
        "bar",
        "box",
        "borderBox",
        "d",
        "eqArr",
        "f",
        "func",
        "groupChr",
        "limLow",
        "limUpp",
        "m",
        "nary",
        "phant",
        "rad",
        "sPre",
        "sSub",
        "sSubSup",
        "sSup",
        "r",
        "ctrlPr",
    ];
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "argPr",
        b.and_then(|b| b.arg_pr.as_deref()),
        a.arg_pr.as_deref(),
        patch_o_math_arg_pr,
    )?;
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "ctrlPr",
        b.and_then(|b| b.ctrl_pr.as_deref()),
        a.ctrl_pr.as_deref(),
        patch_ctrl_pr,
    )?;
    sync_items(
        w,
        el,
        ORDER,
        &[
            (NS_M, "m", "acc"),
            (NS_M, "m", "bar"),
            (NS_M, "m", "box"),
            (NS_M, "m", "borderBox"),
            (NS_M, "m", "d"),
            (NS_M, "m", "eqArr"),
            (NS_M, "m", "f"),
            (NS_M, "m", "func"),
            (NS_M, "m", "groupChr"),
            (NS_M, "m", "limLow"),
            (NS_M, "m", "limUpp"),
            (NS_M, "m", "m"),
            (NS_M, "m", "nary"),
            (NS_M, "m", "phant"),
            (NS_M, "m", "rad"),
            (NS_M, "m", "sPre"),
            (NS_M, "m", "sSub"),
            (NS_M, "m", "sSubSup"),
            (NS_M, "m", "sSup"),
            (NS_M, "m", "r"),
        ],
        b.map_or(&[], |b| b.items.as_slice()),
        &a.items,
        o_math_arg_item_name,
        patch_o_math_arg_item,
    )?;
    let _ = (&b, &a);
    Ok(())
}

fn o_math_arg_item_name(
    i: &m::OMathArgItem,
) -> (&'static [&'static str], &'static str, &'static str) {
    match i {
        m::OMathArgItem::Acc(_) => (NS_M, "m", "acc"),
        m::OMathArgItem::Bar(_) => (NS_M, "m", "bar"),
        m::OMathArgItem::Box(_) => (NS_M, "m", "box"),
        m::OMathArgItem::BorderBox(_) => (NS_M, "m", "borderBox"),
        m::OMathArgItem::D(_) => (NS_M, "m", "d"),
        m::OMathArgItem::EqArr(_) => (NS_M, "m", "eqArr"),
        m::OMathArgItem::F(_) => (NS_M, "m", "f"),
        m::OMathArgItem::Func(_) => (NS_M, "m", "func"),
        m::OMathArgItem::GroupChr(_) => (NS_M, "m", "groupChr"),
        m::OMathArgItem::LimLow(_) => (NS_M, "m", "limLow"),
        m::OMathArgItem::LimUpp(_) => (NS_M, "m", "limUpp"),
        m::OMathArgItem::M(_) => (NS_M, "m", "m"),
        m::OMathArgItem::Nary(_) => (NS_M, "m", "nary"),
        m::OMathArgItem::Phant(_) => (NS_M, "m", "phant"),
        m::OMathArgItem::Rad(_) => (NS_M, "m", "rad"),
        m::OMathArgItem::SPre(_) => (NS_M, "m", "sPre"),
        m::OMathArgItem::SSub(_) => (NS_M, "m", "sSub"),
        m::OMathArgItem::SSubSup(_) => (NS_M, "m", "sSubSup"),
        m::OMathArgItem::SSup(_) => (NS_M, "m", "sSup"),
        m::OMathArgItem::R(_) => (NS_M, "m", "r"),
    }
}

fn patch_o_math_arg_item(
    w: &mut Writer<'_>,
    el: &Elem,
    b: Option<&m::OMathArgItem>,
    a: &m::OMathArgItem,
) -> R {
    match a {
        m::OMathArgItem::Acc(a) => patch_acc(
            w,
            el,
            match b {
                Some(m::OMathArgItem::Acc(b)) => Some(&**b),
                _ => None,
            },
            a,
        ),
        m::OMathArgItem::Bar(a) => patch_bar(
            w,
            el,
            match b {
                Some(m::OMathArgItem::Bar(b)) => Some(&**b),
                _ => None,
            },
            a,
        ),
        m::OMathArgItem::Box(a) => patch_box_type(
            w,
            el,
            match b {
                Some(m::OMathArgItem::Box(b)) => Some(&**b),
                _ => None,
            },
            a,
        ),
        m::OMathArgItem::BorderBox(a) => patch_border_box(
            w,
            el,
            match b {
                Some(m::OMathArgItem::BorderBox(b)) => Some(&**b),
                _ => None,
            },
            a,
        ),
        m::OMathArgItem::D(a) => patch_d(
            w,
            el,
            match b {
                Some(m::OMathArgItem::D(b)) => Some(&**b),
                _ => None,
            },
            a,
        ),
        m::OMathArgItem::EqArr(a) => patch_eq_arr(
            w,
            el,
            match b {
                Some(m::OMathArgItem::EqArr(b)) => Some(&**b),
                _ => None,
            },
            a,
        ),
        m::OMathArgItem::F(a) => patch_f(
            w,
            el,
            match b {
                Some(m::OMathArgItem::F(b)) => Some(&**b),
                _ => None,
            },
            a,
        ),
        m::OMathArgItem::Func(a) => patch_func(
            w,
            el,
            match b {
                Some(m::OMathArgItem::Func(b)) => Some(&**b),
                _ => None,
            },
            a,
        ),
        m::OMathArgItem::GroupChr(a) => patch_group_chr(
            w,
            el,
            match b {
                Some(m::OMathArgItem::GroupChr(b)) => Some(&**b),
                _ => None,
            },
            a,
        ),
        m::OMathArgItem::LimLow(a) => patch_lim_low(
            w,
            el,
            match b {
                Some(m::OMathArgItem::LimLow(b)) => Some(&**b),
                _ => None,
            },
            a,
        ),
        m::OMathArgItem::LimUpp(a) => patch_lim_upp(
            w,
            el,
            match b {
                Some(m::OMathArgItem::LimUpp(b)) => Some(&**b),
                _ => None,
            },
            a,
        ),
        m::OMathArgItem::M(a) => patch_m(
            w,
            el,
            match b {
                Some(m::OMathArgItem::M(b)) => Some(&**b),
                _ => None,
            },
            a,
        ),
        m::OMathArgItem::Nary(a) => patch_nary(
            w,
            el,
            match b {
                Some(m::OMathArgItem::Nary(b)) => Some(&**b),
                _ => None,
            },
            a,
        ),
        m::OMathArgItem::Phant(a) => patch_phant(
            w,
            el,
            match b {
                Some(m::OMathArgItem::Phant(b)) => Some(&**b),
                _ => None,
            },
            a,
        ),
        m::OMathArgItem::Rad(a) => patch_rad(
            w,
            el,
            match b {
                Some(m::OMathArgItem::Rad(b)) => Some(&**b),
                _ => None,
            },
            a,
        ),
        m::OMathArgItem::SPre(a) => patch_s_pre(
            w,
            el,
            match b {
                Some(m::OMathArgItem::SPre(b)) => Some(&**b),
                _ => None,
            },
            a,
        ),
        m::OMathArgItem::SSub(a) => patch_s_sub(
            w,
            el,
            match b {
                Some(m::OMathArgItem::SSub(b)) => Some(&**b),
                _ => None,
            },
            a,
        ),
        m::OMathArgItem::SSubSup(a) => patch_s_sub_sup(
            w,
            el,
            match b {
                Some(m::OMathArgItem::SSubSup(b)) => Some(&**b),
                _ => None,
            },
            a,
        ),
        m::OMathArgItem::SSup(a) => patch_s_sup(
            w,
            el,
            match b {
                Some(m::OMathArgItem::SSup(b)) => Some(&**b),
                _ => None,
            },
            a,
        ),
        m::OMathArgItem::R(a) => patch_r(
            w,
            el,
            match b {
                Some(m::OMathArgItem::R(b)) => Some(&**b),
                _ => None,
            },
            a,
        ),
    }
}

pub(crate) fn patch_o_math_jc(
    w: &mut Writer<'_>,
    el: &Elem,
    b: Option<&m::OMathJc>,
    a: &m::OMathJc,
) -> R {
    let name = attr_name(w, el, NS_M, "m", "val", a.val.is_some())?;
    w.attr(el, &name, b.and_then(|b| b.val.as_ref()), a.val.as_ref())?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_o_math_para_pr(
    w: &mut Writer<'_>,
    el: &Elem,
    b: Option<&m::OMathParaPr>,
    a: &m::OMathParaPr,
) -> R {
    const ORDER: &[&str] = &["jc"];
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "jc",
        b.and_then(|b| b.jc.as_deref()),
        a.jc.as_deref(),
        patch_o_math_jc,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_o_math_para(
    w: &mut Writer<'_>,
    el: &Elem,
    b: Option<&m::OMathPara>,
    a: &m::OMathPara,
) -> R {
    const ORDER: &[&str] = &["oMathParaPr", "oMath"];
    w.sync_child(
        el,
        NS_M,
        "m",
        ORDER,
        "oMathParaPr",
        b.and_then(|b| b.o_math_para_pr.as_deref()),
        a.o_math_para_pr.as_deref(),
        patch_o_math_para_pr,
    )?;
    sync_many(
        w,
        el,
        NS_M,
        "m",
        ORDER,
        "oMath",
        b.map_or(&[], |b| b.o_math.as_slice()),
        &a.o_math,
        patch_o_math,
    )?;
    let _ = (&b, &a);
    Ok(())
}

pub(crate) fn patch_o_math(w: &mut Writer<'_>, el: &Elem, b: Option<&m::OMath>, a: &m::OMath) -> R {
    const ORDER: &[&str] = &[
        "acc",
        "bar",
        "box",
        "borderBox",
        "d",
        "eqArr",
        "f",
        "func",
        "groupChr",
        "limLow",
        "limUpp",
        "m",
        "nary",
        "phant",
        "rad",
        "sPre",
        "sSub",
        "sSubSup",
        "sSup",
        "r",
    ];
    sync_items(
        w,
        el,
        ORDER,
        &[
            (NS_M, "m", "acc"),
            (NS_M, "m", "bar"),
            (NS_M, "m", "box"),
            (NS_M, "m", "borderBox"),
            (NS_M, "m", "d"),
            (NS_M, "m", "eqArr"),
            (NS_M, "m", "f"),
            (NS_M, "m", "func"),
            (NS_M, "m", "groupChr"),
            (NS_M, "m", "limLow"),
            (NS_M, "m", "limUpp"),
            (NS_M, "m", "m"),
            (NS_M, "m", "nary"),
            (NS_M, "m", "phant"),
            (NS_M, "m", "rad"),
            (NS_M, "m", "sPre"),
            (NS_M, "m", "sSub"),
            (NS_M, "m", "sSubSup"),
            (NS_M, "m", "sSup"),
            (NS_M, "m", "r"),
        ],
        b.map_or(&[], |b| b.items.as_slice()),
        &a.items,
        o_math_item_name,
        patch_o_math_item,
    )?;
    let _ = (&b, &a);
    Ok(())
}

fn o_math_item_name(i: &m::OMathItem) -> (&'static [&'static str], &'static str, &'static str) {
    match i {
        m::OMathItem::Acc(_) => (NS_M, "m", "acc"),
        m::OMathItem::Bar(_) => (NS_M, "m", "bar"),
        m::OMathItem::Box(_) => (NS_M, "m", "box"),
        m::OMathItem::BorderBox(_) => (NS_M, "m", "borderBox"),
        m::OMathItem::D(_) => (NS_M, "m", "d"),
        m::OMathItem::EqArr(_) => (NS_M, "m", "eqArr"),
        m::OMathItem::F(_) => (NS_M, "m", "f"),
        m::OMathItem::Func(_) => (NS_M, "m", "func"),
        m::OMathItem::GroupChr(_) => (NS_M, "m", "groupChr"),
        m::OMathItem::LimLow(_) => (NS_M, "m", "limLow"),
        m::OMathItem::LimUpp(_) => (NS_M, "m", "limUpp"),
        m::OMathItem::M(_) => (NS_M, "m", "m"),
        m::OMathItem::Nary(_) => (NS_M, "m", "nary"),
        m::OMathItem::Phant(_) => (NS_M, "m", "phant"),
        m::OMathItem::Rad(_) => (NS_M, "m", "rad"),
        m::OMathItem::SPre(_) => (NS_M, "m", "sPre"),
        m::OMathItem::SSub(_) => (NS_M, "m", "sSub"),
        m::OMathItem::SSubSup(_) => (NS_M, "m", "sSubSup"),
        m::OMathItem::SSup(_) => (NS_M, "m", "sSup"),
        m::OMathItem::R(_) => (NS_M, "m", "r"),
    }
}

fn patch_o_math_item(
    w: &mut Writer<'_>,
    el: &Elem,
    b: Option<&m::OMathItem>,
    a: &m::OMathItem,
) -> R {
    match a {
        m::OMathItem::Acc(a) => patch_acc(
            w,
            el,
            match b {
                Some(m::OMathItem::Acc(b)) => Some(&**b),
                _ => None,
            },
            a,
        ),
        m::OMathItem::Bar(a) => patch_bar(
            w,
            el,
            match b {
                Some(m::OMathItem::Bar(b)) => Some(&**b),
                _ => None,
            },
            a,
        ),
        m::OMathItem::Box(a) => patch_box_type(
            w,
            el,
            match b {
                Some(m::OMathItem::Box(b)) => Some(&**b),
                _ => None,
            },
            a,
        ),
        m::OMathItem::BorderBox(a) => patch_border_box(
            w,
            el,
            match b {
                Some(m::OMathItem::BorderBox(b)) => Some(&**b),
                _ => None,
            },
            a,
        ),
        m::OMathItem::D(a) => patch_d(
            w,
            el,
            match b {
                Some(m::OMathItem::D(b)) => Some(&**b),
                _ => None,
            },
            a,
        ),
        m::OMathItem::EqArr(a) => patch_eq_arr(
            w,
            el,
            match b {
                Some(m::OMathItem::EqArr(b)) => Some(&**b),
                _ => None,
            },
            a,
        ),
        m::OMathItem::F(a) => patch_f(
            w,
            el,
            match b {
                Some(m::OMathItem::F(b)) => Some(&**b),
                _ => None,
            },
            a,
        ),
        m::OMathItem::Func(a) => patch_func(
            w,
            el,
            match b {
                Some(m::OMathItem::Func(b)) => Some(&**b),
                _ => None,
            },
            a,
        ),
        m::OMathItem::GroupChr(a) => patch_group_chr(
            w,
            el,
            match b {
                Some(m::OMathItem::GroupChr(b)) => Some(&**b),
                _ => None,
            },
            a,
        ),
        m::OMathItem::LimLow(a) => patch_lim_low(
            w,
            el,
            match b {
                Some(m::OMathItem::LimLow(b)) => Some(&**b),
                _ => None,
            },
            a,
        ),
        m::OMathItem::LimUpp(a) => patch_lim_upp(
            w,
            el,
            match b {
                Some(m::OMathItem::LimUpp(b)) => Some(&**b),
                _ => None,
            },
            a,
        ),
        m::OMathItem::M(a) => patch_m(
            w,
            el,
            match b {
                Some(m::OMathItem::M(b)) => Some(&**b),
                _ => None,
            },
            a,
        ),
        m::OMathItem::Nary(a) => patch_nary(
            w,
            el,
            match b {
                Some(m::OMathItem::Nary(b)) => Some(&**b),
                _ => None,
            },
            a,
        ),
        m::OMathItem::Phant(a) => patch_phant(
            w,
            el,
            match b {
                Some(m::OMathItem::Phant(b)) => Some(&**b),
                _ => None,
            },
            a,
        ),
        m::OMathItem::Rad(a) => patch_rad(
            w,
            el,
            match b {
                Some(m::OMathItem::Rad(b)) => Some(&**b),
                _ => None,
            },
            a,
        ),
        m::OMathItem::SPre(a) => patch_s_pre(
            w,
            el,
            match b {
                Some(m::OMathItem::SPre(b)) => Some(&**b),
                _ => None,
            },
            a,
        ),
        m::OMathItem::SSub(a) => patch_s_sub(
            w,
            el,
            match b {
                Some(m::OMathItem::SSub(b)) => Some(&**b),
                _ => None,
            },
            a,
        ),
        m::OMathItem::SSubSup(a) => patch_s_sub_sup(
            w,
            el,
            match b {
                Some(m::OMathItem::SSubSup(b)) => Some(&**b),
                _ => None,
            },
            a,
        ),
        m::OMathItem::SSup(a) => patch_s_sup(
            w,
            el,
            match b {
                Some(m::OMathItem::SSup(b)) => Some(&**b),
                _ => None,
            },
            a,
        ),
        m::OMathItem::R(a) => patch_r(
            w,
            el,
            match b {
                Some(m::OMathItem::R(b)) => Some(&**b),
                _ => None,
            },
            a,
        ),
    }
}
