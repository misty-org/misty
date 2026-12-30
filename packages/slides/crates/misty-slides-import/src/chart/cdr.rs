// Generated once from dml-chartDrawing.xsd by a tool that is not in this repository. Edit by hand, with care.
//! The reader for this namespace's types.

#[allow(unused_imports)] // Each namespace uses its own few of these.
use misty_slides_model::chart::{cdr::*, OpenList, Open};
#[allow(unused_imports)]
use misty_slides_model::chart::{c, c14, c15, c16, c16r3, cdr, cdr14, cs, cx};
#[allow(unused_imports)]
use misty_slides_model::properties::Float64;

#[allow(unused_imports)]
use super::{ChartBound, ChartReader, K, Res, percent_or_number, NS_C, NS_C14, NS_C15, NS_C16, NS_C16AC, NS_C16R2, NS_C16R3, NS_CDR, NS_CDR14, NS_CS, NS_CX, NS_MC};
#[allow(unused_imports)]
use crate::properties::Elem;
#[allow(unused_imports)]
use crate::properties::ns;

impl ChartReader<'_, '_> {
    pub(crate) fn cdr_shape_non_visual(&mut self, el: &Elem) -> Res<ShapeNonVisual> {
        let e = el.clone();
        let mut out = ShapeNonVisual::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "cNvPr" if child.in_namespace(NS_CDR) => {
                    if out.c_nv_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.c_nv_pr = Some(self.retain(&child));
                    }
                }
                "cNvSpPr" if child.in_namespace(NS_CDR) => {
                    if out.c_nv_sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.c_nv_sp_pr = Some(self.retain(&child));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.c_nv_pr.is_none() {
            self.r.note(K::MissingRequired, el, Some("cNvPr"));
        }
        if out.c_nv_sp_pr.is_none() {
            self.r.note(K::MissingRequired, el, Some("cNvSpPr"));
        }
        Ok(out)
    }

    pub(crate) fn cdr_shape(&mut self, el: &Elem) -> Res<Shape> {
        let mut e = el.clone();
        let mut out = Shape::default();
        out.macro_ = self.r.attr::<String>(&mut e, "macro")?;
        out.textlink = self.r.attr::<String>(&mut e, "textlink")?;
        out.f_locks_text = self.r.attr::<bool>(&mut e, "fLocksText")?;
        out.f_published = self.r.attr::<bool>(&mut e, "fPublished")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "nvSpPr" if child.in_namespace(NS_CDR) => {
                    if out.nv_sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.nv_sp_pr = Some(Box::new(self.cdr_shape_non_visual(&child)?));
                    }
                }
                "spPr" if child.in_namespace(NS_CDR) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "style" if child.in_namespace(NS_CDR) => {
                    if out.style.is_some() {
                        self.dup(&child);
                    } else {
                        out.style = Some(self.retain(&child));
                    }
                }
                "txBody" if child.in_namespace(NS_CDR) => {
                    if out.tx_body.is_some() {
                        self.dup(&child);
                    } else {
                        out.tx_body = Some(self.text_body(&child)?);
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.nv_sp_pr.is_none() {
            self.r.note(K::MissingRequired, el, Some("nvSpPr"));
        }
        if out.sp_pr.is_none() {
            self.r.note(K::MissingRequired, el, Some("spPr"));
        }
        Ok(out)
    }

    pub(crate) fn cdr_connector_non_visual(&mut self, el: &Elem) -> Res<ConnectorNonVisual> {
        let e = el.clone();
        let mut out = ConnectorNonVisual::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "cNvPr" if child.in_namespace(NS_CDR) => {
                    if out.c_nv_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.c_nv_pr = Some(self.retain(&child));
                    }
                }
                "cNvCxnSpPr" if child.in_namespace(NS_CDR) => {
                    if out.c_nv_cxn_sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.c_nv_cxn_sp_pr = Some(self.retain(&child));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.c_nv_pr.is_none() {
            self.r.note(K::MissingRequired, el, Some("cNvPr"));
        }
        if out.c_nv_cxn_sp_pr.is_none() {
            self.r.note(K::MissingRequired, el, Some("cNvCxnSpPr"));
        }
        Ok(out)
    }

    pub(crate) fn cdr_connector(&mut self, el: &Elem) -> Res<Connector> {
        let mut e = el.clone();
        let mut out = Connector::default();
        out.macro_ = self.r.attr::<String>(&mut e, "macro")?;
        out.f_published = self.r.attr::<bool>(&mut e, "fPublished")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "nvCxnSpPr" if child.in_namespace(NS_CDR) => {
                    if out.nv_cxn_sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.nv_cxn_sp_pr = Some(Box::new(self.cdr_connector_non_visual(&child)?));
                    }
                }
                "spPr" if child.in_namespace(NS_CDR) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "style" if child.in_namespace(NS_CDR) => {
                    if out.style.is_some() {
                        self.dup(&child);
                    } else {
                        out.style = Some(self.retain(&child));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.nv_cxn_sp_pr.is_none() {
            self.r.note(K::MissingRequired, el, Some("nvCxnSpPr"));
        }
        if out.sp_pr.is_none() {
            self.r.note(K::MissingRequired, el, Some("spPr"));
        }
        Ok(out)
    }

    pub(crate) fn cdr_picture_non_visual(&mut self, el: &Elem) -> Res<PictureNonVisual> {
        let e = el.clone();
        let mut out = PictureNonVisual::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "cNvPr" if child.in_namespace(NS_CDR) => {
                    if out.c_nv_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.c_nv_pr = Some(self.retain(&child));
                    }
                }
                "cNvPicPr" if child.in_namespace(NS_CDR) => {
                    if out.c_nv_pic_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.c_nv_pic_pr = Some(self.retain(&child));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.c_nv_pr.is_none() {
            self.r.note(K::MissingRequired, el, Some("cNvPr"));
        }
        if out.c_nv_pic_pr.is_none() {
            self.r.note(K::MissingRequired, el, Some("cNvPicPr"));
        }
        Ok(out)
    }

    pub(crate) fn cdr_picture(&mut self, el: &Elem) -> Res<Picture> {
        let mut e = el.clone();
        let mut out = Picture::default();
        out.macro_ = self.r.attr::<String>(&mut e, "macro")?;
        out.f_published = self.r.attr::<bool>(&mut e, "fPublished")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "nvPicPr" if child.in_namespace(NS_CDR) => {
                    if out.nv_pic_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.nv_pic_pr = Some(Box::new(self.cdr_picture_non_visual(&child)?));
                    }
                }
                "blipFill" if child.in_namespace(NS_CDR) => {
                    if out.blip_fill.is_some() {
                        self.dup(&child);
                    } else {
                        out.blip_fill = Some(self.retain(&child));
                    }
                }
                "spPr" if child.in_namespace(NS_CDR) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "style" if child.in_namespace(NS_CDR) => {
                    if out.style.is_some() {
                        self.dup(&child);
                    } else {
                        out.style = Some(self.retain(&child));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.nv_pic_pr.is_none() {
            self.r.note(K::MissingRequired, el, Some("nvPicPr"));
        }
        if out.blip_fill.is_none() {
            self.r.note(K::MissingRequired, el, Some("blipFill"));
        }
        if out.sp_pr.is_none() {
            self.r.note(K::MissingRequired, el, Some("spPr"));
        }
        Ok(out)
    }

    pub(crate) fn cdr_graphic_frame_non_visual(&mut self, el: &Elem) -> Res<GraphicFrameNonVisual> {
        let e = el.clone();
        let mut out = GraphicFrameNonVisual::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "cNvPr" if child.in_namespace(NS_CDR) => {
                    if out.c_nv_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.c_nv_pr = Some(self.retain(&child));
                    }
                }
                "cNvGraphicFramePr" if child.in_namespace(NS_CDR) => {
                    if out.c_nv_graphic_frame_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.c_nv_graphic_frame_pr = Some(self.retain(&child));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.c_nv_pr.is_none() {
            self.r.note(K::MissingRequired, el, Some("cNvPr"));
        }
        if out.c_nv_graphic_frame_pr.is_none() {
            self.r.note(K::MissingRequired, el, Some("cNvGraphicFramePr"));
        }
        Ok(out)
    }

    pub(crate) fn cdr_graphic_frame(&mut self, el: &Elem) -> Res<GraphicFrame> {
        let mut e = el.clone();
        let mut out = GraphicFrame::default();
        out.macro_ = self.r.attr::<String>(&mut e, "macro")?;
        out.f_published = self.r.attr::<bool>(&mut e, "fPublished")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "nvGraphicFramePr" if child.in_namespace(NS_CDR) => {
                    if out.nv_graphic_frame_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.nv_graphic_frame_pr = Some(Box::new(self.cdr_graphic_frame_non_visual(&child)?));
                    }
                }
                "xfrm" if child.in_namespace(NS_CDR) => {
                    if out.xfrm.is_some() {
                        self.dup(&child);
                    } else {
                        out.xfrm = Some(self.retain(&child));
                    }
                }
                "graphic" if child.in_namespace(ns::DML) => {
                    if out.graphic.is_some() {
                        self.dup(&child);
                    } else {
                        out.graphic = Some(self.retain(&child));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.nv_graphic_frame_pr.is_none() {
            self.r.note(K::MissingRequired, el, Some("nvGraphicFramePr"));
        }
        if out.xfrm.is_none() {
            self.r.note(K::MissingRequired, el, Some("xfrm"));
        }
        if out.graphic.is_none() {
            self.r.note(K::MissingRequired, el, Some("graphic"));
        }
        Ok(out)
    }

    pub(crate) fn cdr_group_shape_non_visual(&mut self, el: &Elem) -> Res<GroupShapeNonVisual> {
        let e = el.clone();
        let mut out = GroupShapeNonVisual::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "cNvPr" if child.in_namespace(NS_CDR) => {
                    if out.c_nv_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.c_nv_pr = Some(self.retain(&child));
                    }
                }
                "cNvGrpSpPr" if child.in_namespace(NS_CDR) => {
                    if out.c_nv_grp_sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.c_nv_grp_sp_pr = Some(self.retain(&child));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.c_nv_pr.is_none() {
            self.r.note(K::MissingRequired, el, Some("cNvPr"));
        }
        if out.c_nv_grp_sp_pr.is_none() {
            self.r.note(K::MissingRequired, el, Some("cNvGrpSpPr"));
        }
        Ok(out)
    }

    pub(crate) fn cdr_group_shape(&mut self, el: &Elem) -> Res<GroupShape> {
        self.enter()?;
        let out = self.cdr_group_shape_inner(el);
        self.leave();
        out
    }

    pub(crate) fn cdr_group_shape_inner(&mut self, el: &Elem) -> Res<GroupShape> {
        let e = el.clone();
        let mut out = GroupShape::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "nvGrpSpPr" if child.in_namespace(NS_CDR) => {
                    if out.nv_grp_sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.nv_grp_sp_pr = Some(Box::new(self.cdr_group_shape_non_visual(&child)?));
                    }
                }
                "grpSpPr" if child.in_namespace(NS_CDR) => {
                    if out.grp_sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.grp_sp_pr = Some(self.retain(&child));
                    }
                }
                "sp" if child.in_namespace(NS_CDR) => {
                    out.choice.push(GroupShapeChoice::Sp(Box::new(self.cdr_shape(&child)?)));
                }
                "grpSp" if child.in_namespace(NS_CDR) => {
                    out.choice.push(GroupShapeChoice::GrpSp(Box::new(self.cdr_group_shape(&child)?)));
                }
                "graphicFrame" if child.in_namespace(NS_CDR) => {
                    out.choice.push(GroupShapeChoice::GraphicFrame(Box::new(self.cdr_graphic_frame(&child)?)));
                }
                "cxnSp" if child.in_namespace(NS_CDR) => {
                    out.choice.push(GroupShapeChoice::CxnSp(Box::new(self.cdr_connector(&child)?)));
                }
                "pic" if child.in_namespace(NS_CDR) => {
                    out.choice.push(GroupShapeChoice::Pic(Box::new(self.cdr_picture(&child)?)));
                }
                _ => self.other(&child),
            }
        }
        if out.nv_grp_sp_pr.is_none() {
            self.r.note(K::MissingRequired, el, Some("nvGrpSpPr"));
        }
        if out.grp_sp_pr.is_none() {
            self.r.note(K::MissingRequired, el, Some("grpSpPr"));
        }
        Ok(out)
    }

    pub(crate) fn cdr_marker(&mut self, el: &Elem) -> Res<Marker> {
        let e = el.clone();
        let mut out = Marker::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "x" if child.in_namespace(NS_CDR) => {
                    if out.x.is_some() {
                        self.dup(&child);
                    } else {
                        out.x = self.leaf_typed::<Float64>(&child)?;
                    }
                }
                "y" if child.in_namespace(NS_CDR) => {
                    if out.y.is_some() {
                        self.dup(&child);
                    } else {
                        out.y = self.leaf_typed::<Float64>(&child)?;
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.x.is_none() {
            self.r.note(K::MissingRequired, el, Some("x"));
        }
        if out.y.is_none() {
            self.r.note(K::MissingRequired, el, Some("y"));
        }
        Ok(out)
    }

    pub(crate) fn cdr_rel_size_anchor(&mut self, el: &Elem) -> Res<RelSizeAnchor> {
        let e = el.clone();
        let mut out = RelSizeAnchor::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "from" if child.in_namespace(NS_CDR) => {
                    if out.from.is_some() {
                        self.dup(&child);
                    } else {
                        out.from = Some(Box::new(self.cdr_marker(&child)?));
                    }
                }
                "to" if child.in_namespace(NS_CDR) => {
                    if out.to.is_some() {
                        self.dup(&child);
                    } else {
                        out.to = Some(Box::new(self.cdr_marker(&child)?));
                    }
                }
                "sp" if child.in_namespace(NS_CDR) => {
                    if out.sp.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp = Some(Box::new(self.cdr_shape(&child)?));
                    }
                }
                "grpSp" if child.in_namespace(NS_CDR) => {
                    if out.grp_sp.is_some() {
                        self.dup(&child);
                    } else {
                        out.grp_sp = Some(Box::new(self.cdr_group_shape(&child)?));
                    }
                }
                "graphicFrame" if child.in_namespace(NS_CDR) => {
                    if out.graphic_frame.is_some() {
                        self.dup(&child);
                    } else {
                        out.graphic_frame = Some(Box::new(self.cdr_graphic_frame(&child)?));
                    }
                }
                "cxnSp" if child.in_namespace(NS_CDR) => {
                    if out.cxn_sp.is_some() {
                        self.dup(&child);
                    } else {
                        out.cxn_sp = Some(Box::new(self.cdr_connector(&child)?));
                    }
                }
                "pic" if child.in_namespace(NS_CDR) => {
                    if out.pic.is_some() {
                        self.dup(&child);
                    } else {
                        out.pic = Some(Box::new(self.cdr_picture(&child)?));
                    }
                }
                "AlternateContent" if child.in_namespace(NS_MC) => {
                    out.alternate_content_part.extend(self.alternate_content_part(&child)?);
                }
                _ => self.other(&child),
            }
        }
        if out.from.is_none() {
            self.r.note(K::MissingRequired, el, Some("from"));
        }
        if out.to.is_none() {
            self.r.note(K::MissingRequired, el, Some("to"));
        }
        Ok(out)
    }

    pub(crate) fn cdr_abs_size_anchor(&mut self, el: &Elem) -> Res<AbsSizeAnchor> {
        let e = el.clone();
        let mut out = AbsSizeAnchor::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "from" if child.in_namespace(NS_CDR) => {
                    if out.from.is_some() {
                        self.dup(&child);
                    } else {
                        out.from = Some(Box::new(self.cdr_marker(&child)?));
                    }
                }
                "ext" if child.in_namespace(NS_CDR) => {
                    if out.ext.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext = Some(self.retain(&child));
                    }
                }
                "sp" if child.in_namespace(NS_CDR) => {
                    if out.sp.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp = Some(Box::new(self.cdr_shape(&child)?));
                    }
                }
                "grpSp" if child.in_namespace(NS_CDR) => {
                    if out.grp_sp.is_some() {
                        self.dup(&child);
                    } else {
                        out.grp_sp = Some(Box::new(self.cdr_group_shape(&child)?));
                    }
                }
                "graphicFrame" if child.in_namespace(NS_CDR) => {
                    if out.graphic_frame.is_some() {
                        self.dup(&child);
                    } else {
                        out.graphic_frame = Some(Box::new(self.cdr_graphic_frame(&child)?));
                    }
                }
                "cxnSp" if child.in_namespace(NS_CDR) => {
                    if out.cxn_sp.is_some() {
                        self.dup(&child);
                    } else {
                        out.cxn_sp = Some(Box::new(self.cdr_connector(&child)?));
                    }
                }
                "pic" if child.in_namespace(NS_CDR) => {
                    if out.pic.is_some() {
                        self.dup(&child);
                    } else {
                        out.pic = Some(Box::new(self.cdr_picture(&child)?));
                    }
                }
                "AlternateContent" if child.in_namespace(NS_MC) => {
                    out.alternate_content_part.extend(self.alternate_content_part(&child)?);
                }
                _ => self.other(&child),
            }
        }
        if out.from.is_none() {
            self.r.note(K::MissingRequired, el, Some("from"));
        }
        if out.ext.is_none() {
            self.r.note(K::MissingRequired, el, Some("ext"));
        }
        Ok(out)
    }

    pub(crate) fn cdr_drawing(&mut self, el: &Elem) -> Res<Drawing> {
        let e = el.clone();
        let mut out = Drawing::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "relSizeAnchor" if child.in_namespace(NS_CDR) => {
                    self.charge(ChartBound::Anchors)?;
                    out.choice.push(DrawingChoice::RelSizeAnchor(Box::new(self.cdr_rel_size_anchor(&child)?)));
                }
                "absSizeAnchor" if child.in_namespace(NS_CDR) => {
                    self.charge(ChartBound::Anchors)?;
                    out.choice.push(DrawingChoice::AbsSizeAnchor(Box::new(self.cdr_abs_size_anchor(&child)?)));
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

}
