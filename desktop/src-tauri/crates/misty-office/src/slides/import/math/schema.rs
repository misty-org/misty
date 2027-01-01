// Generated once from the schema by a tool that is not in this repository. Edit by hand, with care.
//! Read `math` from a tree, element by element.

use crate::slides::import::diagram::prelude::*;
use crate::slides::model::math::schema as m;

pub const NS_M: &[&str] = &[
    "http://schemas.openxmlformats.org/officeDocument/2006/math",
    "http://purl.oclc.org/ooxml/officeDocument/math",
];

pub(crate) fn read_integer255(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::Integer255> {
    c.enter()?;
    let mut e = el.clone();
    let out = m::Integer255 {
        val: {
            let name = c.attr_name(&e, NS_M, "val");
            c.attr_range(&mut e, &name, true, 1..=255)?
        },
    };
    c.finish(&e);
    for child in c.children(&e)? {
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_integer2(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::Integer2> {
    c.enter()?;
    let mut e = el.clone();
    let out = m::Integer2 {
        val: {
            let name = c.attr_name(&e, NS_M, "val");
            c.attr_range(&mut e, &name, true, -2..=2)?
        },
    };
    c.finish(&e);
    for child in c.children(&e)? {
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_spacing_rule(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::SpacingRule> {
    c.enter()?;
    let mut e = el.clone();
    let out = m::SpacingRule {
        val: {
            let name = c.attr_name(&e, NS_M, "val");
            c.attr_range(&mut e, &name, true, 0..=4)?
        },
    };
    c.finish(&e);
    for child in c.children(&e)? {
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_un_signed_integer(
    c: &mut SchemaReader<'_, '_>,
    el: &Elem,
) -> Res<m::UnSignedInteger> {
    c.enter()?;
    let mut e = el.clone();
    let out = m::UnSignedInteger {
        val: {
            let name = c.attr_name(&e, NS_M, "val");
            c.attr_required(&mut e, &name)?
        },
    };
    c.finish(&e);
    for child in c.children(&e)? {
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_char(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::Char> {
    c.enter()?;
    let mut e = el.clone();
    let out = m::Char {
        val: {
            let name = c.attr_name(&e, NS_M, "val");
            c.attr_required(&mut e, &name)?
        },
    };
    c.finish(&e);
    for child in c.children(&e)? {
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_on_off(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::OnOff> {
    c.enter()?;
    let mut e = el.clone();
    let out = m::OnOff {
        val: {
            let name = c.attr_name(&e, NS_M, "val");
            c.attr(&mut e, &name)?
        },
    };
    c.finish(&e);
    for child in c.children(&e)? {
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_x_align(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::XAlign> {
    c.enter()?;
    let mut e = el.clone();
    let out = m::XAlign {
        val: {
            let name = c.attr_name(&e, NS_M, "val");
            c.attr_required(&mut e, &name)?
        },
    };
    c.finish(&e);
    for child in c.children(&e)? {
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_y_align(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::YAlign> {
    c.enter()?;
    let mut e = el.clone();
    let out = m::YAlign {
        val: {
            let name = c.attr_name(&e, NS_M, "val");
            c.attr_required(&mut e, &name)?
        },
    };
    c.finish(&e);
    for child in c.children(&e)? {
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_shp(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::Shp> {
    c.enter()?;
    let mut e = el.clone();
    let out = m::Shp {
        val: {
            let name = c.attr_name(&e, NS_M, "val");
            c.attr_required(&mut e, &name)?
        },
    };
    c.finish(&e);
    for child in c.children(&e)? {
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_f_type(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::FType> {
    c.enter()?;
    let mut e = el.clone();
    let out = m::FType {
        val: {
            let name = c.attr_name(&e, NS_M, "val");
            c.attr_required(&mut e, &name)?
        },
    };
    c.finish(&e);
    for child in c.children(&e)? {
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_lim_loc(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::LimLoc> {
    c.enter()?;
    let mut e = el.clone();
    let out = m::LimLoc {
        val: {
            let name = c.attr_name(&e, NS_M, "val");
            c.attr_required(&mut e, &name)?
        },
    };
    c.finish(&e);
    for child in c.children(&e)? {
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_top_bot(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::TopBot> {
    c.enter()?;
    let mut e = el.clone();
    let out = m::TopBot {
        val: {
            let name = c.attr_name(&e, NS_M, "val");
            c.attr_required(&mut e, &name)?
        },
    };
    c.finish(&e);
    for child in c.children(&e)? {
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_script(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::Script> {
    c.enter()?;
    let mut e = el.clone();
    let out = m::Script {
        val: {
            let name = c.attr_name(&e, NS_M, "val");
            c.attr(&mut e, &name)?
        },
    };
    c.finish(&e);
    for child in c.children(&e)? {
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_style(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::Style> {
    c.enter()?;
    let mut e = el.clone();
    let out = m::Style {
        val: {
            let name = c.attr_name(&e, NS_M, "val");
            c.attr(&mut e, &name)?
        },
    };
    c.finish(&e);
    for child in c.children(&e)? {
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_manual_break(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::ManualBreak> {
    c.enter()?;
    let mut e = el.clone();
    let out = m::ManualBreak {
        aln_at: {
            let name = c.attr_name(&e, NS_M, "alnAt");
            c.attr_range(&mut e, &name, false, 1..=255)?
        },
    };
    c.finish(&e);
    for child in c.children(&e)? {
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_rpr(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::RPR> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::RPR::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) {
            match child.local.as_str() {
                "lit" => {
                    if out.lit.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.lit = Some(Box::new(read_on_off(c, &child)?));
                    }
                    continue;
                }
                "nor" => {
                    if out.nor.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.nor = Some(Box::new(read_on_off(c, &child)?));
                    }
                    continue;
                }
                "scr" => {
                    if out.scr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.scr = Some(Box::new(read_script(c, &child)?));
                    }
                    continue;
                }
                "sty" => {
                    if out.sty.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.sty = Some(Box::new(read_style(c, &child)?));
                    }
                    continue;
                }
                "brk" => {
                    if out.brk.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.brk = Some(Box::new(read_manual_break(c, &child)?));
                    }
                    continue;
                }
                "aln" => {
                    if out.aln.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.aln = Some(Box::new(read_on_off(c, &child)?));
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

pub(crate) fn read_text(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::Text> {
    c.enter()?;
    let mut e = el.clone();
    let mut out = m::Text {
        space: c.attr(&mut e, "xml:space")?,
        ..Default::default()
    };
    c.finish(&e);
    out.text = c.text(&e)?;
    c.leave();
    Ok(out)
}

pub(crate) fn read_r(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::R> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::R::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) {
            match child.local.as_str() {
                "rPr" => {
                    if out.r_pr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.r_pr = Some(Box::new(read_rpr(c, &child)?));
                    }
                    continue;
                }
                "t" => {
                    out.items.push(m::RItem::T(Box::new(read_text(c, &child)?)));
                    continue;
                }
                _ => {}
            }
        }
        if child.in_namespace(ns::DML) && child.local == "rPr" {
            if out.a_r_pr.is_some() {
                c.duplicate(&child);
            } else {
                out.a_r_pr = Some(Box::new(read_character(c, &child)?));
            }
            continue;
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_ctrl_pr(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::CtrlPr> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::CtrlPr::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(ns::DML) && child.local == "rPr" {
            if out.a_r_pr.is_some() {
                c.duplicate(&child);
            } else {
                out.a_r_pr = Some(Box::new(read_character(c, &child)?));
            }
            continue;
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_acc_pr(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::AccPr> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::AccPr::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) {
            match child.local.as_str() {
                "chr" => {
                    if out.chr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.chr = Some(Box::new(read_char(c, &child)?));
                    }
                    continue;
                }
                "ctrlPr" => {
                    if out.ctrl_pr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.ctrl_pr = Some(Box::new(read_ctrl_pr(c, &child)?));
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

pub(crate) fn read_acc(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::Acc> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::Acc::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) {
            match child.local.as_str() {
                "accPr" => {
                    if out.acc_pr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.acc_pr = Some(Box::new(read_acc_pr(c, &child)?));
                    }
                    continue;
                }
                "e" => {
                    if out.e.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.e = Some(Box::new(read_o_math_arg(c, &child)?));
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

pub(crate) fn read_bar_pr(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::BarPr> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::BarPr::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) {
            match child.local.as_str() {
                "pos" => {
                    if out.pos.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.pos = Some(Box::new(read_top_bot(c, &child)?));
                    }
                    continue;
                }
                "ctrlPr" => {
                    if out.ctrl_pr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.ctrl_pr = Some(Box::new(read_ctrl_pr(c, &child)?));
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

pub(crate) fn read_bar(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::Bar> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::Bar::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) {
            match child.local.as_str() {
                "barPr" => {
                    if out.bar_pr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.bar_pr = Some(Box::new(read_bar_pr(c, &child)?));
                    }
                    continue;
                }
                "e" => {
                    if out.e.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.e = Some(Box::new(read_o_math_arg(c, &child)?));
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

pub(crate) fn read_box_pr(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::BoxPr> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::BoxPr::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) {
            match child.local.as_str() {
                "opEmu" => {
                    if out.op_emu.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.op_emu = Some(Box::new(read_on_off(c, &child)?));
                    }
                    continue;
                }
                "noBreak" => {
                    if out.no_break.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.no_break = Some(Box::new(read_on_off(c, &child)?));
                    }
                    continue;
                }
                "diff" => {
                    if out.diff.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.diff = Some(Box::new(read_on_off(c, &child)?));
                    }
                    continue;
                }
                "brk" => {
                    if out.brk.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.brk = Some(Box::new(read_manual_break(c, &child)?));
                    }
                    continue;
                }
                "aln" => {
                    if out.aln.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.aln = Some(Box::new(read_on_off(c, &child)?));
                    }
                    continue;
                }
                "ctrlPr" => {
                    if out.ctrl_pr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.ctrl_pr = Some(Box::new(read_ctrl_pr(c, &child)?));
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

pub(crate) fn read_box_type(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::BoxType> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::BoxType::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) {
            match child.local.as_str() {
                "boxPr" => {
                    if out.box_pr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.box_pr = Some(Box::new(read_box_pr(c, &child)?));
                    }
                    continue;
                }
                "e" => {
                    if out.e.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.e = Some(Box::new(read_o_math_arg(c, &child)?));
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

pub(crate) fn read_border_box_pr(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::BorderBoxPr> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::BorderBoxPr::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) {
            match child.local.as_str() {
                "hideTop" => {
                    if out.hide_top.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.hide_top = Some(Box::new(read_on_off(c, &child)?));
                    }
                    continue;
                }
                "hideBot" => {
                    if out.hide_bot.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.hide_bot = Some(Box::new(read_on_off(c, &child)?));
                    }
                    continue;
                }
                "hideLeft" => {
                    if out.hide_left.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.hide_left = Some(Box::new(read_on_off(c, &child)?));
                    }
                    continue;
                }
                "hideRight" => {
                    if out.hide_right.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.hide_right = Some(Box::new(read_on_off(c, &child)?));
                    }
                    continue;
                }
                "strikeH" => {
                    if out.strike_h.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.strike_h = Some(Box::new(read_on_off(c, &child)?));
                    }
                    continue;
                }
                "strikeV" => {
                    if out.strike_v.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.strike_v = Some(Box::new(read_on_off(c, &child)?));
                    }
                    continue;
                }
                "strikeBLTR" => {
                    if out.strike_bltr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.strike_bltr = Some(Box::new(read_on_off(c, &child)?));
                    }
                    continue;
                }
                "strikeTLBR" => {
                    if out.strike_tlbr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.strike_tlbr = Some(Box::new(read_on_off(c, &child)?));
                    }
                    continue;
                }
                "ctrlPr" => {
                    if out.ctrl_pr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.ctrl_pr = Some(Box::new(read_ctrl_pr(c, &child)?));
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

pub(crate) fn read_border_box(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::BorderBox> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::BorderBox::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) {
            match child.local.as_str() {
                "borderBoxPr" => {
                    if out.border_box_pr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.border_box_pr = Some(Box::new(read_border_box_pr(c, &child)?));
                    }
                    continue;
                }
                "e" => {
                    if out.e.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.e = Some(Box::new(read_o_math_arg(c, &child)?));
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

pub(crate) fn read_d_pr(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::DPr> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::DPr::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) {
            match child.local.as_str() {
                "begChr" => {
                    if out.beg_chr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.beg_chr = Some(Box::new(read_char(c, &child)?));
                    }
                    continue;
                }
                "sepChr" => {
                    if out.sep_chr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.sep_chr = Some(Box::new(read_char(c, &child)?));
                    }
                    continue;
                }
                "endChr" => {
                    if out.end_chr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.end_chr = Some(Box::new(read_char(c, &child)?));
                    }
                    continue;
                }
                "grow" => {
                    if out.grow.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.grow = Some(Box::new(read_on_off(c, &child)?));
                    }
                    continue;
                }
                "shp" => {
                    if out.shp.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.shp = Some(Box::new(read_shp(c, &child)?));
                    }
                    continue;
                }
                "ctrlPr" => {
                    if out.ctrl_pr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.ctrl_pr = Some(Box::new(read_ctrl_pr(c, &child)?));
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

pub(crate) fn read_d(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::D> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::D::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) {
            match child.local.as_str() {
                "dPr" => {
                    if out.d_pr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.d_pr = Some(Box::new(read_d_pr(c, &child)?));
                    }
                    continue;
                }
                "e" => {
                    out.e.push(read_o_math_arg(c, &child)?);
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

pub(crate) fn read_eq_arr_pr(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::EqArrPr> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::EqArrPr::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) {
            match child.local.as_str() {
                "baseJc" => {
                    if out.base_jc.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.base_jc = Some(Box::new(read_y_align(c, &child)?));
                    }
                    continue;
                }
                "maxDist" => {
                    if out.max_dist.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.max_dist = Some(Box::new(read_on_off(c, &child)?));
                    }
                    continue;
                }
                "objDist" => {
                    if out.obj_dist.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.obj_dist = Some(Box::new(read_on_off(c, &child)?));
                    }
                    continue;
                }
                "rSpRule" => {
                    if out.r_sp_rule.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.r_sp_rule = Some(Box::new(read_spacing_rule(c, &child)?));
                    }
                    continue;
                }
                "rSp" => {
                    if out.r_sp.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.r_sp = Some(Box::new(read_un_signed_integer(c, &child)?));
                    }
                    continue;
                }
                "ctrlPr" => {
                    if out.ctrl_pr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.ctrl_pr = Some(Box::new(read_ctrl_pr(c, &child)?));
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

pub(crate) fn read_eq_arr(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::EqArr> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::EqArr::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) {
            match child.local.as_str() {
                "eqArrPr" => {
                    if out.eq_arr_pr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.eq_arr_pr = Some(Box::new(read_eq_arr_pr(c, &child)?));
                    }
                    continue;
                }
                "e" => {
                    out.e.push(read_o_math_arg(c, &child)?);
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

pub(crate) fn read_f_pr(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::FPr> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::FPr::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) {
            match child.local.as_str() {
                "type" => {
                    if out.type_.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.type_ = Some(Box::new(read_f_type(c, &child)?));
                    }
                    continue;
                }
                "ctrlPr" => {
                    if out.ctrl_pr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.ctrl_pr = Some(Box::new(read_ctrl_pr(c, &child)?));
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

pub(crate) fn read_f(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::F> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::F::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) {
            match child.local.as_str() {
                "fPr" => {
                    if out.f_pr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.f_pr = Some(Box::new(read_f_pr(c, &child)?));
                    }
                    continue;
                }
                "num" => {
                    if out.num.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.num = Some(Box::new(read_o_math_arg(c, &child)?));
                    }
                    continue;
                }
                "den" => {
                    if out.den.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.den = Some(Box::new(read_o_math_arg(c, &child)?));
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

pub(crate) fn read_func_pr(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::FuncPr> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::FuncPr::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) && child.local == "ctrlPr" {
            if out.ctrl_pr.is_some() {
                c.duplicate(&child);
            } else {
                out.ctrl_pr = Some(Box::new(read_ctrl_pr(c, &child)?));
            }
            continue;
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_func(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::Func> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::Func::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) {
            match child.local.as_str() {
                "funcPr" => {
                    if out.func_pr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.func_pr = Some(Box::new(read_func_pr(c, &child)?));
                    }
                    continue;
                }
                "fName" => {
                    if out.f_name.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.f_name = Some(Box::new(read_o_math_arg(c, &child)?));
                    }
                    continue;
                }
                "e" => {
                    if out.e.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.e = Some(Box::new(read_o_math_arg(c, &child)?));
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

pub(crate) fn read_group_chr_pr(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::GroupChrPr> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::GroupChrPr::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) {
            match child.local.as_str() {
                "chr" => {
                    if out.chr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.chr = Some(Box::new(read_char(c, &child)?));
                    }
                    continue;
                }
                "pos" => {
                    if out.pos.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.pos = Some(Box::new(read_top_bot(c, &child)?));
                    }
                    continue;
                }
                "vertJc" => {
                    if out.vert_jc.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.vert_jc = Some(Box::new(read_top_bot(c, &child)?));
                    }
                    continue;
                }
                "ctrlPr" => {
                    if out.ctrl_pr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.ctrl_pr = Some(Box::new(read_ctrl_pr(c, &child)?));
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

pub(crate) fn read_group_chr(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::GroupChr> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::GroupChr::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) {
            match child.local.as_str() {
                "groupChrPr" => {
                    if out.group_chr_pr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.group_chr_pr = Some(Box::new(read_group_chr_pr(c, &child)?));
                    }
                    continue;
                }
                "e" => {
                    if out.e.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.e = Some(Box::new(read_o_math_arg(c, &child)?));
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

pub(crate) fn read_lim_low_pr(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::LimLowPr> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::LimLowPr::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) && child.local == "ctrlPr" {
            if out.ctrl_pr.is_some() {
                c.duplicate(&child);
            } else {
                out.ctrl_pr = Some(Box::new(read_ctrl_pr(c, &child)?));
            }
            continue;
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_lim_low(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::LimLow> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::LimLow::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) {
            match child.local.as_str() {
                "limLowPr" => {
                    if out.lim_low_pr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.lim_low_pr = Some(Box::new(read_lim_low_pr(c, &child)?));
                    }
                    continue;
                }
                "e" => {
                    if out.e.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.e = Some(Box::new(read_o_math_arg(c, &child)?));
                    }
                    continue;
                }
                "lim" => {
                    if out.lim.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.lim = Some(Box::new(read_o_math_arg(c, &child)?));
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

pub(crate) fn read_lim_upp_pr(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::LimUppPr> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::LimUppPr::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) && child.local == "ctrlPr" {
            if out.ctrl_pr.is_some() {
                c.duplicate(&child);
            } else {
                out.ctrl_pr = Some(Box::new(read_ctrl_pr(c, &child)?));
            }
            continue;
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_lim_upp(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::LimUpp> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::LimUpp::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) {
            match child.local.as_str() {
                "limUppPr" => {
                    if out.lim_upp_pr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.lim_upp_pr = Some(Box::new(read_lim_upp_pr(c, &child)?));
                    }
                    continue;
                }
                "e" => {
                    if out.e.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.e = Some(Box::new(read_o_math_arg(c, &child)?));
                    }
                    continue;
                }
                "lim" => {
                    if out.lim.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.lim = Some(Box::new(read_o_math_arg(c, &child)?));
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

pub(crate) fn read_mc_pr(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::MCPr> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::MCPr::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) {
            match child.local.as_str() {
                "count" => {
                    if out.count.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.count = Some(Box::new(read_integer255(c, &child)?));
                    }
                    continue;
                }
                "mcJc" => {
                    if out.mc_jc.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.mc_jc = Some(Box::new(read_x_align(c, &child)?));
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

pub(crate) fn read_mc(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::MC> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::MC::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) && child.local == "mcPr" {
            if out.mc_pr.is_some() {
                c.duplicate(&child);
            } else {
                out.mc_pr = Some(Box::new(read_mc_pr(c, &child)?));
            }
            continue;
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_mcs(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::MCS> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::MCS::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) && child.local == "mc" {
            out.mc.push(read_mc(c, &child)?);
            continue;
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_m_pr(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::MPr> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::MPr::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) {
            match child.local.as_str() {
                "baseJc" => {
                    if out.base_jc.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.base_jc = Some(Box::new(read_y_align(c, &child)?));
                    }
                    continue;
                }
                "plcHide" => {
                    if out.plc_hide.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.plc_hide = Some(Box::new(read_on_off(c, &child)?));
                    }
                    continue;
                }
                "rSpRule" => {
                    if out.r_sp_rule.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.r_sp_rule = Some(Box::new(read_spacing_rule(c, &child)?));
                    }
                    continue;
                }
                "cGpRule" => {
                    if out.c_gp_rule.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.c_gp_rule = Some(Box::new(read_spacing_rule(c, &child)?));
                    }
                    continue;
                }
                "rSp" => {
                    if out.r_sp.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.r_sp = Some(Box::new(read_un_signed_integer(c, &child)?));
                    }
                    continue;
                }
                "cSp" => {
                    if out.c_sp.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.c_sp = Some(Box::new(read_un_signed_integer(c, &child)?));
                    }
                    continue;
                }
                "cGp" => {
                    if out.c_gp.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.c_gp = Some(Box::new(read_un_signed_integer(c, &child)?));
                    }
                    continue;
                }
                "mcs" => {
                    if out.mcs.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.mcs = Some(Box::new(read_mcs(c, &child)?));
                    }
                    continue;
                }
                "ctrlPr" => {
                    if out.ctrl_pr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.ctrl_pr = Some(Box::new(read_ctrl_pr(c, &child)?));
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

pub(crate) fn read_mr(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::MR> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::MR::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) && child.local == "e" {
            out.e.push(read_o_math_arg(c, &child)?);
            continue;
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_m(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::M> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::M::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) {
            match child.local.as_str() {
                "mPr" => {
                    if out.m_pr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.m_pr = Some(Box::new(read_m_pr(c, &child)?));
                    }
                    continue;
                }
                "mr" => {
                    out.mr.push(read_mr(c, &child)?);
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

pub(crate) fn read_nary_pr(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::NaryPr> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::NaryPr::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) {
            match child.local.as_str() {
                "chr" => {
                    if out.chr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.chr = Some(Box::new(read_char(c, &child)?));
                    }
                    continue;
                }
                "limLoc" => {
                    if out.lim_loc.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.lim_loc = Some(Box::new(read_lim_loc(c, &child)?));
                    }
                    continue;
                }
                "grow" => {
                    if out.grow.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.grow = Some(Box::new(read_on_off(c, &child)?));
                    }
                    continue;
                }
                "subHide" => {
                    if out.sub_hide.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.sub_hide = Some(Box::new(read_on_off(c, &child)?));
                    }
                    continue;
                }
                "supHide" => {
                    if out.sup_hide.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.sup_hide = Some(Box::new(read_on_off(c, &child)?));
                    }
                    continue;
                }
                "ctrlPr" => {
                    if out.ctrl_pr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.ctrl_pr = Some(Box::new(read_ctrl_pr(c, &child)?));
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

pub(crate) fn read_nary(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::Nary> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::Nary::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) {
            match child.local.as_str() {
                "naryPr" => {
                    if out.nary_pr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.nary_pr = Some(Box::new(read_nary_pr(c, &child)?));
                    }
                    continue;
                }
                "sub" => {
                    if out.sub.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.sub = Some(Box::new(read_o_math_arg(c, &child)?));
                    }
                    continue;
                }
                "sup" => {
                    if out.sup.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.sup = Some(Box::new(read_o_math_arg(c, &child)?));
                    }
                    continue;
                }
                "e" => {
                    if out.e.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.e = Some(Box::new(read_o_math_arg(c, &child)?));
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

pub(crate) fn read_phant_pr(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::PhantPr> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::PhantPr::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) {
            match child.local.as_str() {
                "show" => {
                    if out.show.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.show = Some(Box::new(read_on_off(c, &child)?));
                    }
                    continue;
                }
                "zeroWid" => {
                    if out.zero_wid.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.zero_wid = Some(Box::new(read_on_off(c, &child)?));
                    }
                    continue;
                }
                "zeroAsc" => {
                    if out.zero_asc.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.zero_asc = Some(Box::new(read_on_off(c, &child)?));
                    }
                    continue;
                }
                "zeroDesc" => {
                    if out.zero_desc.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.zero_desc = Some(Box::new(read_on_off(c, &child)?));
                    }
                    continue;
                }
                "transp" => {
                    if out.transp.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.transp = Some(Box::new(read_on_off(c, &child)?));
                    }
                    continue;
                }
                "ctrlPr" => {
                    if out.ctrl_pr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.ctrl_pr = Some(Box::new(read_ctrl_pr(c, &child)?));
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

pub(crate) fn read_phant(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::Phant> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::Phant::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) {
            match child.local.as_str() {
                "phantPr" => {
                    if out.phant_pr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.phant_pr = Some(Box::new(read_phant_pr(c, &child)?));
                    }
                    continue;
                }
                "e" => {
                    if out.e.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.e = Some(Box::new(read_o_math_arg(c, &child)?));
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

pub(crate) fn read_rad_pr(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::RadPr> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::RadPr::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) {
            match child.local.as_str() {
                "degHide" => {
                    if out.deg_hide.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.deg_hide = Some(Box::new(read_on_off(c, &child)?));
                    }
                    continue;
                }
                "ctrlPr" => {
                    if out.ctrl_pr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.ctrl_pr = Some(Box::new(read_ctrl_pr(c, &child)?));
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

pub(crate) fn read_rad(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::Rad> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::Rad::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) {
            match child.local.as_str() {
                "radPr" => {
                    if out.rad_pr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.rad_pr = Some(Box::new(read_rad_pr(c, &child)?));
                    }
                    continue;
                }
                "deg" => {
                    if out.deg.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.deg = Some(Box::new(read_o_math_arg(c, &child)?));
                    }
                    continue;
                }
                "e" => {
                    if out.e.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.e = Some(Box::new(read_o_math_arg(c, &child)?));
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

pub(crate) fn read_s_pre_pr(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::SPrePr> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::SPrePr::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) && child.local == "ctrlPr" {
            if out.ctrl_pr.is_some() {
                c.duplicate(&child);
            } else {
                out.ctrl_pr = Some(Box::new(read_ctrl_pr(c, &child)?));
            }
            continue;
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_s_pre(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::SPre> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::SPre::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) {
            match child.local.as_str() {
                "sPrePr" => {
                    if out.s_pre_pr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.s_pre_pr = Some(Box::new(read_s_pre_pr(c, &child)?));
                    }
                    continue;
                }
                "sub" => {
                    if out.sub.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.sub = Some(Box::new(read_o_math_arg(c, &child)?));
                    }
                    continue;
                }
                "sup" => {
                    if out.sup.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.sup = Some(Box::new(read_o_math_arg(c, &child)?));
                    }
                    continue;
                }
                "e" => {
                    if out.e.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.e = Some(Box::new(read_o_math_arg(c, &child)?));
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

pub(crate) fn read_s_sub_pr(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::SSubPr> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::SSubPr::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) && child.local == "ctrlPr" {
            if out.ctrl_pr.is_some() {
                c.duplicate(&child);
            } else {
                out.ctrl_pr = Some(Box::new(read_ctrl_pr(c, &child)?));
            }
            continue;
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_s_sub(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::SSub> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::SSub::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) {
            match child.local.as_str() {
                "sSubPr" => {
                    if out.s_sub_pr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.s_sub_pr = Some(Box::new(read_s_sub_pr(c, &child)?));
                    }
                    continue;
                }
                "e" => {
                    if out.e.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.e = Some(Box::new(read_o_math_arg(c, &child)?));
                    }
                    continue;
                }
                "sub" => {
                    if out.sub.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.sub = Some(Box::new(read_o_math_arg(c, &child)?));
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

pub(crate) fn read_s_sub_sup_pr(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::SSubSupPr> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::SSubSupPr::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) {
            match child.local.as_str() {
                "alnScr" => {
                    if out.aln_scr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.aln_scr = Some(Box::new(read_on_off(c, &child)?));
                    }
                    continue;
                }
                "ctrlPr" => {
                    if out.ctrl_pr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.ctrl_pr = Some(Box::new(read_ctrl_pr(c, &child)?));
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

pub(crate) fn read_s_sub_sup(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::SSubSup> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::SSubSup::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) {
            match child.local.as_str() {
                "sSubSupPr" => {
                    if out.s_sub_sup_pr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.s_sub_sup_pr = Some(Box::new(read_s_sub_sup_pr(c, &child)?));
                    }
                    continue;
                }
                "e" => {
                    if out.e.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.e = Some(Box::new(read_o_math_arg(c, &child)?));
                    }
                    continue;
                }
                "sub" => {
                    if out.sub.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.sub = Some(Box::new(read_o_math_arg(c, &child)?));
                    }
                    continue;
                }
                "sup" => {
                    if out.sup.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.sup = Some(Box::new(read_o_math_arg(c, &child)?));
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

pub(crate) fn read_s_sup_pr(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::SSupPr> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::SSupPr::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) && child.local == "ctrlPr" {
            if out.ctrl_pr.is_some() {
                c.duplicate(&child);
            } else {
                out.ctrl_pr = Some(Box::new(read_ctrl_pr(c, &child)?));
            }
            continue;
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_s_sup(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::SSup> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::SSup::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) {
            match child.local.as_str() {
                "sSupPr" => {
                    if out.s_sup_pr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.s_sup_pr = Some(Box::new(read_s_sup_pr(c, &child)?));
                    }
                    continue;
                }
                "e" => {
                    if out.e.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.e = Some(Box::new(read_o_math_arg(c, &child)?));
                    }
                    continue;
                }
                "sup" => {
                    if out.sup.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.sup = Some(Box::new(read_o_math_arg(c, &child)?));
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

pub(crate) fn read_o_math_arg_pr(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::OMathArgPr> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::OMathArgPr::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) && child.local == "argSz" {
            if out.arg_sz.is_some() {
                c.duplicate(&child);
            } else {
                out.arg_sz = Some(Box::new(read_integer2(c, &child)?));
            }
            continue;
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_o_math_arg(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::OMathArg> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::OMathArg::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) {
            match child.local.as_str() {
                "argPr" => {
                    if out.arg_pr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.arg_pr = Some(Box::new(read_o_math_arg_pr(c, &child)?));
                    }
                    continue;
                }
                "acc" => {
                    out.items
                        .push(m::OMathArgItem::Acc(Box::new(read_acc(c, &child)?)));
                    continue;
                }
                "bar" => {
                    out.items
                        .push(m::OMathArgItem::Bar(Box::new(read_bar(c, &child)?)));
                    continue;
                }
                "box" => {
                    out.items
                        .push(m::OMathArgItem::Box(Box::new(read_box_type(c, &child)?)));
                    continue;
                }
                "borderBox" => {
                    out.items
                        .push(m::OMathArgItem::BorderBox(Box::new(read_border_box(
                            c, &child,
                        )?)));
                    continue;
                }
                "d" => {
                    out.items
                        .push(m::OMathArgItem::D(Box::new(read_d(c, &child)?)));
                    continue;
                }
                "eqArr" => {
                    out.items
                        .push(m::OMathArgItem::EqArr(Box::new(read_eq_arr(c, &child)?)));
                    continue;
                }
                "f" => {
                    out.items
                        .push(m::OMathArgItem::F(Box::new(read_f(c, &child)?)));
                    continue;
                }
                "func" => {
                    out.items
                        .push(m::OMathArgItem::Func(Box::new(read_func(c, &child)?)));
                    continue;
                }
                "groupChr" => {
                    out.items
                        .push(m::OMathArgItem::GroupChr(Box::new(read_group_chr(
                            c, &child,
                        )?)));
                    continue;
                }
                "limLow" => {
                    out.items
                        .push(m::OMathArgItem::LimLow(Box::new(read_lim_low(c, &child)?)));
                    continue;
                }
                "limUpp" => {
                    out.items
                        .push(m::OMathArgItem::LimUpp(Box::new(read_lim_upp(c, &child)?)));
                    continue;
                }
                "m" => {
                    out.items
                        .push(m::OMathArgItem::M(Box::new(read_m(c, &child)?)));
                    continue;
                }
                "nary" => {
                    out.items
                        .push(m::OMathArgItem::Nary(Box::new(read_nary(c, &child)?)));
                    continue;
                }
                "phant" => {
                    out.items
                        .push(m::OMathArgItem::Phant(Box::new(read_phant(c, &child)?)));
                    continue;
                }
                "rad" => {
                    out.items
                        .push(m::OMathArgItem::Rad(Box::new(read_rad(c, &child)?)));
                    continue;
                }
                "sPre" => {
                    out.items
                        .push(m::OMathArgItem::SPre(Box::new(read_s_pre(c, &child)?)));
                    continue;
                }
                "sSub" => {
                    out.items
                        .push(m::OMathArgItem::SSub(Box::new(read_s_sub(c, &child)?)));
                    continue;
                }
                "sSubSup" => {
                    out.items
                        .push(m::OMathArgItem::SSubSup(Box::new(read_s_sub_sup(
                            c, &child,
                        )?)));
                    continue;
                }
                "sSup" => {
                    out.items
                        .push(m::OMathArgItem::SSup(Box::new(read_s_sup(c, &child)?)));
                    continue;
                }
                "r" => {
                    out.items
                        .push(m::OMathArgItem::R(Box::new(read_r(c, &child)?)));
                    continue;
                }
                "ctrlPr" => {
                    if out.ctrl_pr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.ctrl_pr = Some(Box::new(read_ctrl_pr(c, &child)?));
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

pub(crate) fn read_o_math_jc(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::OMathJc> {
    c.enter()?;
    let mut e = el.clone();
    let out = m::OMathJc {
        val: {
            let name = c.attr_name(&e, NS_M, "val");
            c.attr(&mut e, &name)?
        },
    };
    c.finish(&e);
    for child in c.children(&e)? {
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_o_math_para_pr(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::OMathParaPr> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::OMathParaPr::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) && child.local == "jc" {
            if out.jc.is_some() {
                c.duplicate(&child);
            } else {
                out.jc = Some(Box::new(read_o_math_jc(c, &child)?));
            }
            continue;
        }
        c.retained(&child);
    }
    c.leave();
    Ok(out)
}

pub(crate) fn read_o_math_para(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::OMathPara> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::OMathPara::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) {
            match child.local.as_str() {
                "oMathParaPr" => {
                    if out.o_math_para_pr.is_some() {
                        c.duplicate(&child);
                    } else {
                        out.o_math_para_pr = Some(Box::new(read_o_math_para_pr(c, &child)?));
                    }
                    continue;
                }
                "oMath" => {
                    out.o_math.push(read_o_math(c, &child)?);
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

pub(crate) fn read_o_math(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<m::OMath> {
    c.enter()?;
    let e = el.clone();
    let mut out = m::OMath::default();
    c.finish(&e);
    for child in c.children(&e)? {
        if child.in_namespace(NS_M) {
            match child.local.as_str() {
                "acc" => {
                    out.items
                        .push(m::OMathItem::Acc(Box::new(read_acc(c, &child)?)));
                    continue;
                }
                "bar" => {
                    out.items
                        .push(m::OMathItem::Bar(Box::new(read_bar(c, &child)?)));
                    continue;
                }
                "box" => {
                    out.items
                        .push(m::OMathItem::Box(Box::new(read_box_type(c, &child)?)));
                    continue;
                }
                "borderBox" => {
                    out.items
                        .push(m::OMathItem::BorderBox(Box::new(read_border_box(
                            c, &child,
                        )?)));
                    continue;
                }
                "d" => {
                    out.items
                        .push(m::OMathItem::D(Box::new(read_d(c, &child)?)));
                    continue;
                }
                "eqArr" => {
                    out.items
                        .push(m::OMathItem::EqArr(Box::new(read_eq_arr(c, &child)?)));
                    continue;
                }
                "f" => {
                    out.items
                        .push(m::OMathItem::F(Box::new(read_f(c, &child)?)));
                    continue;
                }
                "func" => {
                    out.items
                        .push(m::OMathItem::Func(Box::new(read_func(c, &child)?)));
                    continue;
                }
                "groupChr" => {
                    out.items
                        .push(m::OMathItem::GroupChr(Box::new(read_group_chr(c, &child)?)));
                    continue;
                }
                "limLow" => {
                    out.items
                        .push(m::OMathItem::LimLow(Box::new(read_lim_low(c, &child)?)));
                    continue;
                }
                "limUpp" => {
                    out.items
                        .push(m::OMathItem::LimUpp(Box::new(read_lim_upp(c, &child)?)));
                    continue;
                }
                "m" => {
                    out.items
                        .push(m::OMathItem::M(Box::new(read_m(c, &child)?)));
                    continue;
                }
                "nary" => {
                    out.items
                        .push(m::OMathItem::Nary(Box::new(read_nary(c, &child)?)));
                    continue;
                }
                "phant" => {
                    out.items
                        .push(m::OMathItem::Phant(Box::new(read_phant(c, &child)?)));
                    continue;
                }
                "rad" => {
                    out.items
                        .push(m::OMathItem::Rad(Box::new(read_rad(c, &child)?)));
                    continue;
                }
                "sPre" => {
                    out.items
                        .push(m::OMathItem::SPre(Box::new(read_s_pre(c, &child)?)));
                    continue;
                }
                "sSub" => {
                    out.items
                        .push(m::OMathItem::SSub(Box::new(read_s_sub(c, &child)?)));
                    continue;
                }
                "sSubSup" => {
                    out.items
                        .push(m::OMathItem::SSubSup(Box::new(read_s_sub_sup(c, &child)?)));
                    continue;
                }
                "sSup" => {
                    out.items
                        .push(m::OMathItem::SSup(Box::new(read_s_sup(c, &child)?)));
                    continue;
                }
                "r" => {
                    out.items
                        .push(m::OMathItem::R(Box::new(read_r(c, &child)?)));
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
