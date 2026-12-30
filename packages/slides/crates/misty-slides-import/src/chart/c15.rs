// Generated once from ms-odrawxml-13.xsd by a tool that is not in this repository. Edit by hand, with care.
//! The reader for this namespace's types.

#[allow(unused_imports)] // Each namespace uses its own few of these.
use misty_slides_model::chart::{c15::*, OpenList, Open};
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
    pub(crate) fn c15_full_ref(&mut self, el: &Elem) -> Res<FullRef> {
        let e = el.clone();
        let mut out = FullRef::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "sqref" if child.in_namespace(NS_C15) => {
                    if out.sqref.is_some() {
                        self.dup(&child);
                    } else {
                        out.sqref = self.leaf_text(&child)?;
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.sqref.is_none() {
            self.r.note(K::MissingRequired, el, Some("sqref"));
        }
        Ok(out)
    }

    pub(crate) fn c15_level_ref(&mut self, el: &Elem) -> Res<LevelRef> {
        let e = el.clone();
        let mut out = LevelRef::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "sqref" if child.in_namespace(NS_C15) => {
                    if out.sqref.is_some() {
                        self.dup(&child);
                    } else {
                        out.sqref = self.leaf_text(&child)?;
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.sqref.is_none() {
            self.r.note(K::MissingRequired, el, Some("sqref"));
        }
        Ok(out)
    }

    pub(crate) fn c15_formula_ref(&mut self, el: &Elem) -> Res<FormulaRef> {
        let e = el.clone();
        let mut out = FormulaRef::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "sqref" if child.in_namespace(NS_C15) => {
                    if out.sqref.is_some() {
                        self.dup(&child);
                    } else {
                        out.sqref = self.leaf_text(&child)?;
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.sqref.is_none() {
            self.r.note(K::MissingRequired, el, Some("sqref"));
        }
        Ok(out)
    }

    pub(crate) fn c15_filtered_series_title(&mut self, el: &Elem) -> Res<FilteredSeriesTitle> {
        let e = el.clone();
        let mut out = FilteredSeriesTitle::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "tx" if child.in_namespace(NS_C15) => {
                    if out.tx.is_some() {
                        self.dup(&child);
                    } else {
                        out.tx = Some(Box::new(self.c_ser_tx(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.tx.is_none() {
            self.r.note(K::MissingRequired, el, Some("tx"));
        }
        Ok(out)
    }

    pub(crate) fn c15_filtered_category_title(&mut self, el: &Elem) -> Res<FilteredCategoryTitle> {
        let e = el.clone();
        let mut out = FilteredCategoryTitle::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "cat" if child.in_namespace(NS_C15) => {
                    if out.cat.is_some() {
                        self.dup(&child);
                    } else {
                        out.cat = Some(Box::new(self.c_ax_data_source(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.cat.is_none() {
            self.r.note(K::MissingRequired, el, Some("cat"));
        }
        Ok(out)
    }

    pub(crate) fn c15_filtered_bar_ser(&mut self, el: &Elem) -> Res<FilteredBarSer> {
        let e = el.clone();
        let mut out = FilteredBarSer::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "ser" if child.in_namespace(NS_C15) => {
                    if out.ser.is_some() {
                        self.dup(&child);
                    } else {
                        out.ser = Some(Box::new(self.c_bar_ser(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.ser.is_none() {
            self.r.note(K::MissingRequired, el, Some("ser"));
        }
        Ok(out)
    }

    pub(crate) fn c15_filtered_line_ser(&mut self, el: &Elem) -> Res<FilteredLineSer> {
        let e = el.clone();
        let mut out = FilteredLineSer::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "ser" if child.in_namespace(NS_C15) => {
                    if out.ser.is_some() {
                        self.dup(&child);
                    } else {
                        out.ser = Some(Box::new(self.c_line_ser(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.ser.is_none() {
            self.r.note(K::MissingRequired, el, Some("ser"));
        }
        Ok(out)
    }

    pub(crate) fn c15_filtered_scatter_ser(&mut self, el: &Elem) -> Res<FilteredScatterSer> {
        let e = el.clone();
        let mut out = FilteredScatterSer::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "ser" if child.in_namespace(NS_C15) => {
                    if out.ser.is_some() {
                        self.dup(&child);
                    } else {
                        out.ser = Some(Box::new(self.c_scatter_ser(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.ser.is_none() {
            self.r.note(K::MissingRequired, el, Some("ser"));
        }
        Ok(out)
    }

    pub(crate) fn c15_filtered_area_ser(&mut self, el: &Elem) -> Res<FilteredAreaSer> {
        let e = el.clone();
        let mut out = FilteredAreaSer::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "ser" if child.in_namespace(NS_C15) => {
                    if out.ser.is_some() {
                        self.dup(&child);
                    } else {
                        out.ser = Some(Box::new(self.c_area_ser(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.ser.is_none() {
            self.r.note(K::MissingRequired, el, Some("ser"));
        }
        Ok(out)
    }

    pub(crate) fn c15_filtered_pie_ser(&mut self, el: &Elem) -> Res<FilteredPieSer> {
        let e = el.clone();
        let mut out = FilteredPieSer::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "ser" if child.in_namespace(NS_C15) => {
                    if out.ser.is_some() {
                        self.dup(&child);
                    } else {
                        out.ser = Some(Box::new(self.c_pie_ser(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.ser.is_none() {
            self.r.note(K::MissingRequired, el, Some("ser"));
        }
        Ok(out)
    }

    pub(crate) fn c15_filtered_bubble_ser(&mut self, el: &Elem) -> Res<FilteredBubbleSer> {
        let e = el.clone();
        let mut out = FilteredBubbleSer::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "ser" if child.in_namespace(NS_C15) => {
                    if out.ser.is_some() {
                        self.dup(&child);
                    } else {
                        out.ser = Some(Box::new(self.c_bubble_ser(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.ser.is_none() {
            self.r.note(K::MissingRequired, el, Some("ser"));
        }
        Ok(out)
    }

    pub(crate) fn c15_filtered_radar_ser(&mut self, el: &Elem) -> Res<FilteredRadarSer> {
        let e = el.clone();
        let mut out = FilteredRadarSer::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "ser" if child.in_namespace(NS_C15) => {
                    if out.ser.is_some() {
                        self.dup(&child);
                    } else {
                        out.ser = Some(Box::new(self.c_radar_ser(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.ser.is_none() {
            self.r.note(K::MissingRequired, el, Some("ser"));
        }
        Ok(out)
    }

    pub(crate) fn c15_filtered_surface_ser(&mut self, el: &Elem) -> Res<FilteredSurfaceSer> {
        let e = el.clone();
        let mut out = FilteredSurfaceSer::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "ser" if child.in_namespace(NS_C15) => {
                    if out.ser.is_some() {
                        self.dup(&child);
                    } else {
                        out.ser = Some(Box::new(self.c_surface_ser(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.ser.is_none() {
            self.r.note(K::MissingRequired, el, Some("ser"));
        }
        Ok(out)
    }

    pub(crate) fn c15_series_data_labels_range(&mut self, el: &Elem) -> Res<SeriesDataLabelsRange> {
        let e = el.clone();
        let mut out = SeriesDataLabelsRange::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "f" if child.in_namespace(NS_C15) => {
                    if out.f.is_some() {
                        self.dup(&child);
                    } else {
                        out.f = self.leaf_text(&child)?;
                    }
                }
                "dlblRangeCache" if child.in_namespace(NS_C15) => {
                    if out.dlbl_range_cache.is_some() {
                        self.dup(&child);
                    } else {
                        out.dlbl_range_cache = Some(Box::new(self.c_str_data(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.f.is_none() {
            self.r.note(K::MissingRequired, el, Some("f"));
        }
        Ok(out)
    }

    pub(crate) fn c15_category_filter_exception(&mut self, el: &Elem) -> Res<CategoryFilterException> {
        let e = el.clone();
        let mut out = CategoryFilterException::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "sqref" if child.in_namespace(NS_C15) => {
                    if out.sqref.is_some() {
                        self.dup(&child);
                    } else {
                        out.sqref = self.leaf_text(&child)?;
                    }
                }
                "spPr" if child.in_namespace(NS_C15) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "explosion" if child.in_namespace(NS_C15) => {
                    if out.explosion.is_some() {
                        self.dup(&child);
                    } else {
                        out.explosion = Some(Box::new(self.c_unsigned_int(&child)?));
                    }
                }
                "invertIfNegative" if child.in_namespace(NS_C15) => {
                    if out.invert_if_negative.is_some() {
                        self.dup(&child);
                    } else {
                        out.invert_if_negative = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "bubble3D" if child.in_namespace(NS_C15) => {
                    if out.bubble3_d.is_some() {
                        self.dup(&child);
                    } else {
                        out.bubble3_d = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "marker" if child.in_namespace(NS_C15) => {
                    if out.marker.is_some() {
                        self.dup(&child);
                    } else {
                        out.marker = Some(Box::new(self.c_marker(&child)?));
                    }
                }
                "dLbl" if child.in_namespace(NS_C15) => {
                    if out.d_lbl.is_some() {
                        self.dup(&child);
                    } else {
                        out.d_lbl = Some(Box::new(self.c_d_lbl(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.sqref.is_none() {
            self.r.note(K::MissingRequired, el, Some("sqref"));
        }
        Ok(out)
    }

    pub(crate) fn c15_category_filter_exceptions(&mut self, el: &Elem) -> Res<CategoryFilterExceptions> {
        let e = el.clone();
        let mut out = CategoryFilterExceptions::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "categoryFilterException" if child.in_namespace(NS_C15) => {
                    out.category_filter_exception.push(self.c15_category_filter_exception(&child)?);
                }
                _ => self.other(&child),
            }
        }
        if out.category_filter_exception.is_empty() {
            self.r.note(K::MissingRequired, el, Some("categoryFilterException"));
        }
        Ok(out)
    }

    pub(crate) fn c15_data_label_field_table_entry(&mut self, el: &Elem) -> Res<DataLabelFieldTableEntry> {
        let e = el.clone();
        let mut out = DataLabelFieldTableEntry::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "txfldGUID" if child.in_namespace(NS_C15) => {
                    if out.txfld_guid.is_some() {
                        self.dup(&child);
                    } else {
                        out.txfld_guid = self.leaf_text(&child)?;
                    }
                }
                "f" if child.in_namespace(NS_C15) => {
                    if out.f.is_some() {
                        self.dup(&child);
                    } else {
                        out.f = self.leaf_text(&child)?;
                    }
                }
                "dlblFieldTableCache" if child.in_namespace(NS_C15) => {
                    if out.dlbl_field_table_cache.is_some() {
                        self.dup(&child);
                    } else {
                        out.dlbl_field_table_cache = Some(Box::new(self.c_str_data(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.txfld_guid.is_none() {
            self.r.note(K::MissingRequired, el, Some("txfldGUID"));
        }
        if out.f.is_none() {
            self.r.note(K::MissingRequired, el, Some("f"));
        }
        Ok(out)
    }

    pub(crate) fn c15_data_label_field_table(&mut self, el: &Elem) -> Res<DataLabelFieldTable> {
        let e = el.clone();
        let mut out = DataLabelFieldTable::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "dlblFTEntry" if child.in_namespace(NS_C15) => {
                    out.dlbl_ft_entry.push(self.c15_data_label_field_table_entry(&child)?);
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

}
