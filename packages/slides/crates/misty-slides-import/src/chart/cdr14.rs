// Generated once from ms-odrawxml-08.xsd by a tool that is not in this repository. Edit by hand, with care.
//! The reader for this namespace's types.

#[allow(unused_imports)] // Each namespace uses its own few of these.
use misty_slides_model::chart::{cdr14::*, OpenList, Open};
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
    pub(crate) fn cdr14_application_non_visual_drawing_props(&mut self, el: &Elem) -> Res<ApplicationNonVisualDrawingProps> {
        let mut e = el.clone();
        let mut out = ApplicationNonVisualDrawingProps::default();
        out.macro_ = self.r.attr::<String>(&mut e, "macro")?;
        out.f_published = self.r.attr::<bool>(&mut e, "fPublished")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cdr14_content_part_non_visual(&mut self, el: &Elem) -> Res<ContentPartNonVisual> {
        let e = el.clone();
        let mut out = ContentPartNonVisual::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "cNvPr" if child.in_namespace(NS_CDR14) => {
                    if out.c_nv_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.c_nv_pr = Some(self.retain(&child));
                    }
                }
                "cNvContentPartPr" if child.in_namespace(NS_CDR14) => {
                    if out.c_nv_content_part_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.c_nv_content_part_pr = Some(self.retain(&child));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.c_nv_pr.is_none() {
            self.r.note(K::MissingRequired, el, Some("cNvPr"));
        }
        Ok(out)
    }

    pub(crate) fn cdr14_content_part(&mut self, el: &Elem) -> Res<ContentPart> {
        let mut e = el.clone();
        let mut out = ContentPart::default();
        out.id = self.rel(&mut e, "id", true)?;
        out.bw_mode = self.r.attr::<String>(&mut e, "bwMode")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "nvContentPartPr" if child.in_namespace(NS_CDR14) => {
                    if out.nv_content_part_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.nv_content_part_pr = Some(Box::new(self.cdr14_content_part_non_visual(&child)?));
                    }
                }
                "nvPr" if child.in_namespace(NS_CDR14) => {
                    if out.nv_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.nv_pr = Some(Box::new(self.cdr14_application_non_visual_drawing_props(&child)?));
                    }
                }
                "xfrm" if child.in_namespace(NS_CDR14) => {
                    if out.xfrm.is_some() {
                        self.dup(&child);
                    } else {
                        out.xfrm = Some(self.retain(&child));
                    }
                }
                "extLst" if child.in_namespace(NS_CDR14) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(self.retain(&child));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

}
