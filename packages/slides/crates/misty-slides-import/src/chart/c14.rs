// Generated once from ms-odrawxml-10.xsd by a tool that is not in this repository. Edit by hand, with care.
//! The reader for this namespace's types.

#[allow(unused_imports)] // Each namespace uses its own few of these.
use misty_slides_model::chart::{c14::*, OpenList, Open};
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
    pub(crate) fn c14_boolean_false(&mut self, el: &Elem) -> Res<BooleanFalse> {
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

    pub(crate) fn c14_invert_solid_fill_fmt(&mut self, el: &Elem) -> Res<InvertSolidFillFmt> {
        let e = el.clone();
        let mut out = InvertSolidFillFmt::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "spPr" if child.in_namespace(NS_C14) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.sp_pr.is_none() {
            self.r.note(K::MissingRequired, el, Some("spPr"));
        }
        Ok(out)
    }

    pub(crate) fn c14_pivot_options(&mut self, el: &Elem) -> Res<PivotOptions> {
        let e = el.clone();
        let mut out = PivotOptions::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "dropZoneFilter" if child.in_namespace(NS_C14) => {
                    if out.drop_zone_filter.is_some() {
                        self.dup(&child);
                    } else {
                        out.drop_zone_filter = Some(Box::new(self.c14_boolean_false(&child)?));
                    }
                }
                "dropZoneCategories" if child.in_namespace(NS_C14) => {
                    if out.drop_zone_categories.is_some() {
                        self.dup(&child);
                    } else {
                        out.drop_zone_categories = Some(Box::new(self.c14_boolean_false(&child)?));
                    }
                }
                "dropZoneData" if child.in_namespace(NS_C14) => {
                    if out.drop_zone_data.is_some() {
                        self.dup(&child);
                    } else {
                        out.drop_zone_data = Some(Box::new(self.c14_boolean_false(&child)?));
                    }
                }
                "dropZoneSeries" if child.in_namespace(NS_C14) => {
                    if out.drop_zone_series.is_some() {
                        self.dup(&child);
                    } else {
                        out.drop_zone_series = Some(Box::new(self.c14_boolean_false(&child)?));
                    }
                }
                "dropZonesVisible" if child.in_namespace(NS_C14) => {
                    if out.drop_zones_visible.is_some() {
                        self.dup(&child);
                    } else {
                        out.drop_zones_visible = Some(Box::new(self.c14_boolean_false(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c14_style(&mut self, el: &Elem) -> Res<Style> {
        let mut e = el.clone();
        let mut out = Style::default();
        out.val = self.r.required(&mut e, "val", |v: &u8| *v >= 101 && *v <= 148)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

}
