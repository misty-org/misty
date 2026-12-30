// Generated once from ms-odrawxml-20.xsd by a tool that is not in this repository. Edit by hand, with care.
//! The reader for this namespace's types.

#[allow(unused_imports)] // Each namespace uses its own few of these.
use misty_slides_model::chart::{c16::*, OpenList, Open};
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
    pub(crate) fn c16_chart_unique_id(&mut self, el: &Elem) -> Res<ChartUniqueID> {
        let mut e = el.clone();
        let mut out = ChartUniqueID::default();
        out.val = self.r.required(&mut e, "val", |_: &String| true)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c16_chart_data_point_unique_id_map_entry(&mut self, el: &Elem) -> Res<ChartDataPointUniqueIDMapEntry> {
        let e = el.clone();
        let mut out = ChartDataPointUniqueIDMapEntry::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "ptidx" if child.in_namespace(NS_C16) => {
                    if out.ptidx.is_some() {
                        self.dup(&child);
                    } else {
                        out.ptidx = self.leaf_typed::<u32>(&child)?;
                    }
                }
                "uniqueID" if child.in_namespace(NS_C16) => {
                    if out.unique_id.is_some() {
                        self.dup(&child);
                    } else {
                        out.unique_id = Some(Box::new(self.c16_chart_unique_id(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.ptidx.is_none() {
            self.r.note(K::MissingRequired, el, Some("ptidx"));
        }
        if out.unique_id.is_none() {
            self.r.note(K::MissingRequired, el, Some("uniqueID"));
        }
        Ok(out)
    }

    pub(crate) fn c16_chart_data_point_unique_id_map(&mut self, el: &Elem) -> Res<ChartDataPointUniqueIDMap> {
        let e = el.clone();
        let mut out = ChartDataPointUniqueIDMap::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "ptentry" if child.in_namespace(NS_C16) => {
                    out.ptentry.push(self.c16_chart_data_point_unique_id_map_entry(&child)?);
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c16_boolean_false(&mut self, el: &Elem) -> Res<BooleanFalse> {
        let mut e = el.clone();
        let mut out = BooleanFalse::default();
        out.val = self.r.attr::<bool>(&mut e, "val")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c16_category_filter_exception(&mut self, el: &Elem) -> Res<CategoryFilterException> {
        let e = el.clone();
        let mut out = CategoryFilterException::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "uniqueId" if child.in_namespace(NS_C16) => {
                    if out.unique_id.is_some() {
                        self.dup(&child);
                    } else {
                        out.unique_id = Some(Box::new(self.c16_chart_unique_id(&child)?));
                    }
                }
                "spPr" if child.in_namespace(NS_C16) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "explosion" if child.in_namespace(NS_C16) => {
                    if out.explosion.is_some() {
                        self.dup(&child);
                    } else {
                        out.explosion = Some(Box::new(self.c_unsigned_int(&child)?));
                    }
                }
                "invertIfNegative" if child.in_namespace(NS_C16) => {
                    if out.invert_if_negative.is_some() {
                        self.dup(&child);
                    } else {
                        out.invert_if_negative = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "bubble3D" if child.in_namespace(NS_C16) => {
                    if out.bubble3_d.is_some() {
                        self.dup(&child);
                    } else {
                        out.bubble3_d = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "marker" if child.in_namespace(NS_C16) => {
                    if out.marker.is_some() {
                        self.dup(&child);
                    } else {
                        out.marker = Some(Box::new(self.c_marker(&child)?));
                    }
                }
                "dLbl" if child.in_namespace(NS_C16) => {
                    if out.d_lbl.is_some() {
                        self.dup(&child);
                    } else {
                        out.d_lbl = Some(Box::new(self.c_d_lbl(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.unique_id.is_none() {
            self.r.note(K::MissingRequired, el, Some("uniqueId"));
        }
        Ok(out)
    }

    pub(crate) fn c16_category_filter_exceptions(&mut self, el: &Elem) -> Res<CategoryFilterExceptions> {
        let e = el.clone();
        let mut out = CategoryFilterExceptions::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "categoryFilterException" if child.in_namespace(NS_C16) => {
                    out.category_filter_exception.push(self.c16_category_filter_exception(&child)?);
                }
                _ => self.other(&child),
            }
        }
        if out.category_filter_exception.is_empty() {
            self.r.note(K::MissingRequired, el, Some("categoryFilterException"));
        }
        Ok(out)
    }

    pub(crate) fn c16_pivot_options16(&mut self, el: &Elem) -> Res<PivotOptions16> {
        let e = el.clone();
        let mut out = PivotOptions16::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "showExpandCollapseFieldButtons" if child.in_namespace(NS_C16) => {
                    if out.show_expand_collapse_field_buttons.is_some() {
                        self.dup(&child);
                    } else {
                        out.show_expand_collapse_field_buttons = Some(Box::new(self.c16_boolean_false(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

}
