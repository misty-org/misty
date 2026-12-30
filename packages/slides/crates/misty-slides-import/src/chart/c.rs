// Generated once from dml-chart.xsd by a tool that is not in this repository. Edit by hand, with care.
//! The reader for this namespace's types.

#[allow(unused_imports)] // Each namespace uses its own few of these.
use misty_slides_model::chart::{c::*, OpenList, Open};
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
    pub(crate) fn c_boolean(&mut self, el: &Elem) -> Res<Boolean> {
        let mut e = el.clone();
        let mut out = Boolean::default();
        out.val = self.r.attr::<bool>(&mut e, "val")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_double(&mut self, el: &Elem) -> Res<Double> {
        let mut e = el.clone();
        let mut out = Double::default();
        out.val = self.r.required(&mut e, "val", |_: &Float64| true)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_unsigned_int(&mut self, el: &Elem) -> Res<UnsignedInt> {
        let mut e = el.clone();
        let mut out = UnsignedInt::default();
        out.val = self.r.required(&mut e, "val", |_: &u32| true)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_rel_id(&mut self, el: &Elem) -> Res<RelId> {
        let mut e = el.clone();
        let mut out = RelId::default();
        out.id = self.rel(&mut e, "id", true)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_extension(&mut self, el: &Elem) -> Res<Extension> {
        let mut e = el.clone();
        let mut out = Extension::default();
        out.uri = self.r.attr::<String>(&mut e, "uri")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            let _ = &child;
            out.items.push(self.ext_item(&child)?);
        }
        Ok(out)
    }

    pub(crate) fn c_extension_list(&mut self, el: &Elem) -> Res<ExtensionList> {
        let e = el.clone();
        let mut out = ExtensionList::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "ext" if child.in_namespace(NS_C) => {
                    self.charge(ChartBound::Extensions)?;
                    out.ext.push(self.c_extension(&child)?);
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_num_val(&mut self, el: &Elem) -> Res<NumVal> {
        let mut e = el.clone();
        let mut out = NumVal::default();
        out.idx = self.r.required(&mut e, "idx", |_: &u32| true)?;
        out.format_code = self.r.attr::<String>(&mut e, "formatCode")?;
        out.formatcode2 = self.qualified_attr::<String>(&mut e, NS_C16R2, "formatcode2", false)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "v" if child.in_namespace(NS_C) => {
                    if out.v.is_some() {
                        self.dup(&child);
                    } else {
                        out.v = self.leaf_text(&child)?;
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.v.is_none() {
            self.r.note(K::MissingRequired, el, Some("v"));
        }
        Ok(out)
    }

    pub(crate) fn c_num_data(&mut self, el: &Elem) -> Res<NumData> {
        let e = el.clone();
        let mut out = NumData::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "formatCode" if child.in_namespace(NS_C) => {
                    if out.format_code.is_some() {
                        self.dup(&child);
                    } else {
                        out.format_code = self.leaf_text(&child)?;
                    }
                }
                "ptCount" if child.in_namespace(NS_C) => {
                    if out.pt_count.is_some() {
                        self.dup(&child);
                    } else {
                        out.pt_count = Some(Box::new(self.c_unsigned_int(&child)?));
                    }
                }
                "pt" if child.in_namespace(NS_C) => {
                    self.charge(ChartBound::Points)?;
                    out.pt.push(self.c_num_val(&child)?);
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        self.check_points(el, out.pt_count.as_ref().and_then(|c| c.val), out.pt.iter().map(|p| p.idx));
        Ok(out)
    }

    pub(crate) fn c_num_ref(&mut self, el: &Elem) -> Res<NumRef> {
        let e = el.clone();
        let mut out = NumRef::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "f" if child.in_namespace(NS_C) => {
                    if out.f.is_some() {
                        self.dup(&child);
                    } else {
                        out.f = self.leaf_text(&child)?;
                    }
                }
                "numCache" if child.in_namespace(NS_C) => {
                    if out.num_cache.is_some() {
                        self.dup(&child);
                    } else {
                        out.num_cache = Some(Box::new(self.c_num_data(&child)?));
                    }
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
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

    pub(crate) fn c_num_data_source(&mut self, el: &Elem) -> Res<NumDataSource> {
        let e = el.clone();
        let mut out = NumDataSource::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "numRef" if child.in_namespace(NS_C) => {
                    if out.num_ref.is_some() {
                        self.dup(&child);
                    } else {
                        out.num_ref = Some(Box::new(self.c_num_ref(&child)?));
                    }
                }
                "numLit" if child.in_namespace(NS_C) => {
                    if out.num_lit.is_some() {
                        self.dup(&child);
                    } else {
                        out.num_lit = Some(Box::new(self.c_num_data(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_str_val(&mut self, el: &Elem) -> Res<StrVal> {
        let mut e = el.clone();
        let mut out = StrVal::default();
        out.idx = self.r.required(&mut e, "idx", |_: &u32| true)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "v" if child.in_namespace(NS_C) => {
                    if out.v.is_some() {
                        self.dup(&child);
                    } else {
                        out.v = self.leaf_text(&child)?;
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.v.is_none() {
            self.r.note(K::MissingRequired, el, Some("v"));
        }
        Ok(out)
    }

    pub(crate) fn c_str_data(&mut self, el: &Elem) -> Res<StrData> {
        let e = el.clone();
        let mut out = StrData::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "ptCount" if child.in_namespace(NS_C) => {
                    if out.pt_count.is_some() {
                        self.dup(&child);
                    } else {
                        out.pt_count = Some(Box::new(self.c_unsigned_int(&child)?));
                    }
                }
                "pt" if child.in_namespace(NS_C) => {
                    self.charge(ChartBound::Points)?;
                    out.pt.push(self.c_str_val(&child)?);
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        self.check_points(el, out.pt_count.as_ref().and_then(|c| c.val), out.pt.iter().map(|p| p.idx));
        Ok(out)
    }

    pub(crate) fn c_str_ref(&mut self, el: &Elem) -> Res<StrRef> {
        let e = el.clone();
        let mut out = StrRef::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "f" if child.in_namespace(NS_C) => {
                    if out.f.is_some() {
                        self.dup(&child);
                    } else {
                        out.f = self.leaf_text(&child)?;
                    }
                }
                "strCache" if child.in_namespace(NS_C) => {
                    if out.str_cache.is_some() {
                        self.dup(&child);
                    } else {
                        out.str_cache = Some(Box::new(self.c_str_data(&child)?));
                    }
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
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

    pub(crate) fn c_tx(&mut self, el: &Elem) -> Res<Tx> {
        let e = el.clone();
        let mut out = Tx::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "strRef" if child.in_namespace(NS_C) => {
                    if out.str_ref.is_some() {
                        self.dup(&child);
                    } else {
                        out.str_ref = Some(Box::new(self.c_str_ref(&child)?));
                    }
                }
                "rich" if child.in_namespace(NS_C) => {
                    if out.rich.is_some() {
                        self.dup(&child);
                    } else {
                        out.rich = Some(self.text_body(&child)?);
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_text_language_id(&mut self, el: &Elem) -> Res<TextLanguageID> {
        let mut e = el.clone();
        let mut out = TextLanguageID::default();
        out.val = self.r.required(&mut e, "val", |_: &String| true)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_lvl(&mut self, el: &Elem) -> Res<Lvl> {
        let e = el.clone();
        let mut out = Lvl::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "pt" if child.in_namespace(NS_C) => {
                    self.charge(ChartBound::Points)?;
                    out.pt.push(self.c_str_val(&child)?);
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_multi_lvl_str_data(&mut self, el: &Elem) -> Res<MultiLvlStrData> {
        let e = el.clone();
        let mut out = MultiLvlStrData::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "ptCount" if child.in_namespace(NS_C) => {
                    if out.pt_count.is_some() {
                        self.dup(&child);
                    } else {
                        out.pt_count = Some(Box::new(self.c_unsigned_int(&child)?));
                    }
                }
                "lvl" if child.in_namespace(NS_C) => {
                    self.charge(ChartBound::Levels)?;
                    out.lvl.push(self.c_lvl(&child)?);
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_multi_lvl_str_ref(&mut self, el: &Elem) -> Res<MultiLvlStrRef> {
        let e = el.clone();
        let mut out = MultiLvlStrRef::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "f" if child.in_namespace(NS_C) => {
                    if out.f.is_some() {
                        self.dup(&child);
                    } else {
                        out.f = self.leaf_text(&child)?;
                    }
                }
                "multiLvlStrCache" if child.in_namespace(NS_C) => {
                    if out.multi_lvl_str_cache.is_some() {
                        self.dup(&child);
                    } else {
                        out.multi_lvl_str_cache = Some(Box::new(self.c_multi_lvl_str_data(&child)?));
                    }
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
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

    pub(crate) fn c_ax_data_source(&mut self, el: &Elem) -> Res<AxDataSource> {
        let e = el.clone();
        let mut out = AxDataSource::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "multiLvlStrRef" if child.in_namespace(NS_C) => {
                    if out.multi_lvl_str_ref.is_some() {
                        self.dup(&child);
                    } else {
                        out.multi_lvl_str_ref = Some(Box::new(self.c_multi_lvl_str_ref(&child)?));
                    }
                }
                "numRef" if child.in_namespace(NS_C) => {
                    if out.num_ref.is_some() {
                        self.dup(&child);
                    } else {
                        out.num_ref = Some(Box::new(self.c_num_ref(&child)?));
                    }
                }
                "numLit" if child.in_namespace(NS_C) => {
                    if out.num_lit.is_some() {
                        self.dup(&child);
                    } else {
                        out.num_lit = Some(Box::new(self.c_num_data(&child)?));
                    }
                }
                "strRef" if child.in_namespace(NS_C) => {
                    if out.str_ref.is_some() {
                        self.dup(&child);
                    } else {
                        out.str_ref = Some(Box::new(self.c_str_ref(&child)?));
                    }
                }
                "strLit" if child.in_namespace(NS_C) => {
                    if out.str_lit.is_some() {
                        self.dup(&child);
                    } else {
                        out.str_lit = Some(Box::new(self.c_str_data(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_ser_tx(&mut self, el: &Elem) -> Res<SerTx> {
        let e = el.clone();
        let mut out = SerTx::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "strRef" if child.in_namespace(NS_C) => {
                    if out.str_ref.is_some() {
                        self.dup(&child);
                    } else {
                        out.str_ref = Some(Box::new(self.c_str_ref(&child)?));
                    }
                }
                "v" if child.in_namespace(NS_C) => {
                    if out.v.is_some() {
                        self.dup(&child);
                    } else {
                        out.v = self.leaf_text(&child)?;
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_layout_target(&mut self, el: &Elem) -> Res<LayoutTarget> {
        let mut e = el.clone();
        let mut out = LayoutTarget::default();
        out.val = self.r.attr::<LayoutTargetValue>(&mut e, "val")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_layout_mode(&mut self, el: &Elem) -> Res<LayoutMode> {
        let mut e = el.clone();
        let mut out = LayoutMode::default();
        out.val = self.r.attr::<LayoutModeValue>(&mut e, "val")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_manual_layout(&mut self, el: &Elem) -> Res<ManualLayout> {
        let e = el.clone();
        let mut out = ManualLayout::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "layoutTarget" if child.in_namespace(NS_C) => {
                    if out.layout_target.is_some() {
                        self.dup(&child);
                    } else {
                        out.layout_target = Some(Box::new(self.c_layout_target(&child)?));
                    }
                }
                "xMode" if child.in_namespace(NS_C) => {
                    if out.x_mode.is_some() {
                        self.dup(&child);
                    } else {
                        out.x_mode = Some(Box::new(self.c_layout_mode(&child)?));
                    }
                }
                "yMode" if child.in_namespace(NS_C) => {
                    if out.y_mode.is_some() {
                        self.dup(&child);
                    } else {
                        out.y_mode = Some(Box::new(self.c_layout_mode(&child)?));
                    }
                }
                "wMode" if child.in_namespace(NS_C) => {
                    if out.w_mode.is_some() {
                        self.dup(&child);
                    } else {
                        out.w_mode = Some(Box::new(self.c_layout_mode(&child)?));
                    }
                }
                "hMode" if child.in_namespace(NS_C) => {
                    if out.h_mode.is_some() {
                        self.dup(&child);
                    } else {
                        out.h_mode = Some(Box::new(self.c_layout_mode(&child)?));
                    }
                }
                "x" if child.in_namespace(NS_C) => {
                    if out.x.is_some() {
                        self.dup(&child);
                    } else {
                        out.x = Some(Box::new(self.c_double(&child)?));
                    }
                }
                "y" if child.in_namespace(NS_C) => {
                    if out.y.is_some() {
                        self.dup(&child);
                    } else {
                        out.y = Some(Box::new(self.c_double(&child)?));
                    }
                }
                "w" if child.in_namespace(NS_C) => {
                    if out.w.is_some() {
                        self.dup(&child);
                    } else {
                        out.w = Some(Box::new(self.c_double(&child)?));
                    }
                }
                "h" if child.in_namespace(NS_C) => {
                    if out.h.is_some() {
                        self.dup(&child);
                    } else {
                        out.h = Some(Box::new(self.c_double(&child)?));
                    }
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_layout(&mut self, el: &Elem) -> Res<Layout> {
        let e = el.clone();
        let mut out = Layout::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "manualLayout" if child.in_namespace(NS_C) => {
                    if out.manual_layout.is_some() {
                        self.dup(&child);
                    } else {
                        out.manual_layout = Some(Box::new(self.c_manual_layout(&child)?));
                    }
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_title(&mut self, el: &Elem) -> Res<Title> {
        let e = el.clone();
        let mut out = Title::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "tx" if child.in_namespace(NS_C) => {
                    if out.tx.is_some() {
                        self.dup(&child);
                    } else {
                        out.tx = Some(Box::new(self.c_tx(&child)?));
                    }
                }
                "layout" if child.in_namespace(NS_C) => {
                    if out.layout.is_some() {
                        self.dup(&child);
                    } else {
                        out.layout = Some(Box::new(self.c_layout(&child)?));
                    }
                }
                "overlay" if child.in_namespace(NS_C) => {
                    if out.overlay.is_some() {
                        self.dup(&child);
                    } else {
                        out.overlay = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "spPr" if child.in_namespace(NS_C) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "txPr" if child.in_namespace(NS_C) => {
                    if out.tx_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.tx_pr = Some(self.text_body(&child)?);
                    }
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_rot_x(&mut self, el: &Elem) -> Res<RotX> {
        let mut e = el.clone();
        let mut out = RotX::default();
        out.val = self.r.attr_in(&mut e, "val", |v: &i8| *v >= -90 && *v <= 90)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_h_percent(&mut self, el: &Elem) -> Res<HPercent> {
        let mut e = el.clone();
        let mut out = HPercent::default();
        out.val = self.r.attr_in(&mut e, "val", |v: &String| percent_or_number(v, 5, 500))?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_rot_y(&mut self, el: &Elem) -> Res<RotY> {
        let mut e = el.clone();
        let mut out = RotY::default();
        out.val = self.r.attr_in(&mut e, "val", |v: &u16| *v <= 360)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_depth_percent(&mut self, el: &Elem) -> Res<DepthPercent> {
        let mut e = el.clone();
        let mut out = DepthPercent::default();
        out.val = self.r.attr_in(&mut e, "val", |v: &String| percent_or_number(v, 20, 2000))?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_perspective(&mut self, el: &Elem) -> Res<Perspective> {
        let mut e = el.clone();
        let mut out = Perspective::default();
        out.val = self.r.attr_in(&mut e, "val", |v: &u8| *v <= 240)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_view3_d(&mut self, el: &Elem) -> Res<View3D> {
        let e = el.clone();
        let mut out = View3D::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "rotX" if child.in_namespace(NS_C) => {
                    if out.rot_x.is_some() {
                        self.dup(&child);
                    } else {
                        out.rot_x = Some(Box::new(self.c_rot_x(&child)?));
                    }
                }
                "hPercent" if child.in_namespace(NS_C) => {
                    if out.h_percent.is_some() {
                        self.dup(&child);
                    } else {
                        out.h_percent = Some(Box::new(self.c_h_percent(&child)?));
                    }
                }
                "rotY" if child.in_namespace(NS_C) => {
                    if out.rot_y.is_some() {
                        self.dup(&child);
                    } else {
                        out.rot_y = Some(Box::new(self.c_rot_y(&child)?));
                    }
                }
                "depthPercent" if child.in_namespace(NS_C) => {
                    if out.depth_percent.is_some() {
                        self.dup(&child);
                    } else {
                        out.depth_percent = Some(Box::new(self.c_depth_percent(&child)?));
                    }
                }
                "rAngAx" if child.in_namespace(NS_C) => {
                    if out.r_ang_ax.is_some() {
                        self.dup(&child);
                    } else {
                        out.r_ang_ax = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "perspective" if child.in_namespace(NS_C) => {
                    if out.perspective.is_some() {
                        self.dup(&child);
                    } else {
                        out.perspective = Some(Box::new(self.c_perspective(&child)?));
                    }
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_surface(&mut self, el: &Elem) -> Res<Surface> {
        let e = el.clone();
        let mut out = Surface::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "thickness" if child.in_namespace(NS_C) => {
                    if out.thickness.is_some() {
                        self.dup(&child);
                    } else {
                        out.thickness = Some(Box::new(self.c_thickness(&child)?));
                    }
                }
                "spPr" if child.in_namespace(NS_C) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "pictureOptions" if child.in_namespace(NS_C) => {
                    if out.picture_options.is_some() {
                        self.dup(&child);
                    } else {
                        out.picture_options = Some(Box::new(self.c_picture_options(&child)?));
                    }
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_thickness(&mut self, el: &Elem) -> Res<Thickness> {
        let mut e = el.clone();
        let mut out = Thickness::default();
        out.val = self.r.required(&mut e, "val", |_: &String| true)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_d_table(&mut self, el: &Elem) -> Res<DTable> {
        let e = el.clone();
        let mut out = DTable::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "showHorzBorder" if child.in_namespace(NS_C) => {
                    if out.show_horz_border.is_some() {
                        self.dup(&child);
                    } else {
                        out.show_horz_border = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "showVertBorder" if child.in_namespace(NS_C) => {
                    if out.show_vert_border.is_some() {
                        self.dup(&child);
                    } else {
                        out.show_vert_border = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "showOutline" if child.in_namespace(NS_C) => {
                    if out.show_outline.is_some() {
                        self.dup(&child);
                    } else {
                        out.show_outline = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "showKeys" if child.in_namespace(NS_C) => {
                    if out.show_keys.is_some() {
                        self.dup(&child);
                    } else {
                        out.show_keys = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "spPr" if child.in_namespace(NS_C) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "txPr" if child.in_namespace(NS_C) => {
                    if out.tx_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.tx_pr = Some(self.text_body(&child)?);
                    }
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_gap_amount(&mut self, el: &Elem) -> Res<GapAmount> {
        let mut e = el.clone();
        let mut out = GapAmount::default();
        out.val = self.r.attr_in(&mut e, "val", |v: &String| percent_or_number(v, 0, 500))?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_overlap(&mut self, el: &Elem) -> Res<Overlap> {
        let mut e = el.clone();
        let mut out = Overlap::default();
        out.val = self.r.attr_in(&mut e, "val", |v: &String| percent_or_number(v, -100, 100))?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_bubble_scale(&mut self, el: &Elem) -> Res<BubbleScale> {
        let mut e = el.clone();
        let mut out = BubbleScale::default();
        out.val = self.r.attr_in(&mut e, "val", |v: &String| percent_or_number(v, 0, 300))?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_size_represents(&mut self, el: &Elem) -> Res<SizeRepresents> {
        let mut e = el.clone();
        let mut out = SizeRepresents::default();
        out.val = self.r.attr::<SizeRepresentsValue>(&mut e, "val")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_first_slice_ang(&mut self, el: &Elem) -> Res<FirstSliceAng> {
        let mut e = el.clone();
        let mut out = FirstSliceAng::default();
        out.val = self.r.attr_in(&mut e, "val", |v: &u16| *v <= 360)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_hole_size(&mut self, el: &Elem) -> Res<HoleSize> {
        let mut e = el.clone();
        let mut out = HoleSize::default();
        out.val = self.r.attr_in(&mut e, "val", |v: &String| percent_or_number(v, 1, 90))?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_split_type(&mut self, el: &Elem) -> Res<SplitType> {
        let mut e = el.clone();
        let mut out = SplitType::default();
        out.val = self.r.attr::<SplitTypeValue>(&mut e, "val")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_cust_split(&mut self, el: &Elem) -> Res<CustSplit> {
        let e = el.clone();
        let mut out = CustSplit::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "secondPiePt" if child.in_namespace(NS_C) => {
                    out.second_pie_pt.push(self.c_unsigned_int(&child)?);
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_second_pie_size(&mut self, el: &Elem) -> Res<SecondPieSize> {
        let mut e = el.clone();
        let mut out = SecondPieSize::default();
        out.val = self.r.attr_in(&mut e, "val", |v: &String| percent_or_number(v, 5, 200))?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_num_fmt(&mut self, el: &Elem) -> Res<NumFmt> {
        let mut e = el.clone();
        let mut out = NumFmt::default();
        out.format_code = self.r.required(&mut e, "formatCode", |_: &String| true)?;
        out.source_linked = self.r.attr::<bool>(&mut e, "sourceLinked")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_lbl_algn(&mut self, el: &Elem) -> Res<LblAlgn> {
        let mut e = el.clone();
        let mut out = LblAlgn::default();
        out.val = self.r.required(&mut e, "val", |_: &LblAlgnValue| true)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_d_lbl_pos(&mut self, el: &Elem) -> Res<DLblPos> {
        let mut e = el.clone();
        let mut out = DLblPos::default();
        out.val = self.r.required(&mut e, "val", |_: &DLblPosValue| true)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_d_lbl(&mut self, el: &Elem) -> Res<DLbl> {
        let e = el.clone();
        let mut out = DLbl::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "idx" if child.in_namespace(NS_C) => {
                    if out.idx.is_some() {
                        self.dup(&child);
                    } else {
                        out.idx = Some(Box::new(self.c_unsigned_int(&child)?));
                    }
                }
                "delete" if child.in_namespace(NS_C) => {
                    if out.delete.is_some() {
                        self.dup(&child);
                    } else {
                        out.delete = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "layout" if child.in_namespace(NS_C) => {
                    if out.layout.is_some() {
                        self.dup(&child);
                    } else {
                        out.layout = Some(Box::new(self.c_layout(&child)?));
                    }
                }
                "tx" if child.in_namespace(NS_C) => {
                    if out.tx.is_some() {
                        self.dup(&child);
                    } else {
                        out.tx = Some(Box::new(self.c_tx(&child)?));
                    }
                }
                "numFmt" if child.in_namespace(NS_C) => {
                    if out.num_fmt.is_some() {
                        self.dup(&child);
                    } else {
                        out.num_fmt = Some(Box::new(self.c_num_fmt(&child)?));
                    }
                }
                "spPr" if child.in_namespace(NS_C) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "txPr" if child.in_namespace(NS_C) => {
                    if out.tx_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.tx_pr = Some(self.text_body(&child)?);
                    }
                }
                "dLblPos" if child.in_namespace(NS_C) => {
                    if out.d_lbl_pos.is_some() {
                        self.dup(&child);
                    } else {
                        out.d_lbl_pos = Some(Box::new(self.c_d_lbl_pos(&child)?));
                    }
                }
                "showLegendKey" if child.in_namespace(NS_C) => {
                    if out.show_legend_key.is_some() {
                        self.dup(&child);
                    } else {
                        out.show_legend_key = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "showVal" if child.in_namespace(NS_C) => {
                    if out.show_val.is_some() {
                        self.dup(&child);
                    } else {
                        out.show_val = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "showCatName" if child.in_namespace(NS_C) => {
                    if out.show_cat_name.is_some() {
                        self.dup(&child);
                    } else {
                        out.show_cat_name = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "showSerName" if child.in_namespace(NS_C) => {
                    if out.show_ser_name.is_some() {
                        self.dup(&child);
                    } else {
                        out.show_ser_name = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "showPercent" if child.in_namespace(NS_C) => {
                    if out.show_percent.is_some() {
                        self.dup(&child);
                    } else {
                        out.show_percent = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "showBubbleSize" if child.in_namespace(NS_C) => {
                    if out.show_bubble_size.is_some() {
                        self.dup(&child);
                    } else {
                        out.show_bubble_size = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "separator" if child.in_namespace(NS_C) => {
                    if out.separator.is_some() {
                        self.dup(&child);
                    } else {
                        out.separator = self.leaf_text(&child)?;
                    }
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.idx.is_none() {
            self.r.note(K::MissingRequired, el, Some("idx"));
        }
        Ok(out)
    }

    pub(crate) fn c_d_lbls(&mut self, el: &Elem) -> Res<DLbls> {
        let e = el.clone();
        let mut out = DLbls::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "dLbl" if child.in_namespace(NS_C) => {
                    self.charge(ChartBound::DataLabels)?;
                    out.d_lbl.push(self.c_d_lbl(&child)?);
                }
                "delete" if child.in_namespace(NS_C) => {
                    if out.delete.is_some() {
                        self.dup(&child);
                    } else {
                        out.delete = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "numFmt" if child.in_namespace(NS_C) => {
                    if out.num_fmt.is_some() {
                        self.dup(&child);
                    } else {
                        out.num_fmt = Some(Box::new(self.c_num_fmt(&child)?));
                    }
                }
                "spPr" if child.in_namespace(NS_C) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "txPr" if child.in_namespace(NS_C) => {
                    if out.tx_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.tx_pr = Some(self.text_body(&child)?);
                    }
                }
                "dLblPos" if child.in_namespace(NS_C) => {
                    if out.d_lbl_pos.is_some() {
                        self.dup(&child);
                    } else {
                        out.d_lbl_pos = Some(Box::new(self.c_d_lbl_pos(&child)?));
                    }
                }
                "showLegendKey" if child.in_namespace(NS_C) => {
                    if out.show_legend_key.is_some() {
                        self.dup(&child);
                    } else {
                        out.show_legend_key = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "showVal" if child.in_namespace(NS_C) => {
                    if out.show_val.is_some() {
                        self.dup(&child);
                    } else {
                        out.show_val = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "showCatName" if child.in_namespace(NS_C) => {
                    if out.show_cat_name.is_some() {
                        self.dup(&child);
                    } else {
                        out.show_cat_name = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "showSerName" if child.in_namespace(NS_C) => {
                    if out.show_ser_name.is_some() {
                        self.dup(&child);
                    } else {
                        out.show_ser_name = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "showPercent" if child.in_namespace(NS_C) => {
                    if out.show_percent.is_some() {
                        self.dup(&child);
                    } else {
                        out.show_percent = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "showBubbleSize" if child.in_namespace(NS_C) => {
                    if out.show_bubble_size.is_some() {
                        self.dup(&child);
                    } else {
                        out.show_bubble_size = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "separator" if child.in_namespace(NS_C) => {
                    if out.separator.is_some() {
                        self.dup(&child);
                    } else {
                        out.separator = self.leaf_text(&child)?;
                    }
                }
                "showLeaderLines" if child.in_namespace(NS_C) => {
                    if out.show_leader_lines.is_some() {
                        self.dup(&child);
                    } else {
                        out.show_leader_lines = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "leaderLines" if child.in_namespace(NS_C) => {
                    if out.leader_lines.is_some() {
                        self.dup(&child);
                    } else {
                        out.leader_lines = Some(Box::new(self.c_chart_lines(&child)?));
                    }
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_marker_style(&mut self, el: &Elem) -> Res<MarkerStyle> {
        let mut e = el.clone();
        let mut out = MarkerStyle::default();
        out.val = self.r.required(&mut e, "val", |_: &MarkerStyleValue| true)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_marker_size(&mut self, el: &Elem) -> Res<MarkerSize> {
        let mut e = el.clone();
        let mut out = MarkerSize::default();
        out.val = self.r.attr_in(&mut e, "val", |v: &u8| *v >= 2 && *v <= 72)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_marker(&mut self, el: &Elem) -> Res<Marker> {
        let e = el.clone();
        let mut out = Marker::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "symbol" if child.in_namespace(NS_C) => {
                    if out.symbol.is_some() {
                        self.dup(&child);
                    } else {
                        out.symbol = Some(Box::new(self.c_marker_style(&child)?));
                    }
                }
                "size" if child.in_namespace(NS_C) => {
                    if out.size.is_some() {
                        self.dup(&child);
                    } else {
                        out.size = Some(Box::new(self.c_marker_size(&child)?));
                    }
                }
                "spPr" if child.in_namespace(NS_C) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_d_pt(&mut self, el: &Elem) -> Res<DPt> {
        let e = el.clone();
        let mut out = DPt::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "idx" if child.in_namespace(NS_C) => {
                    if out.idx.is_some() {
                        self.dup(&child);
                    } else {
                        out.idx = Some(Box::new(self.c_unsigned_int(&child)?));
                    }
                }
                "invertIfNegative" if child.in_namespace(NS_C) => {
                    if out.invert_if_negative.is_some() {
                        self.dup(&child);
                    } else {
                        out.invert_if_negative = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "marker" if child.in_namespace(NS_C) => {
                    if out.marker.is_some() {
                        self.dup(&child);
                    } else {
                        out.marker = Some(Box::new(self.c_marker(&child)?));
                    }
                }
                "bubble3D" if child.in_namespace(NS_C) => {
                    if out.bubble3_d.is_some() {
                        self.dup(&child);
                    } else {
                        out.bubble3_d = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "explosion" if child.in_namespace(NS_C) => {
                    if out.explosion.is_some() {
                        self.dup(&child);
                    } else {
                        out.explosion = Some(Box::new(self.c_unsigned_int(&child)?));
                    }
                }
                "spPr" if child.in_namespace(NS_C) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "pictureOptions" if child.in_namespace(NS_C) => {
                    if out.picture_options.is_some() {
                        self.dup(&child);
                    } else {
                        out.picture_options = Some(Box::new(self.c_picture_options(&child)?));
                    }
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.idx.is_none() {
            self.r.note(K::MissingRequired, el, Some("idx"));
        }
        Ok(out)
    }

    pub(crate) fn c_trendline_type(&mut self, el: &Elem) -> Res<TrendlineType> {
        let mut e = el.clone();
        let mut out = TrendlineType::default();
        out.val = self.r.attr::<TrendlineTypeValue>(&mut e, "val")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_order(&mut self, el: &Elem) -> Res<Order> {
        let mut e = el.clone();
        let mut out = Order::default();
        out.val = self.r.attr_in(&mut e, "val", |v: &u8| *v >= 2 && *v <= 6)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_period(&mut self, el: &Elem) -> Res<Period> {
        let mut e = el.clone();
        let mut out = Period::default();
        out.val = self.r.attr_in(&mut e, "val", |v: &u32| *v >= 2)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_trendline_lbl(&mut self, el: &Elem) -> Res<TrendlineLbl> {
        let e = el.clone();
        let mut out = TrendlineLbl::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "layout" if child.in_namespace(NS_C) => {
                    if out.layout.is_some() {
                        self.dup(&child);
                    } else {
                        out.layout = Some(Box::new(self.c_layout(&child)?));
                    }
                }
                "tx" if child.in_namespace(NS_C) => {
                    if out.tx.is_some() {
                        self.dup(&child);
                    } else {
                        out.tx = Some(Box::new(self.c_tx(&child)?));
                    }
                }
                "numFmt" if child.in_namespace(NS_C) => {
                    if out.num_fmt.is_some() {
                        self.dup(&child);
                    } else {
                        out.num_fmt = Some(Box::new(self.c_num_fmt(&child)?));
                    }
                }
                "spPr" if child.in_namespace(NS_C) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "txPr" if child.in_namespace(NS_C) => {
                    if out.tx_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.tx_pr = Some(self.text_body(&child)?);
                    }
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_trendline(&mut self, el: &Elem) -> Res<Trendline> {
        let e = el.clone();
        let mut out = Trendline::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "name" if child.in_namespace(NS_C) => {
                    if out.name.is_some() {
                        self.dup(&child);
                    } else {
                        out.name = self.leaf_text(&child)?;
                    }
                }
                "spPr" if child.in_namespace(NS_C) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "trendlineType" if child.in_namespace(NS_C) => {
                    if out.trendline_type.is_some() {
                        self.dup(&child);
                    } else {
                        out.trendline_type = Some(Box::new(self.c_trendline_type(&child)?));
                    }
                }
                "order" if child.in_namespace(NS_C) => {
                    if out.order.is_some() {
                        self.dup(&child);
                    } else {
                        out.order = Some(Box::new(self.c_order(&child)?));
                    }
                }
                "period" if child.in_namespace(NS_C) => {
                    if out.period.is_some() {
                        self.dup(&child);
                    } else {
                        out.period = Some(Box::new(self.c_period(&child)?));
                    }
                }
                "forward" if child.in_namespace(NS_C) => {
                    if out.forward.is_some() {
                        self.dup(&child);
                    } else {
                        out.forward = Some(Box::new(self.c_double(&child)?));
                    }
                }
                "backward" if child.in_namespace(NS_C) => {
                    if out.backward.is_some() {
                        self.dup(&child);
                    } else {
                        out.backward = Some(Box::new(self.c_double(&child)?));
                    }
                }
                "intercept" if child.in_namespace(NS_C) => {
                    if out.intercept.is_some() {
                        self.dup(&child);
                    } else {
                        out.intercept = Some(Box::new(self.c_double(&child)?));
                    }
                }
                "dispRSqr" if child.in_namespace(NS_C) => {
                    if out.disp_r_sqr.is_some() {
                        self.dup(&child);
                    } else {
                        out.disp_r_sqr = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "dispEq" if child.in_namespace(NS_C) => {
                    if out.disp_eq.is_some() {
                        self.dup(&child);
                    } else {
                        out.disp_eq = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "trendlineLbl" if child.in_namespace(NS_C) => {
                    if out.trendline_lbl.is_some() {
                        self.dup(&child);
                    } else {
                        out.trendline_lbl = Some(Box::new(self.c_trendline_lbl(&child)?));
                    }
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.trendline_type.is_none() {
            self.r.note(K::MissingRequired, el, Some("trendlineType"));
        }
        Ok(out)
    }

    pub(crate) fn c_err_dir(&mut self, el: &Elem) -> Res<ErrDir> {
        let mut e = el.clone();
        let mut out = ErrDir::default();
        out.val = self.r.required(&mut e, "val", |_: &ErrDirValue| true)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_err_bar_type(&mut self, el: &Elem) -> Res<ErrBarType> {
        let mut e = el.clone();
        let mut out = ErrBarType::default();
        out.val = self.r.attr::<ErrBarTypeValue>(&mut e, "val")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_err_val_type(&mut self, el: &Elem) -> Res<ErrValType> {
        let mut e = el.clone();
        let mut out = ErrValType::default();
        out.val = self.r.attr::<ErrValTypeValue>(&mut e, "val")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_err_bars(&mut self, el: &Elem) -> Res<ErrBars> {
        let e = el.clone();
        let mut out = ErrBars::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "errDir" if child.in_namespace(NS_C) => {
                    if out.err_dir.is_some() {
                        self.dup(&child);
                    } else {
                        out.err_dir = Some(Box::new(self.c_err_dir(&child)?));
                    }
                }
                "errBarType" if child.in_namespace(NS_C) => {
                    if out.err_bar_type.is_some() {
                        self.dup(&child);
                    } else {
                        out.err_bar_type = Some(Box::new(self.c_err_bar_type(&child)?));
                    }
                }
                "errValType" if child.in_namespace(NS_C) => {
                    if out.err_val_type.is_some() {
                        self.dup(&child);
                    } else {
                        out.err_val_type = Some(Box::new(self.c_err_val_type(&child)?));
                    }
                }
                "noEndCap" if child.in_namespace(NS_C) => {
                    if out.no_end_cap.is_some() {
                        self.dup(&child);
                    } else {
                        out.no_end_cap = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "plus" if child.in_namespace(NS_C) => {
                    if out.plus.is_some() {
                        self.dup(&child);
                    } else {
                        out.plus = Some(Box::new(self.c_num_data_source(&child)?));
                    }
                }
                "minus" if child.in_namespace(NS_C) => {
                    if out.minus.is_some() {
                        self.dup(&child);
                    } else {
                        out.minus = Some(Box::new(self.c_num_data_source(&child)?));
                    }
                }
                "val" if child.in_namespace(NS_C) => {
                    if out.val.is_some() {
                        self.dup(&child);
                    } else {
                        out.val = Some(Box::new(self.c_double(&child)?));
                    }
                }
                "spPr" if child.in_namespace(NS_C) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.err_bar_type.is_none() {
            self.r.note(K::MissingRequired, el, Some("errBarType"));
        }
        if out.err_val_type.is_none() {
            self.r.note(K::MissingRequired, el, Some("errValType"));
        }
        Ok(out)
    }

    pub(crate) fn c_up_down_bar(&mut self, el: &Elem) -> Res<UpDownBar> {
        let e = el.clone();
        let mut out = UpDownBar::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "spPr" if child.in_namespace(NS_C) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_up_down_bars(&mut self, el: &Elem) -> Res<UpDownBars> {
        let e = el.clone();
        let mut out = UpDownBars::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "gapWidth" if child.in_namespace(NS_C) => {
                    if out.gap_width.is_some() {
                        self.dup(&child);
                    } else {
                        out.gap_width = Some(Box::new(self.c_gap_amount(&child)?));
                    }
                }
                "upBars" if child.in_namespace(NS_C) => {
                    if out.up_bars.is_some() {
                        self.dup(&child);
                    } else {
                        out.up_bars = Some(Box::new(self.c_up_down_bar(&child)?));
                    }
                }
                "downBars" if child.in_namespace(NS_C) => {
                    if out.down_bars.is_some() {
                        self.dup(&child);
                    } else {
                        out.down_bars = Some(Box::new(self.c_up_down_bar(&child)?));
                    }
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_line_ser(&mut self, el: &Elem) -> Res<LineSer> {
        let e = el.clone();
        let mut out = LineSer::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "idx" if child.in_namespace(NS_C) => {
                    if out.idx.is_some() {
                        self.dup(&child);
                    } else {
                        out.idx = Some(Box::new(self.c_unsigned_int(&child)?));
                    }
                }
                "order" if child.in_namespace(NS_C) => {
                    if out.order.is_some() {
                        self.dup(&child);
                    } else {
                        out.order = Some(Box::new(self.c_unsigned_int(&child)?));
                    }
                }
                "tx" if child.in_namespace(NS_C) => {
                    if out.tx.is_some() {
                        self.dup(&child);
                    } else {
                        out.tx = Some(Box::new(self.c_ser_tx(&child)?));
                    }
                }
                "spPr" if child.in_namespace(NS_C) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "marker" if child.in_namespace(NS_C) => {
                    if out.marker.is_some() {
                        self.dup(&child);
                    } else {
                        out.marker = Some(Box::new(self.c_marker(&child)?));
                    }
                }
                "dPt" if child.in_namespace(NS_C) => {
                    self.charge(ChartBound::DataPoints)?;
                    out.d_pt.push(self.c_d_pt(&child)?);
                }
                "dLbls" if child.in_namespace(NS_C) => {
                    if out.d_lbls.is_some() {
                        self.dup(&child);
                    } else {
                        out.d_lbls = Some(Box::new(self.c_d_lbls(&child)?));
                    }
                }
                "trendline" if child.in_namespace(NS_C) => {
                    out.trendline.push(self.c_trendline(&child)?);
                }
                "errBars" if child.in_namespace(NS_C) => {
                    if out.err_bars.is_some() {
                        self.dup(&child);
                    } else {
                        out.err_bars = Some(Box::new(self.c_err_bars(&child)?));
                    }
                }
                "cat" if child.in_namespace(NS_C) => {
                    if out.cat.is_some() {
                        self.dup(&child);
                    } else {
                        out.cat = Some(Box::new(self.c_ax_data_source(&child)?));
                    }
                }
                "val" if child.in_namespace(NS_C) => {
                    if out.val.is_some() {
                        self.dup(&child);
                    } else {
                        out.val = Some(Box::new(self.c_num_data_source(&child)?));
                    }
                }
                "smooth" if child.in_namespace(NS_C) => {
                    if out.smooth.is_some() {
                        self.dup(&child);
                    } else {
                        out.smooth = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.idx.is_none() {
            self.r.note(K::MissingRequired, el, Some("idx"));
        }
        if out.order.is_none() {
            self.r.note(K::MissingRequired, el, Some("order"));
        }
        Ok(out)
    }

    pub(crate) fn c_scatter_ser(&mut self, el: &Elem) -> Res<ScatterSer> {
        let e = el.clone();
        let mut out = ScatterSer::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "idx" if child.in_namespace(NS_C) => {
                    if out.idx.is_some() {
                        self.dup(&child);
                    } else {
                        out.idx = Some(Box::new(self.c_unsigned_int(&child)?));
                    }
                }
                "order" if child.in_namespace(NS_C) => {
                    if out.order.is_some() {
                        self.dup(&child);
                    } else {
                        out.order = Some(Box::new(self.c_unsigned_int(&child)?));
                    }
                }
                "tx" if child.in_namespace(NS_C) => {
                    if out.tx.is_some() {
                        self.dup(&child);
                    } else {
                        out.tx = Some(Box::new(self.c_ser_tx(&child)?));
                    }
                }
                "spPr" if child.in_namespace(NS_C) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "marker" if child.in_namespace(NS_C) => {
                    if out.marker.is_some() {
                        self.dup(&child);
                    } else {
                        out.marker = Some(Box::new(self.c_marker(&child)?));
                    }
                }
                "dPt" if child.in_namespace(NS_C) => {
                    self.charge(ChartBound::DataPoints)?;
                    out.d_pt.push(self.c_d_pt(&child)?);
                }
                "dLbls" if child.in_namespace(NS_C) => {
                    if out.d_lbls.is_some() {
                        self.dup(&child);
                    } else {
                        out.d_lbls = Some(Box::new(self.c_d_lbls(&child)?));
                    }
                }
                "trendline" if child.in_namespace(NS_C) => {
                    out.trendline.push(self.c_trendline(&child)?);
                }
                "errBars" if child.in_namespace(NS_C) => {
                    out.err_bars.push(self.c_err_bars(&child)?);
                }
                "xVal" if child.in_namespace(NS_C) => {
                    if out.x_val.is_some() {
                        self.dup(&child);
                    } else {
                        out.x_val = Some(Box::new(self.c_ax_data_source(&child)?));
                    }
                }
                "yVal" if child.in_namespace(NS_C) => {
                    if out.y_val.is_some() {
                        self.dup(&child);
                    } else {
                        out.y_val = Some(Box::new(self.c_num_data_source(&child)?));
                    }
                }
                "smooth" if child.in_namespace(NS_C) => {
                    if out.smooth.is_some() {
                        self.dup(&child);
                    } else {
                        out.smooth = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.idx.is_none() {
            self.r.note(K::MissingRequired, el, Some("idx"));
        }
        if out.order.is_none() {
            self.r.note(K::MissingRequired, el, Some("order"));
        }
        Ok(out)
    }

    pub(crate) fn c_radar_ser(&mut self, el: &Elem) -> Res<RadarSer> {
        let e = el.clone();
        let mut out = RadarSer::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "idx" if child.in_namespace(NS_C) => {
                    if out.idx.is_some() {
                        self.dup(&child);
                    } else {
                        out.idx = Some(Box::new(self.c_unsigned_int(&child)?));
                    }
                }
                "order" if child.in_namespace(NS_C) => {
                    if out.order.is_some() {
                        self.dup(&child);
                    } else {
                        out.order = Some(Box::new(self.c_unsigned_int(&child)?));
                    }
                }
                "tx" if child.in_namespace(NS_C) => {
                    if out.tx.is_some() {
                        self.dup(&child);
                    } else {
                        out.tx = Some(Box::new(self.c_ser_tx(&child)?));
                    }
                }
                "spPr" if child.in_namespace(NS_C) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "marker" if child.in_namespace(NS_C) => {
                    if out.marker.is_some() {
                        self.dup(&child);
                    } else {
                        out.marker = Some(Box::new(self.c_marker(&child)?));
                    }
                }
                "dPt" if child.in_namespace(NS_C) => {
                    self.charge(ChartBound::DataPoints)?;
                    out.d_pt.push(self.c_d_pt(&child)?);
                }
                "dLbls" if child.in_namespace(NS_C) => {
                    if out.d_lbls.is_some() {
                        self.dup(&child);
                    } else {
                        out.d_lbls = Some(Box::new(self.c_d_lbls(&child)?));
                    }
                }
                "cat" if child.in_namespace(NS_C) => {
                    if out.cat.is_some() {
                        self.dup(&child);
                    } else {
                        out.cat = Some(Box::new(self.c_ax_data_source(&child)?));
                    }
                }
                "val" if child.in_namespace(NS_C) => {
                    if out.val.is_some() {
                        self.dup(&child);
                    } else {
                        out.val = Some(Box::new(self.c_num_data_source(&child)?));
                    }
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.idx.is_none() {
            self.r.note(K::MissingRequired, el, Some("idx"));
        }
        if out.order.is_none() {
            self.r.note(K::MissingRequired, el, Some("order"));
        }
        Ok(out)
    }

    pub(crate) fn c_bar_ser(&mut self, el: &Elem) -> Res<BarSer> {
        let e = el.clone();
        let mut out = BarSer::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "idx" if child.in_namespace(NS_C) => {
                    if out.idx.is_some() {
                        self.dup(&child);
                    } else {
                        out.idx = Some(Box::new(self.c_unsigned_int(&child)?));
                    }
                }
                "order" if child.in_namespace(NS_C) => {
                    if out.order.is_some() {
                        self.dup(&child);
                    } else {
                        out.order = Some(Box::new(self.c_unsigned_int(&child)?));
                    }
                }
                "tx" if child.in_namespace(NS_C) => {
                    if out.tx.is_some() {
                        self.dup(&child);
                    } else {
                        out.tx = Some(Box::new(self.c_ser_tx(&child)?));
                    }
                }
                "spPr" if child.in_namespace(NS_C) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "invertIfNegative" if child.in_namespace(NS_C) => {
                    if out.invert_if_negative.is_some() {
                        self.dup(&child);
                    } else {
                        out.invert_if_negative = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "pictureOptions" if child.in_namespace(NS_C) => {
                    if out.picture_options.is_some() {
                        self.dup(&child);
                    } else {
                        out.picture_options = Some(Box::new(self.c_picture_options(&child)?));
                    }
                }
                "dPt" if child.in_namespace(NS_C) => {
                    self.charge(ChartBound::DataPoints)?;
                    out.d_pt.push(self.c_d_pt(&child)?);
                }
                "dLbls" if child.in_namespace(NS_C) => {
                    if out.d_lbls.is_some() {
                        self.dup(&child);
                    } else {
                        out.d_lbls = Some(Box::new(self.c_d_lbls(&child)?));
                    }
                }
                "trendline" if child.in_namespace(NS_C) => {
                    out.trendline.push(self.c_trendline(&child)?);
                }
                "errBars" if child.in_namespace(NS_C) => {
                    if out.err_bars.is_some() {
                        self.dup(&child);
                    } else {
                        out.err_bars = Some(Box::new(self.c_err_bars(&child)?));
                    }
                }
                "cat" if child.in_namespace(NS_C) => {
                    if out.cat.is_some() {
                        self.dup(&child);
                    } else {
                        out.cat = Some(Box::new(self.c_ax_data_source(&child)?));
                    }
                }
                "val" if child.in_namespace(NS_C) => {
                    if out.val.is_some() {
                        self.dup(&child);
                    } else {
                        out.val = Some(Box::new(self.c_num_data_source(&child)?));
                    }
                }
                "shape" if child.in_namespace(NS_C) => {
                    if out.shape.is_some() {
                        self.dup(&child);
                    } else {
                        out.shape = Some(Box::new(self.c_shape(&child)?));
                    }
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.idx.is_none() {
            self.r.note(K::MissingRequired, el, Some("idx"));
        }
        if out.order.is_none() {
            self.r.note(K::MissingRequired, el, Some("order"));
        }
        Ok(out)
    }

    pub(crate) fn c_area_ser(&mut self, el: &Elem) -> Res<AreaSer> {
        let e = el.clone();
        let mut out = AreaSer::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "idx" if child.in_namespace(NS_C) => {
                    if out.idx.is_some() {
                        self.dup(&child);
                    } else {
                        out.idx = Some(Box::new(self.c_unsigned_int(&child)?));
                    }
                }
                "order" if child.in_namespace(NS_C) => {
                    if out.order.is_some() {
                        self.dup(&child);
                    } else {
                        out.order = Some(Box::new(self.c_unsigned_int(&child)?));
                    }
                }
                "tx" if child.in_namespace(NS_C) => {
                    if out.tx.is_some() {
                        self.dup(&child);
                    } else {
                        out.tx = Some(Box::new(self.c_ser_tx(&child)?));
                    }
                }
                "spPr" if child.in_namespace(NS_C) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "pictureOptions" if child.in_namespace(NS_C) => {
                    if out.picture_options.is_some() {
                        self.dup(&child);
                    } else {
                        out.picture_options = Some(Box::new(self.c_picture_options(&child)?));
                    }
                }
                "dPt" if child.in_namespace(NS_C) => {
                    self.charge(ChartBound::DataPoints)?;
                    out.d_pt.push(self.c_d_pt(&child)?);
                }
                "dLbls" if child.in_namespace(NS_C) => {
                    if out.d_lbls.is_some() {
                        self.dup(&child);
                    } else {
                        out.d_lbls = Some(Box::new(self.c_d_lbls(&child)?));
                    }
                }
                "trendline" if child.in_namespace(NS_C) => {
                    out.trendline.push(self.c_trendline(&child)?);
                }
                "errBars" if child.in_namespace(NS_C) => {
                    out.err_bars.push(self.c_err_bars(&child)?);
                }
                "cat" if child.in_namespace(NS_C) => {
                    if out.cat.is_some() {
                        self.dup(&child);
                    } else {
                        out.cat = Some(Box::new(self.c_ax_data_source(&child)?));
                    }
                }
                "val" if child.in_namespace(NS_C) => {
                    if out.val.is_some() {
                        self.dup(&child);
                    } else {
                        out.val = Some(Box::new(self.c_num_data_source(&child)?));
                    }
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.idx.is_none() {
            self.r.note(K::MissingRequired, el, Some("idx"));
        }
        if out.order.is_none() {
            self.r.note(K::MissingRequired, el, Some("order"));
        }
        Ok(out)
    }

    pub(crate) fn c_pie_ser(&mut self, el: &Elem) -> Res<PieSer> {
        let e = el.clone();
        let mut out = PieSer::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "idx" if child.in_namespace(NS_C) => {
                    if out.idx.is_some() {
                        self.dup(&child);
                    } else {
                        out.idx = Some(Box::new(self.c_unsigned_int(&child)?));
                    }
                }
                "order" if child.in_namespace(NS_C) => {
                    if out.order.is_some() {
                        self.dup(&child);
                    } else {
                        out.order = Some(Box::new(self.c_unsigned_int(&child)?));
                    }
                }
                "tx" if child.in_namespace(NS_C) => {
                    if out.tx.is_some() {
                        self.dup(&child);
                    } else {
                        out.tx = Some(Box::new(self.c_ser_tx(&child)?));
                    }
                }
                "spPr" if child.in_namespace(NS_C) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "explosion" if child.in_namespace(NS_C) => {
                    if out.explosion.is_some() {
                        self.dup(&child);
                    } else {
                        out.explosion = Some(Box::new(self.c_unsigned_int(&child)?));
                    }
                }
                "dPt" if child.in_namespace(NS_C) => {
                    self.charge(ChartBound::DataPoints)?;
                    out.d_pt.push(self.c_d_pt(&child)?);
                }
                "dLbls" if child.in_namespace(NS_C) => {
                    if out.d_lbls.is_some() {
                        self.dup(&child);
                    } else {
                        out.d_lbls = Some(Box::new(self.c_d_lbls(&child)?));
                    }
                }
                "cat" if child.in_namespace(NS_C) => {
                    if out.cat.is_some() {
                        self.dup(&child);
                    } else {
                        out.cat = Some(Box::new(self.c_ax_data_source(&child)?));
                    }
                }
                "val" if child.in_namespace(NS_C) => {
                    if out.val.is_some() {
                        self.dup(&child);
                    } else {
                        out.val = Some(Box::new(self.c_num_data_source(&child)?));
                    }
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.idx.is_none() {
            self.r.note(K::MissingRequired, el, Some("idx"));
        }
        if out.order.is_none() {
            self.r.note(K::MissingRequired, el, Some("order"));
        }
        Ok(out)
    }

    pub(crate) fn c_bubble_ser(&mut self, el: &Elem) -> Res<BubbleSer> {
        let e = el.clone();
        let mut out = BubbleSer::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "idx" if child.in_namespace(NS_C) => {
                    if out.idx.is_some() {
                        self.dup(&child);
                    } else {
                        out.idx = Some(Box::new(self.c_unsigned_int(&child)?));
                    }
                }
                "order" if child.in_namespace(NS_C) => {
                    if out.order.is_some() {
                        self.dup(&child);
                    } else {
                        out.order = Some(Box::new(self.c_unsigned_int(&child)?));
                    }
                }
                "tx" if child.in_namespace(NS_C) => {
                    if out.tx.is_some() {
                        self.dup(&child);
                    } else {
                        out.tx = Some(Box::new(self.c_ser_tx(&child)?));
                    }
                }
                "spPr" if child.in_namespace(NS_C) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "invertIfNegative" if child.in_namespace(NS_C) => {
                    if out.invert_if_negative.is_some() {
                        self.dup(&child);
                    } else {
                        out.invert_if_negative = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "dPt" if child.in_namespace(NS_C) => {
                    self.charge(ChartBound::DataPoints)?;
                    out.d_pt.push(self.c_d_pt(&child)?);
                }
                "dLbls" if child.in_namespace(NS_C) => {
                    if out.d_lbls.is_some() {
                        self.dup(&child);
                    } else {
                        out.d_lbls = Some(Box::new(self.c_d_lbls(&child)?));
                    }
                }
                "trendline" if child.in_namespace(NS_C) => {
                    out.trendline.push(self.c_trendline(&child)?);
                }
                "errBars" if child.in_namespace(NS_C) => {
                    out.err_bars.push(self.c_err_bars(&child)?);
                }
                "xVal" if child.in_namespace(NS_C) => {
                    if out.x_val.is_some() {
                        self.dup(&child);
                    } else {
                        out.x_val = Some(Box::new(self.c_ax_data_source(&child)?));
                    }
                }
                "yVal" if child.in_namespace(NS_C) => {
                    if out.y_val.is_some() {
                        self.dup(&child);
                    } else {
                        out.y_val = Some(Box::new(self.c_num_data_source(&child)?));
                    }
                }
                "bubbleSize" if child.in_namespace(NS_C) => {
                    if out.bubble_size.is_some() {
                        self.dup(&child);
                    } else {
                        out.bubble_size = Some(Box::new(self.c_num_data_source(&child)?));
                    }
                }
                "bubble3D" if child.in_namespace(NS_C) => {
                    if out.bubble3_d.is_some() {
                        self.dup(&child);
                    } else {
                        out.bubble3_d = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.idx.is_none() {
            self.r.note(K::MissingRequired, el, Some("idx"));
        }
        if out.order.is_none() {
            self.r.note(K::MissingRequired, el, Some("order"));
        }
        Ok(out)
    }

    pub(crate) fn c_surface_ser(&mut self, el: &Elem) -> Res<SurfaceSer> {
        let e = el.clone();
        let mut out = SurfaceSer::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "idx" if child.in_namespace(NS_C) => {
                    if out.idx.is_some() {
                        self.dup(&child);
                    } else {
                        out.idx = Some(Box::new(self.c_unsigned_int(&child)?));
                    }
                }
                "order" if child.in_namespace(NS_C) => {
                    if out.order.is_some() {
                        self.dup(&child);
                    } else {
                        out.order = Some(Box::new(self.c_unsigned_int(&child)?));
                    }
                }
                "tx" if child.in_namespace(NS_C) => {
                    if out.tx.is_some() {
                        self.dup(&child);
                    } else {
                        out.tx = Some(Box::new(self.c_ser_tx(&child)?));
                    }
                }
                "spPr" if child.in_namespace(NS_C) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "cat" if child.in_namespace(NS_C) => {
                    if out.cat.is_some() {
                        self.dup(&child);
                    } else {
                        out.cat = Some(Box::new(self.c_ax_data_source(&child)?));
                    }
                }
                "val" if child.in_namespace(NS_C) => {
                    if out.val.is_some() {
                        self.dup(&child);
                    } else {
                        out.val = Some(Box::new(self.c_num_data_source(&child)?));
                    }
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.idx.is_none() {
            self.r.note(K::MissingRequired, el, Some("idx"));
        }
        if out.order.is_none() {
            self.r.note(K::MissingRequired, el, Some("order"));
        }
        Ok(out)
    }

    pub(crate) fn c_grouping(&mut self, el: &Elem) -> Res<Grouping> {
        let mut e = el.clone();
        let mut out = Grouping::default();
        out.val = self.r.attr::<GroupingValue>(&mut e, "val")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_chart_lines(&mut self, el: &Elem) -> Res<ChartLines> {
        let e = el.clone();
        let mut out = ChartLines::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "spPr" if child.in_namespace(NS_C) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_line_chart(&mut self, el: &Elem) -> Res<LineChart> {
        let e = el.clone();
        let mut out = LineChart::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "grouping" if child.in_namespace(NS_C) => {
                    if out.grouping.is_some() {
                        self.dup(&child);
                    } else {
                        out.grouping = Some(Box::new(self.c_grouping(&child)?));
                    }
                }
                "varyColors" if child.in_namespace(NS_C) => {
                    if out.vary_colors.is_some() {
                        self.dup(&child);
                    } else {
                        out.vary_colors = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "ser" if child.in_namespace(NS_C) => {
                    self.charge(ChartBound::Series)?;
                    out.ser.push(self.c_line_ser(&child)?);
                }
                "dLbls" if child.in_namespace(NS_C) => {
                    if out.d_lbls.is_some() {
                        self.dup(&child);
                    } else {
                        out.d_lbls = Some(Box::new(self.c_d_lbls(&child)?));
                    }
                }
                "dropLines" if child.in_namespace(NS_C) => {
                    if out.drop_lines.is_some() {
                        self.dup(&child);
                    } else {
                        out.drop_lines = Some(Box::new(self.c_chart_lines(&child)?));
                    }
                }
                "hiLowLines" if child.in_namespace(NS_C) => {
                    if out.hi_low_lines.is_some() {
                        self.dup(&child);
                    } else {
                        out.hi_low_lines = Some(Box::new(self.c_chart_lines(&child)?));
                    }
                }
                "upDownBars" if child.in_namespace(NS_C) => {
                    if out.up_down_bars.is_some() {
                        self.dup(&child);
                    } else {
                        out.up_down_bars = Some(Box::new(self.c_up_down_bars(&child)?));
                    }
                }
                "marker" if child.in_namespace(NS_C) => {
                    if out.marker.is_some() {
                        self.dup(&child);
                    } else {
                        out.marker = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "smooth" if child.in_namespace(NS_C) => {
                    if out.smooth.is_some() {
                        self.dup(&child);
                    } else {
                        out.smooth = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "axId" if child.in_namespace(NS_C) => {
                    out.ax_id.push(self.axis_id(&child)?);
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.grouping.is_none() {
            self.r.note(K::MissingRequired, el, Some("grouping"));
        }
        if out.ax_id.is_empty() {
            self.r.note(K::MissingRequired, el, Some("axId"));
        }
        Ok(out)
    }

    pub(crate) fn c_line3_d_chart(&mut self, el: &Elem) -> Res<Line3DChart> {
        let e = el.clone();
        let mut out = Line3DChart::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "grouping" if child.in_namespace(NS_C) => {
                    if out.grouping.is_some() {
                        self.dup(&child);
                    } else {
                        out.grouping = Some(Box::new(self.c_grouping(&child)?));
                    }
                }
                "varyColors" if child.in_namespace(NS_C) => {
                    if out.vary_colors.is_some() {
                        self.dup(&child);
                    } else {
                        out.vary_colors = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "ser" if child.in_namespace(NS_C) => {
                    self.charge(ChartBound::Series)?;
                    out.ser.push(self.c_line_ser(&child)?);
                }
                "dLbls" if child.in_namespace(NS_C) => {
                    if out.d_lbls.is_some() {
                        self.dup(&child);
                    } else {
                        out.d_lbls = Some(Box::new(self.c_d_lbls(&child)?));
                    }
                }
                "dropLines" if child.in_namespace(NS_C) => {
                    if out.drop_lines.is_some() {
                        self.dup(&child);
                    } else {
                        out.drop_lines = Some(Box::new(self.c_chart_lines(&child)?));
                    }
                }
                "gapDepth" if child.in_namespace(NS_C) => {
                    if out.gap_depth.is_some() {
                        self.dup(&child);
                    } else {
                        out.gap_depth = Some(Box::new(self.c_gap_amount(&child)?));
                    }
                }
                "axId" if child.in_namespace(NS_C) => {
                    out.ax_id.push(self.axis_id(&child)?);
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.grouping.is_none() {
            self.r.note(K::MissingRequired, el, Some("grouping"));
        }
        if out.ax_id.is_empty() {
            self.r.note(K::MissingRequired, el, Some("axId"));
        }
        Ok(out)
    }

    pub(crate) fn c_stock_chart(&mut self, el: &Elem) -> Res<StockChart> {
        let e = el.clone();
        let mut out = StockChart::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "ser" if child.in_namespace(NS_C) => {
                    self.charge(ChartBound::Series)?;
                    out.ser.push(self.c_line_ser(&child)?);
                }
                "dLbls" if child.in_namespace(NS_C) => {
                    if out.d_lbls.is_some() {
                        self.dup(&child);
                    } else {
                        out.d_lbls = Some(Box::new(self.c_d_lbls(&child)?));
                    }
                }
                "dropLines" if child.in_namespace(NS_C) => {
                    if out.drop_lines.is_some() {
                        self.dup(&child);
                    } else {
                        out.drop_lines = Some(Box::new(self.c_chart_lines(&child)?));
                    }
                }
                "hiLowLines" if child.in_namespace(NS_C) => {
                    if out.hi_low_lines.is_some() {
                        self.dup(&child);
                    } else {
                        out.hi_low_lines = Some(Box::new(self.c_chart_lines(&child)?));
                    }
                }
                "upDownBars" if child.in_namespace(NS_C) => {
                    if out.up_down_bars.is_some() {
                        self.dup(&child);
                    } else {
                        out.up_down_bars = Some(Box::new(self.c_up_down_bars(&child)?));
                    }
                }
                "axId" if child.in_namespace(NS_C) => {
                    out.ax_id.push(self.axis_id(&child)?);
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.ser.is_empty() {
            self.r.note(K::MissingRequired, el, Some("ser"));
        }
        if out.ax_id.is_empty() {
            self.r.note(K::MissingRequired, el, Some("axId"));
        }
        Ok(out)
    }

    pub(crate) fn c_scatter_style(&mut self, el: &Elem) -> Res<ScatterStyle> {
        let mut e = el.clone();
        let mut out = ScatterStyle::default();
        out.val = self.r.attr::<ScatterStyleValue>(&mut e, "val")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_scatter_chart(&mut self, el: &Elem) -> Res<ScatterChart> {
        let e = el.clone();
        let mut out = ScatterChart::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "scatterStyle" if child.in_namespace(NS_C) => {
                    if out.scatter_style.is_some() {
                        self.dup(&child);
                    } else {
                        out.scatter_style = Some(Box::new(self.c_scatter_style(&child)?));
                    }
                }
                "varyColors" if child.in_namespace(NS_C) => {
                    if out.vary_colors.is_some() {
                        self.dup(&child);
                    } else {
                        out.vary_colors = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "ser" if child.in_namespace(NS_C) => {
                    self.charge(ChartBound::Series)?;
                    out.ser.push(self.c_scatter_ser(&child)?);
                }
                "dLbls" if child.in_namespace(NS_C) => {
                    if out.d_lbls.is_some() {
                        self.dup(&child);
                    } else {
                        out.d_lbls = Some(Box::new(self.c_d_lbls(&child)?));
                    }
                }
                "axId" if child.in_namespace(NS_C) => {
                    out.ax_id.push(self.axis_id(&child)?);
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.scatter_style.is_none() {
            self.r.note(K::MissingRequired, el, Some("scatterStyle"));
        }
        if out.ax_id.is_empty() {
            self.r.note(K::MissingRequired, el, Some("axId"));
        }
        Ok(out)
    }

    pub(crate) fn c_radar_style(&mut self, el: &Elem) -> Res<RadarStyle> {
        let mut e = el.clone();
        let mut out = RadarStyle::default();
        out.val = self.r.attr::<RadarStyleValue>(&mut e, "val")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_radar_chart(&mut self, el: &Elem) -> Res<RadarChart> {
        let e = el.clone();
        let mut out = RadarChart::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "radarStyle" if child.in_namespace(NS_C) => {
                    if out.radar_style.is_some() {
                        self.dup(&child);
                    } else {
                        out.radar_style = Some(Box::new(self.c_radar_style(&child)?));
                    }
                }
                "varyColors" if child.in_namespace(NS_C) => {
                    if out.vary_colors.is_some() {
                        self.dup(&child);
                    } else {
                        out.vary_colors = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "ser" if child.in_namespace(NS_C) => {
                    self.charge(ChartBound::Series)?;
                    out.ser.push(self.c_radar_ser(&child)?);
                }
                "dLbls" if child.in_namespace(NS_C) => {
                    if out.d_lbls.is_some() {
                        self.dup(&child);
                    } else {
                        out.d_lbls = Some(Box::new(self.c_d_lbls(&child)?));
                    }
                }
                "axId" if child.in_namespace(NS_C) => {
                    out.ax_id.push(self.axis_id(&child)?);
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.radar_style.is_none() {
            self.r.note(K::MissingRequired, el, Some("radarStyle"));
        }
        if out.ax_id.is_empty() {
            self.r.note(K::MissingRequired, el, Some("axId"));
        }
        Ok(out)
    }

    pub(crate) fn c_bar_grouping(&mut self, el: &Elem) -> Res<BarGrouping> {
        let mut e = el.clone();
        let mut out = BarGrouping::default();
        out.val = self.r.attr::<BarGroupingValue>(&mut e, "val")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_bar_dir(&mut self, el: &Elem) -> Res<BarDir> {
        let mut e = el.clone();
        let mut out = BarDir::default();
        out.val = self.r.attr::<BarDirValue>(&mut e, "val")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_shape(&mut self, el: &Elem) -> Res<Shape> {
        let mut e = el.clone();
        let mut out = Shape::default();
        out.val = self.r.attr::<ShapeValue>(&mut e, "val")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_bar_chart(&mut self, el: &Elem) -> Res<BarChart> {
        let e = el.clone();
        let mut out = BarChart::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "barDir" if child.in_namespace(NS_C) => {
                    if out.bar_dir.is_some() {
                        self.dup(&child);
                    } else {
                        out.bar_dir = Some(Box::new(self.c_bar_dir(&child)?));
                    }
                }
                "grouping" if child.in_namespace(NS_C) => {
                    if out.grouping.is_some() {
                        self.dup(&child);
                    } else {
                        out.grouping = Some(Box::new(self.c_bar_grouping(&child)?));
                    }
                }
                "varyColors" if child.in_namespace(NS_C) => {
                    if out.vary_colors.is_some() {
                        self.dup(&child);
                    } else {
                        out.vary_colors = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "ser" if child.in_namespace(NS_C) => {
                    self.charge(ChartBound::Series)?;
                    out.ser.push(self.c_bar_ser(&child)?);
                }
                "dLbls" if child.in_namespace(NS_C) => {
                    if out.d_lbls.is_some() {
                        self.dup(&child);
                    } else {
                        out.d_lbls = Some(Box::new(self.c_d_lbls(&child)?));
                    }
                }
                "gapWidth" if child.in_namespace(NS_C) => {
                    if out.gap_width.is_some() {
                        self.dup(&child);
                    } else {
                        out.gap_width = Some(Box::new(self.c_gap_amount(&child)?));
                    }
                }
                "overlap" if child.in_namespace(NS_C) => {
                    if out.overlap.is_some() {
                        self.dup(&child);
                    } else {
                        out.overlap = Some(Box::new(self.c_overlap(&child)?));
                    }
                }
                "serLines" if child.in_namespace(NS_C) => {
                    out.ser_lines.push(self.c_chart_lines(&child)?);
                }
                "axId" if child.in_namespace(NS_C) => {
                    out.ax_id.push(self.axis_id(&child)?);
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.bar_dir.is_none() {
            self.r.note(K::MissingRequired, el, Some("barDir"));
        }
        if out.ax_id.is_empty() {
            self.r.note(K::MissingRequired, el, Some("axId"));
        }
        Ok(out)
    }

    pub(crate) fn c_bar3_d_chart(&mut self, el: &Elem) -> Res<Bar3DChart> {
        let e = el.clone();
        let mut out = Bar3DChart::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "barDir" if child.in_namespace(NS_C) => {
                    if out.bar_dir.is_some() {
                        self.dup(&child);
                    } else {
                        out.bar_dir = Some(Box::new(self.c_bar_dir(&child)?));
                    }
                }
                "grouping" if child.in_namespace(NS_C) => {
                    if out.grouping.is_some() {
                        self.dup(&child);
                    } else {
                        out.grouping = Some(Box::new(self.c_bar_grouping(&child)?));
                    }
                }
                "varyColors" if child.in_namespace(NS_C) => {
                    if out.vary_colors.is_some() {
                        self.dup(&child);
                    } else {
                        out.vary_colors = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "ser" if child.in_namespace(NS_C) => {
                    self.charge(ChartBound::Series)?;
                    out.ser.push(self.c_bar_ser(&child)?);
                }
                "dLbls" if child.in_namespace(NS_C) => {
                    if out.d_lbls.is_some() {
                        self.dup(&child);
                    } else {
                        out.d_lbls = Some(Box::new(self.c_d_lbls(&child)?));
                    }
                }
                "gapWidth" if child.in_namespace(NS_C) => {
                    if out.gap_width.is_some() {
                        self.dup(&child);
                    } else {
                        out.gap_width = Some(Box::new(self.c_gap_amount(&child)?));
                    }
                }
                "gapDepth" if child.in_namespace(NS_C) => {
                    if out.gap_depth.is_some() {
                        self.dup(&child);
                    } else {
                        out.gap_depth = Some(Box::new(self.c_gap_amount(&child)?));
                    }
                }
                "shape" if child.in_namespace(NS_C) => {
                    if out.shape.is_some() {
                        self.dup(&child);
                    } else {
                        out.shape = Some(Box::new(self.c_shape(&child)?));
                    }
                }
                "axId" if child.in_namespace(NS_C) => {
                    out.ax_id.push(self.axis_id(&child)?);
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.bar_dir.is_none() {
            self.r.note(K::MissingRequired, el, Some("barDir"));
        }
        if out.ax_id.is_empty() {
            self.r.note(K::MissingRequired, el, Some("axId"));
        }
        Ok(out)
    }

    pub(crate) fn c_area_chart(&mut self, el: &Elem) -> Res<AreaChart> {
        let e = el.clone();
        let mut out = AreaChart::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "grouping" if child.in_namespace(NS_C) => {
                    if out.grouping.is_some() {
                        self.dup(&child);
                    } else {
                        out.grouping = Some(Box::new(self.c_grouping(&child)?));
                    }
                }
                "varyColors" if child.in_namespace(NS_C) => {
                    if out.vary_colors.is_some() {
                        self.dup(&child);
                    } else {
                        out.vary_colors = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "ser" if child.in_namespace(NS_C) => {
                    self.charge(ChartBound::Series)?;
                    out.ser.push(self.c_area_ser(&child)?);
                }
                "dLbls" if child.in_namespace(NS_C) => {
                    if out.d_lbls.is_some() {
                        self.dup(&child);
                    } else {
                        out.d_lbls = Some(Box::new(self.c_d_lbls(&child)?));
                    }
                }
                "dropLines" if child.in_namespace(NS_C) => {
                    if out.drop_lines.is_some() {
                        self.dup(&child);
                    } else {
                        out.drop_lines = Some(Box::new(self.c_chart_lines(&child)?));
                    }
                }
                "axId" if child.in_namespace(NS_C) => {
                    out.ax_id.push(self.axis_id(&child)?);
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.ax_id.is_empty() {
            self.r.note(K::MissingRequired, el, Some("axId"));
        }
        Ok(out)
    }

    pub(crate) fn c_area3_d_chart(&mut self, el: &Elem) -> Res<Area3DChart> {
        let e = el.clone();
        let mut out = Area3DChart::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "grouping" if child.in_namespace(NS_C) => {
                    if out.grouping.is_some() {
                        self.dup(&child);
                    } else {
                        out.grouping = Some(Box::new(self.c_grouping(&child)?));
                    }
                }
                "varyColors" if child.in_namespace(NS_C) => {
                    if out.vary_colors.is_some() {
                        self.dup(&child);
                    } else {
                        out.vary_colors = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "ser" if child.in_namespace(NS_C) => {
                    self.charge(ChartBound::Series)?;
                    out.ser.push(self.c_area_ser(&child)?);
                }
                "dLbls" if child.in_namespace(NS_C) => {
                    if out.d_lbls.is_some() {
                        self.dup(&child);
                    } else {
                        out.d_lbls = Some(Box::new(self.c_d_lbls(&child)?));
                    }
                }
                "dropLines" if child.in_namespace(NS_C) => {
                    if out.drop_lines.is_some() {
                        self.dup(&child);
                    } else {
                        out.drop_lines = Some(Box::new(self.c_chart_lines(&child)?));
                    }
                }
                "gapDepth" if child.in_namespace(NS_C) => {
                    if out.gap_depth.is_some() {
                        self.dup(&child);
                    } else {
                        out.gap_depth = Some(Box::new(self.c_gap_amount(&child)?));
                    }
                }
                "axId" if child.in_namespace(NS_C) => {
                    out.ax_id.push(self.axis_id(&child)?);
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.ax_id.is_empty() {
            self.r.note(K::MissingRequired, el, Some("axId"));
        }
        Ok(out)
    }

    pub(crate) fn c_pie_chart(&mut self, el: &Elem) -> Res<PieChart> {
        let e = el.clone();
        let mut out = PieChart::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "varyColors" if child.in_namespace(NS_C) => {
                    if out.vary_colors.is_some() {
                        self.dup(&child);
                    } else {
                        out.vary_colors = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "ser" if child.in_namespace(NS_C) => {
                    self.charge(ChartBound::Series)?;
                    out.ser.push(self.c_pie_ser(&child)?);
                }
                "dLbls" if child.in_namespace(NS_C) => {
                    if out.d_lbls.is_some() {
                        self.dup(&child);
                    } else {
                        out.d_lbls = Some(Box::new(self.c_d_lbls(&child)?));
                    }
                }
                "firstSliceAng" if child.in_namespace(NS_C) => {
                    if out.first_slice_ang.is_some() {
                        self.dup(&child);
                    } else {
                        out.first_slice_ang = Some(Box::new(self.c_first_slice_ang(&child)?));
                    }
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_pie3_d_chart(&mut self, el: &Elem) -> Res<Pie3DChart> {
        let e = el.clone();
        let mut out = Pie3DChart::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "varyColors" if child.in_namespace(NS_C) => {
                    if out.vary_colors.is_some() {
                        self.dup(&child);
                    } else {
                        out.vary_colors = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "ser" if child.in_namespace(NS_C) => {
                    self.charge(ChartBound::Series)?;
                    out.ser.push(self.c_pie_ser(&child)?);
                }
                "dLbls" if child.in_namespace(NS_C) => {
                    if out.d_lbls.is_some() {
                        self.dup(&child);
                    } else {
                        out.d_lbls = Some(Box::new(self.c_d_lbls(&child)?));
                    }
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_doughnut_chart(&mut self, el: &Elem) -> Res<DoughnutChart> {
        let e = el.clone();
        let mut out = DoughnutChart::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "varyColors" if child.in_namespace(NS_C) => {
                    if out.vary_colors.is_some() {
                        self.dup(&child);
                    } else {
                        out.vary_colors = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "ser" if child.in_namespace(NS_C) => {
                    self.charge(ChartBound::Series)?;
                    out.ser.push(self.c_pie_ser(&child)?);
                }
                "dLbls" if child.in_namespace(NS_C) => {
                    if out.d_lbls.is_some() {
                        self.dup(&child);
                    } else {
                        out.d_lbls = Some(Box::new(self.c_d_lbls(&child)?));
                    }
                }
                "firstSliceAng" if child.in_namespace(NS_C) => {
                    if out.first_slice_ang.is_some() {
                        self.dup(&child);
                    } else {
                        out.first_slice_ang = Some(Box::new(self.c_first_slice_ang(&child)?));
                    }
                }
                "holeSize" if child.in_namespace(NS_C) => {
                    if out.hole_size.is_some() {
                        self.dup(&child);
                    } else {
                        out.hole_size = Some(Box::new(self.c_hole_size(&child)?));
                    }
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_of_pie_type(&mut self, el: &Elem) -> Res<OfPieType> {
        let mut e = el.clone();
        let mut out = OfPieType::default();
        out.val = self.r.attr::<OfPieTypeValue>(&mut e, "val")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_of_pie_chart(&mut self, el: &Elem) -> Res<OfPieChart> {
        let e = el.clone();
        let mut out = OfPieChart::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "ofPieType" if child.in_namespace(NS_C) => {
                    if out.of_pie_type.is_some() {
                        self.dup(&child);
                    } else {
                        out.of_pie_type = Some(Box::new(self.c_of_pie_type(&child)?));
                    }
                }
                "varyColors" if child.in_namespace(NS_C) => {
                    if out.vary_colors.is_some() {
                        self.dup(&child);
                    } else {
                        out.vary_colors = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "ser" if child.in_namespace(NS_C) => {
                    self.charge(ChartBound::Series)?;
                    out.ser.push(self.c_pie_ser(&child)?);
                }
                "dLbls" if child.in_namespace(NS_C) => {
                    if out.d_lbls.is_some() {
                        self.dup(&child);
                    } else {
                        out.d_lbls = Some(Box::new(self.c_d_lbls(&child)?));
                    }
                }
                "gapWidth" if child.in_namespace(NS_C) => {
                    if out.gap_width.is_some() {
                        self.dup(&child);
                    } else {
                        out.gap_width = Some(Box::new(self.c_gap_amount(&child)?));
                    }
                }
                "splitType" if child.in_namespace(NS_C) => {
                    if out.split_type.is_some() {
                        self.dup(&child);
                    } else {
                        out.split_type = Some(Box::new(self.c_split_type(&child)?));
                    }
                }
                "splitPos" if child.in_namespace(NS_C) => {
                    if out.split_pos.is_some() {
                        self.dup(&child);
                    } else {
                        out.split_pos = Some(Box::new(self.c_double(&child)?));
                    }
                }
                "custSplit" if child.in_namespace(NS_C) => {
                    if out.cust_split.is_some() {
                        self.dup(&child);
                    } else {
                        out.cust_split = Some(Box::new(self.c_cust_split(&child)?));
                    }
                }
                "secondPieSize" if child.in_namespace(NS_C) => {
                    if out.second_pie_size.is_some() {
                        self.dup(&child);
                    } else {
                        out.second_pie_size = Some(Box::new(self.c_second_pie_size(&child)?));
                    }
                }
                "serLines" if child.in_namespace(NS_C) => {
                    out.ser_lines.push(self.c_chart_lines(&child)?);
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.of_pie_type.is_none() {
            self.r.note(K::MissingRequired, el, Some("ofPieType"));
        }
        Ok(out)
    }

    pub(crate) fn c_bubble_chart(&mut self, el: &Elem) -> Res<BubbleChart> {
        let e = el.clone();
        let mut out = BubbleChart::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "varyColors" if child.in_namespace(NS_C) => {
                    if out.vary_colors.is_some() {
                        self.dup(&child);
                    } else {
                        out.vary_colors = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "ser" if child.in_namespace(NS_C) => {
                    self.charge(ChartBound::Series)?;
                    out.ser.push(self.c_bubble_ser(&child)?);
                }
                "dLbls" if child.in_namespace(NS_C) => {
                    if out.d_lbls.is_some() {
                        self.dup(&child);
                    } else {
                        out.d_lbls = Some(Box::new(self.c_d_lbls(&child)?));
                    }
                }
                "bubble3D" if child.in_namespace(NS_C) => {
                    if out.bubble3_d.is_some() {
                        self.dup(&child);
                    } else {
                        out.bubble3_d = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "bubbleScale" if child.in_namespace(NS_C) => {
                    if out.bubble_scale.is_some() {
                        self.dup(&child);
                    } else {
                        out.bubble_scale = Some(Box::new(self.c_bubble_scale(&child)?));
                    }
                }
                "showNegBubbles" if child.in_namespace(NS_C) => {
                    if out.show_neg_bubbles.is_some() {
                        self.dup(&child);
                    } else {
                        out.show_neg_bubbles = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "sizeRepresents" if child.in_namespace(NS_C) => {
                    if out.size_represents.is_some() {
                        self.dup(&child);
                    } else {
                        out.size_represents = Some(Box::new(self.c_size_represents(&child)?));
                    }
                }
                "axId" if child.in_namespace(NS_C) => {
                    out.ax_id.push(self.axis_id(&child)?);
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.ax_id.is_empty() {
            self.r.note(K::MissingRequired, el, Some("axId"));
        }
        Ok(out)
    }

    pub(crate) fn c_band_fmt(&mut self, el: &Elem) -> Res<BandFmt> {
        let e = el.clone();
        let mut out = BandFmt::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "idx" if child.in_namespace(NS_C) => {
                    if out.idx.is_some() {
                        self.dup(&child);
                    } else {
                        out.idx = Some(Box::new(self.c_unsigned_int(&child)?));
                    }
                }
                "spPr" if child.in_namespace(NS_C) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.idx.is_none() {
            self.r.note(K::MissingRequired, el, Some("idx"));
        }
        Ok(out)
    }

    pub(crate) fn c_band_fmts(&mut self, el: &Elem) -> Res<BandFmts> {
        let e = el.clone();
        let mut out = BandFmts::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "bandFmt" if child.in_namespace(NS_C) => {
                    out.band_fmt.push(self.c_band_fmt(&child)?);
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_surface_chart(&mut self, el: &Elem) -> Res<SurfaceChart> {
        let e = el.clone();
        let mut out = SurfaceChart::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "wireframe" if child.in_namespace(NS_C) => {
                    if out.wireframe.is_some() {
                        self.dup(&child);
                    } else {
                        out.wireframe = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "ser" if child.in_namespace(NS_C) => {
                    self.charge(ChartBound::Series)?;
                    out.ser.push(self.c_surface_ser(&child)?);
                }
                "bandFmts" if child.in_namespace(NS_C) => {
                    if out.band_fmts.is_some() {
                        self.dup(&child);
                    } else {
                        out.band_fmts = Some(Box::new(self.c_band_fmts(&child)?));
                    }
                }
                "axId" if child.in_namespace(NS_C) => {
                    out.ax_id.push(self.axis_id(&child)?);
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.ax_id.is_empty() {
            self.r.note(K::MissingRequired, el, Some("axId"));
        }
        Ok(out)
    }

    pub(crate) fn c_surface3_d_chart(&mut self, el: &Elem) -> Res<Surface3DChart> {
        let e = el.clone();
        let mut out = Surface3DChart::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "wireframe" if child.in_namespace(NS_C) => {
                    if out.wireframe.is_some() {
                        self.dup(&child);
                    } else {
                        out.wireframe = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "ser" if child.in_namespace(NS_C) => {
                    self.charge(ChartBound::Series)?;
                    out.ser.push(self.c_surface_ser(&child)?);
                }
                "bandFmts" if child.in_namespace(NS_C) => {
                    if out.band_fmts.is_some() {
                        self.dup(&child);
                    } else {
                        out.band_fmts = Some(Box::new(self.c_band_fmts(&child)?));
                    }
                }
                "axId" if child.in_namespace(NS_C) => {
                    out.ax_id.push(self.axis_id(&child)?);
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.ax_id.is_empty() {
            self.r.note(K::MissingRequired, el, Some("axId"));
        }
        Ok(out)
    }

    pub(crate) fn c_ax_pos(&mut self, el: &Elem) -> Res<AxPos> {
        let mut e = el.clone();
        let mut out = AxPos::default();
        out.val = self.r.required(&mut e, "val", |_: &AxPosValue| true)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_crosses(&mut self, el: &Elem) -> Res<Crosses> {
        let mut e = el.clone();
        let mut out = Crosses::default();
        out.val = self.r.required(&mut e, "val", |_: &CrossesValue| true)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_cross_between(&mut self, el: &Elem) -> Res<CrossBetween> {
        let mut e = el.clone();
        let mut out = CrossBetween::default();
        out.val = self.r.required(&mut e, "val", |_: &CrossBetweenValue| true)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_tick_mark(&mut self, el: &Elem) -> Res<TickMark> {
        let mut e = el.clone();
        let mut out = TickMark::default();
        out.val = self.r.attr::<TickMarkValue>(&mut e, "val")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_tick_lbl_pos(&mut self, el: &Elem) -> Res<TickLblPos> {
        let mut e = el.clone();
        let mut out = TickLblPos::default();
        out.val = self.r.attr::<TickLblPosValue>(&mut e, "val")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_skip(&mut self, el: &Elem) -> Res<Skip> {
        let mut e = el.clone();
        let mut out = Skip::default();
        out.val = self.r.required(&mut e, "val", |v: &u32| *v >= 1)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_time_unit(&mut self, el: &Elem) -> Res<TimeUnit> {
        let mut e = el.clone();
        let mut out = TimeUnit::default();
        out.val = self.r.attr::<TimeUnitValue>(&mut e, "val")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_axis_unit(&mut self, el: &Elem) -> Res<AxisUnit> {
        let mut e = el.clone();
        let mut out = AxisUnit::default();
        out.val = self.r.required(&mut e, "val", |v: &Float64| v.get() > 0.0)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_built_in_unit(&mut self, el: &Elem) -> Res<BuiltInUnit> {
        let mut e = el.clone();
        let mut out = BuiltInUnit::default();
        out.val = self.r.attr::<BuiltInUnitValue>(&mut e, "val")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_picture_format(&mut self, el: &Elem) -> Res<PictureFormat> {
        let mut e = el.clone();
        let mut out = PictureFormat::default();
        out.val = self.r.required(&mut e, "val", |_: &PictureFormatValue| true)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_picture_stack_unit(&mut self, el: &Elem) -> Res<PictureStackUnit> {
        let mut e = el.clone();
        let mut out = PictureStackUnit::default();
        out.val = self.r.required(&mut e, "val", |v: &Float64| v.get() > 0.0)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_picture_options(&mut self, el: &Elem) -> Res<PictureOptions> {
        let e = el.clone();
        let mut out = PictureOptions::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "applyToFront" if child.in_namespace(NS_C) => {
                    if out.apply_to_front.is_some() {
                        self.dup(&child);
                    } else {
                        out.apply_to_front = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "applyToSides" if child.in_namespace(NS_C) => {
                    if out.apply_to_sides.is_some() {
                        self.dup(&child);
                    } else {
                        out.apply_to_sides = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "applyToEnd" if child.in_namespace(NS_C) => {
                    if out.apply_to_end.is_some() {
                        self.dup(&child);
                    } else {
                        out.apply_to_end = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "pictureFormat" if child.in_namespace(NS_C) => {
                    if out.picture_format.is_some() {
                        self.dup(&child);
                    } else {
                        out.picture_format = Some(Box::new(self.c_picture_format(&child)?));
                    }
                }
                "pictureStackUnit" if child.in_namespace(NS_C) => {
                    if out.picture_stack_unit.is_some() {
                        self.dup(&child);
                    } else {
                        out.picture_stack_unit = Some(Box::new(self.c_picture_stack_unit(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_disp_units_lbl(&mut self, el: &Elem) -> Res<DispUnitsLbl> {
        let e = el.clone();
        let mut out = DispUnitsLbl::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "layout" if child.in_namespace(NS_C) => {
                    if out.layout.is_some() {
                        self.dup(&child);
                    } else {
                        out.layout = Some(Box::new(self.c_layout(&child)?));
                    }
                }
                "tx" if child.in_namespace(NS_C) => {
                    if out.tx.is_some() {
                        self.dup(&child);
                    } else {
                        out.tx = Some(Box::new(self.c_tx(&child)?));
                    }
                }
                "spPr" if child.in_namespace(NS_C) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "txPr" if child.in_namespace(NS_C) => {
                    if out.tx_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.tx_pr = Some(self.text_body(&child)?);
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_disp_units(&mut self, el: &Elem) -> Res<DispUnits> {
        let e = el.clone();
        let mut out = DispUnits::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "custUnit" if child.in_namespace(NS_C) => {
                    if out.cust_unit.is_some() {
                        self.dup(&child);
                    } else {
                        out.cust_unit = Some(Box::new(self.c_double(&child)?));
                    }
                }
                "builtInUnit" if child.in_namespace(NS_C) => {
                    if out.built_in_unit.is_some() {
                        self.dup(&child);
                    } else {
                        out.built_in_unit = Some(Box::new(self.c_built_in_unit(&child)?));
                    }
                }
                "dispUnitsLbl" if child.in_namespace(NS_C) => {
                    if out.disp_units_lbl.is_some() {
                        self.dup(&child);
                    } else {
                        out.disp_units_lbl = Some(Box::new(self.c_disp_units_lbl(&child)?));
                    }
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_orientation(&mut self, el: &Elem) -> Res<Orientation> {
        let mut e = el.clone();
        let mut out = Orientation::default();
        out.val = self.r.attr::<OrientationValue>(&mut e, "val")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_log_base(&mut self, el: &Elem) -> Res<LogBase> {
        let mut e = el.clone();
        let mut out = LogBase::default();
        out.val = self.r.required(&mut e, "val", |v: &Float64| v.get() >= 2.0 && v.get() <= 1000.0)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_scaling(&mut self, el: &Elem) -> Res<Scaling> {
        let e = el.clone();
        let mut out = Scaling::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "logBase" if child.in_namespace(NS_C) => {
                    if out.log_base.is_some() {
                        self.dup(&child);
                    } else {
                        out.log_base = Some(Box::new(self.c_log_base(&child)?));
                    }
                }
                "orientation" if child.in_namespace(NS_C) => {
                    if out.orientation.is_some() {
                        self.dup(&child);
                    } else {
                        out.orientation = Some(Box::new(self.c_orientation(&child)?));
                    }
                }
                "max" if child.in_namespace(NS_C) => {
                    if out.max.is_some() {
                        self.dup(&child);
                    } else {
                        out.max = Some(Box::new(self.c_double(&child)?));
                    }
                }
                "min" if child.in_namespace(NS_C) => {
                    if out.min.is_some() {
                        self.dup(&child);
                    } else {
                        out.min = Some(Box::new(self.c_double(&child)?));
                    }
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_lbl_offset(&mut self, el: &Elem) -> Res<LblOffset> {
        let mut e = el.clone();
        let mut out = LblOffset::default();
        out.val = self.r.attr_in(&mut e, "val", |v: &String| percent_or_number(v, 0, 1000))?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_cat_ax(&mut self, el: &Elem) -> Res<CatAx> {
        let e = el.clone();
        let mut out = CatAx::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "axId" if child.in_namespace(NS_C) => {
                    if out.ax_id.is_some() {
                        self.dup(&child);
                    } else {
                        out.ax_id = Some(self.axis_id(&child)?);
                    }
                }
                "scaling" if child.in_namespace(NS_C) => {
                    if out.scaling.is_some() {
                        self.dup(&child);
                    } else {
                        out.scaling = Some(Box::new(self.c_scaling(&child)?));
                    }
                }
                "delete" if child.in_namespace(NS_C) => {
                    if out.delete.is_some() {
                        self.dup(&child);
                    } else {
                        out.delete = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "axPos" if child.in_namespace(NS_C) => {
                    if out.ax_pos.is_some() {
                        self.dup(&child);
                    } else {
                        out.ax_pos = Some(Box::new(self.c_ax_pos(&child)?));
                    }
                }
                "majorGridlines" if child.in_namespace(NS_C) => {
                    if out.major_gridlines.is_some() {
                        self.dup(&child);
                    } else {
                        out.major_gridlines = Some(Box::new(self.c_chart_lines(&child)?));
                    }
                }
                "minorGridlines" if child.in_namespace(NS_C) => {
                    if out.minor_gridlines.is_some() {
                        self.dup(&child);
                    } else {
                        out.minor_gridlines = Some(Box::new(self.c_chart_lines(&child)?));
                    }
                }
                "title" if child.in_namespace(NS_C) => {
                    if out.title.is_some() {
                        self.dup(&child);
                    } else {
                        out.title = Some(Box::new(self.c_title(&child)?));
                    }
                }
                "numFmt" if child.in_namespace(NS_C) => {
                    if out.num_fmt.is_some() {
                        self.dup(&child);
                    } else {
                        out.num_fmt = Some(Box::new(self.c_num_fmt(&child)?));
                    }
                }
                "majorTickMark" if child.in_namespace(NS_C) => {
                    if out.major_tick_mark.is_some() {
                        self.dup(&child);
                    } else {
                        out.major_tick_mark = Some(Box::new(self.c_tick_mark(&child)?));
                    }
                }
                "minorTickMark" if child.in_namespace(NS_C) => {
                    if out.minor_tick_mark.is_some() {
                        self.dup(&child);
                    } else {
                        out.minor_tick_mark = Some(Box::new(self.c_tick_mark(&child)?));
                    }
                }
                "tickLblPos" if child.in_namespace(NS_C) => {
                    if out.tick_lbl_pos.is_some() {
                        self.dup(&child);
                    } else {
                        out.tick_lbl_pos = Some(Box::new(self.c_tick_lbl_pos(&child)?));
                    }
                }
                "spPr" if child.in_namespace(NS_C) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "txPr" if child.in_namespace(NS_C) => {
                    if out.tx_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.tx_pr = Some(self.text_body(&child)?);
                    }
                }
                "crossAx" if child.in_namespace(NS_C) => {
                    if out.cross_ax.is_some() {
                        self.dup(&child);
                    } else {
                        out.cross_ax = Some(self.axis_id(&child)?);
                    }
                }
                "crosses" if child.in_namespace(NS_C) => {
                    if out.crosses.is_some() {
                        self.dup(&child);
                    } else {
                        out.crosses = Some(Box::new(self.c_crosses(&child)?));
                    }
                }
                "crossesAt" if child.in_namespace(NS_C) => {
                    if out.crosses_at.is_some() {
                        self.dup(&child);
                    } else {
                        out.crosses_at = Some(Box::new(self.c_double(&child)?));
                    }
                }
                "auto" if child.in_namespace(NS_C) => {
                    if out.auto.is_some() {
                        self.dup(&child);
                    } else {
                        out.auto = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "lblAlgn" if child.in_namespace(NS_C) => {
                    if out.lbl_algn.is_some() {
                        self.dup(&child);
                    } else {
                        out.lbl_algn = Some(Box::new(self.c_lbl_algn(&child)?));
                    }
                }
                "lblOffset" if child.in_namespace(NS_C) => {
                    if out.lbl_offset.is_some() {
                        self.dup(&child);
                    } else {
                        out.lbl_offset = Some(Box::new(self.c_lbl_offset(&child)?));
                    }
                }
                "tickLblSkip" if child.in_namespace(NS_C) => {
                    if out.tick_lbl_skip.is_some() {
                        self.dup(&child);
                    } else {
                        out.tick_lbl_skip = Some(Box::new(self.c_skip(&child)?));
                    }
                }
                "tickMarkSkip" if child.in_namespace(NS_C) => {
                    if out.tick_mark_skip.is_some() {
                        self.dup(&child);
                    } else {
                        out.tick_mark_skip = Some(Box::new(self.c_skip(&child)?));
                    }
                }
                "noMultiLvlLbl" if child.in_namespace(NS_C) => {
                    if out.no_multi_lvl_lbl.is_some() {
                        self.dup(&child);
                    } else {
                        out.no_multi_lvl_lbl = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.ax_id.is_none() {
            self.r.note(K::MissingRequired, el, Some("axId"));
        }
        if out.scaling.is_none() {
            self.r.note(K::MissingRequired, el, Some("scaling"));
        }
        if out.ax_pos.is_none() {
            self.r.note(K::MissingRequired, el, Some("axPos"));
        }
        if out.cross_ax.is_none() {
            self.r.note(K::MissingRequired, el, Some("crossAx"));
        }
        Ok(out)
    }

    pub(crate) fn c_date_ax(&mut self, el: &Elem) -> Res<DateAx> {
        let e = el.clone();
        let mut out = DateAx::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "axId" if child.in_namespace(NS_C) => {
                    if out.ax_id.is_some() {
                        self.dup(&child);
                    } else {
                        out.ax_id = Some(self.axis_id(&child)?);
                    }
                }
                "scaling" if child.in_namespace(NS_C) => {
                    if out.scaling.is_some() {
                        self.dup(&child);
                    } else {
                        out.scaling = Some(Box::new(self.c_scaling(&child)?));
                    }
                }
                "delete" if child.in_namespace(NS_C) => {
                    if out.delete.is_some() {
                        self.dup(&child);
                    } else {
                        out.delete = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "axPos" if child.in_namespace(NS_C) => {
                    if out.ax_pos.is_some() {
                        self.dup(&child);
                    } else {
                        out.ax_pos = Some(Box::new(self.c_ax_pos(&child)?));
                    }
                }
                "majorGridlines" if child.in_namespace(NS_C) => {
                    if out.major_gridlines.is_some() {
                        self.dup(&child);
                    } else {
                        out.major_gridlines = Some(Box::new(self.c_chart_lines(&child)?));
                    }
                }
                "minorGridlines" if child.in_namespace(NS_C) => {
                    if out.minor_gridlines.is_some() {
                        self.dup(&child);
                    } else {
                        out.minor_gridlines = Some(Box::new(self.c_chart_lines(&child)?));
                    }
                }
                "title" if child.in_namespace(NS_C) => {
                    if out.title.is_some() {
                        self.dup(&child);
                    } else {
                        out.title = Some(Box::new(self.c_title(&child)?));
                    }
                }
                "numFmt" if child.in_namespace(NS_C) => {
                    if out.num_fmt.is_some() {
                        self.dup(&child);
                    } else {
                        out.num_fmt = Some(Box::new(self.c_num_fmt(&child)?));
                    }
                }
                "majorTickMark" if child.in_namespace(NS_C) => {
                    if out.major_tick_mark.is_some() {
                        self.dup(&child);
                    } else {
                        out.major_tick_mark = Some(Box::new(self.c_tick_mark(&child)?));
                    }
                }
                "minorTickMark" if child.in_namespace(NS_C) => {
                    if out.minor_tick_mark.is_some() {
                        self.dup(&child);
                    } else {
                        out.minor_tick_mark = Some(Box::new(self.c_tick_mark(&child)?));
                    }
                }
                "tickLblPos" if child.in_namespace(NS_C) => {
                    if out.tick_lbl_pos.is_some() {
                        self.dup(&child);
                    } else {
                        out.tick_lbl_pos = Some(Box::new(self.c_tick_lbl_pos(&child)?));
                    }
                }
                "spPr" if child.in_namespace(NS_C) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "txPr" if child.in_namespace(NS_C) => {
                    if out.tx_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.tx_pr = Some(self.text_body(&child)?);
                    }
                }
                "crossAx" if child.in_namespace(NS_C) => {
                    if out.cross_ax.is_some() {
                        self.dup(&child);
                    } else {
                        out.cross_ax = Some(self.axis_id(&child)?);
                    }
                }
                "crosses" if child.in_namespace(NS_C) => {
                    if out.crosses.is_some() {
                        self.dup(&child);
                    } else {
                        out.crosses = Some(Box::new(self.c_crosses(&child)?));
                    }
                }
                "crossesAt" if child.in_namespace(NS_C) => {
                    if out.crosses_at.is_some() {
                        self.dup(&child);
                    } else {
                        out.crosses_at = Some(Box::new(self.c_double(&child)?));
                    }
                }
                "auto" if child.in_namespace(NS_C) => {
                    if out.auto.is_some() {
                        self.dup(&child);
                    } else {
                        out.auto = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "lblOffset" if child.in_namespace(NS_C) => {
                    if out.lbl_offset.is_some() {
                        self.dup(&child);
                    } else {
                        out.lbl_offset = Some(Box::new(self.c_lbl_offset(&child)?));
                    }
                }
                "baseTimeUnit" if child.in_namespace(NS_C) => {
                    if out.base_time_unit.is_some() {
                        self.dup(&child);
                    } else {
                        out.base_time_unit = Some(Box::new(self.c_time_unit(&child)?));
                    }
                }
                "majorUnit" if child.in_namespace(NS_C) => {
                    if out.major_unit.is_some() {
                        self.dup(&child);
                    } else {
                        out.major_unit = Some(Box::new(self.c_axis_unit(&child)?));
                    }
                }
                "majorTimeUnit" if child.in_namespace(NS_C) => {
                    if out.major_time_unit.is_some() {
                        self.dup(&child);
                    } else {
                        out.major_time_unit = Some(Box::new(self.c_time_unit(&child)?));
                    }
                }
                "minorUnit" if child.in_namespace(NS_C) => {
                    if out.minor_unit.is_some() {
                        self.dup(&child);
                    } else {
                        out.minor_unit = Some(Box::new(self.c_axis_unit(&child)?));
                    }
                }
                "minorTimeUnit" if child.in_namespace(NS_C) => {
                    if out.minor_time_unit.is_some() {
                        self.dup(&child);
                    } else {
                        out.minor_time_unit = Some(Box::new(self.c_time_unit(&child)?));
                    }
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.ax_id.is_none() {
            self.r.note(K::MissingRequired, el, Some("axId"));
        }
        if out.scaling.is_none() {
            self.r.note(K::MissingRequired, el, Some("scaling"));
        }
        if out.ax_pos.is_none() {
            self.r.note(K::MissingRequired, el, Some("axPos"));
        }
        if out.cross_ax.is_none() {
            self.r.note(K::MissingRequired, el, Some("crossAx"));
        }
        Ok(out)
    }

    pub(crate) fn c_ser_ax(&mut self, el: &Elem) -> Res<SerAx> {
        let e = el.clone();
        let mut out = SerAx::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "axId" if child.in_namespace(NS_C) => {
                    if out.ax_id.is_some() {
                        self.dup(&child);
                    } else {
                        out.ax_id = Some(self.axis_id(&child)?);
                    }
                }
                "scaling" if child.in_namespace(NS_C) => {
                    if out.scaling.is_some() {
                        self.dup(&child);
                    } else {
                        out.scaling = Some(Box::new(self.c_scaling(&child)?));
                    }
                }
                "delete" if child.in_namespace(NS_C) => {
                    if out.delete.is_some() {
                        self.dup(&child);
                    } else {
                        out.delete = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "axPos" if child.in_namespace(NS_C) => {
                    if out.ax_pos.is_some() {
                        self.dup(&child);
                    } else {
                        out.ax_pos = Some(Box::new(self.c_ax_pos(&child)?));
                    }
                }
                "majorGridlines" if child.in_namespace(NS_C) => {
                    if out.major_gridlines.is_some() {
                        self.dup(&child);
                    } else {
                        out.major_gridlines = Some(Box::new(self.c_chart_lines(&child)?));
                    }
                }
                "minorGridlines" if child.in_namespace(NS_C) => {
                    if out.minor_gridlines.is_some() {
                        self.dup(&child);
                    } else {
                        out.minor_gridlines = Some(Box::new(self.c_chart_lines(&child)?));
                    }
                }
                "title" if child.in_namespace(NS_C) => {
                    if out.title.is_some() {
                        self.dup(&child);
                    } else {
                        out.title = Some(Box::new(self.c_title(&child)?));
                    }
                }
                "numFmt" if child.in_namespace(NS_C) => {
                    if out.num_fmt.is_some() {
                        self.dup(&child);
                    } else {
                        out.num_fmt = Some(Box::new(self.c_num_fmt(&child)?));
                    }
                }
                "majorTickMark" if child.in_namespace(NS_C) => {
                    if out.major_tick_mark.is_some() {
                        self.dup(&child);
                    } else {
                        out.major_tick_mark = Some(Box::new(self.c_tick_mark(&child)?));
                    }
                }
                "minorTickMark" if child.in_namespace(NS_C) => {
                    if out.minor_tick_mark.is_some() {
                        self.dup(&child);
                    } else {
                        out.minor_tick_mark = Some(Box::new(self.c_tick_mark(&child)?));
                    }
                }
                "tickLblPos" if child.in_namespace(NS_C) => {
                    if out.tick_lbl_pos.is_some() {
                        self.dup(&child);
                    } else {
                        out.tick_lbl_pos = Some(Box::new(self.c_tick_lbl_pos(&child)?));
                    }
                }
                "spPr" if child.in_namespace(NS_C) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "txPr" if child.in_namespace(NS_C) => {
                    if out.tx_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.tx_pr = Some(self.text_body(&child)?);
                    }
                }
                "crossAx" if child.in_namespace(NS_C) => {
                    if out.cross_ax.is_some() {
                        self.dup(&child);
                    } else {
                        out.cross_ax = Some(self.axis_id(&child)?);
                    }
                }
                "crosses" if child.in_namespace(NS_C) => {
                    if out.crosses.is_some() {
                        self.dup(&child);
                    } else {
                        out.crosses = Some(Box::new(self.c_crosses(&child)?));
                    }
                }
                "crossesAt" if child.in_namespace(NS_C) => {
                    if out.crosses_at.is_some() {
                        self.dup(&child);
                    } else {
                        out.crosses_at = Some(Box::new(self.c_double(&child)?));
                    }
                }
                "tickLblSkip" if child.in_namespace(NS_C) => {
                    if out.tick_lbl_skip.is_some() {
                        self.dup(&child);
                    } else {
                        out.tick_lbl_skip = Some(Box::new(self.c_skip(&child)?));
                    }
                }
                "tickMarkSkip" if child.in_namespace(NS_C) => {
                    if out.tick_mark_skip.is_some() {
                        self.dup(&child);
                    } else {
                        out.tick_mark_skip = Some(Box::new(self.c_skip(&child)?));
                    }
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.ax_id.is_none() {
            self.r.note(K::MissingRequired, el, Some("axId"));
        }
        if out.scaling.is_none() {
            self.r.note(K::MissingRequired, el, Some("scaling"));
        }
        if out.ax_pos.is_none() {
            self.r.note(K::MissingRequired, el, Some("axPos"));
        }
        if out.cross_ax.is_none() {
            self.r.note(K::MissingRequired, el, Some("crossAx"));
        }
        Ok(out)
    }

    pub(crate) fn c_val_ax(&mut self, el: &Elem) -> Res<ValAx> {
        let e = el.clone();
        let mut out = ValAx::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "axId" if child.in_namespace(NS_C) => {
                    if out.ax_id.is_some() {
                        self.dup(&child);
                    } else {
                        out.ax_id = Some(self.axis_id(&child)?);
                    }
                }
                "scaling" if child.in_namespace(NS_C) => {
                    if out.scaling.is_some() {
                        self.dup(&child);
                    } else {
                        out.scaling = Some(Box::new(self.c_scaling(&child)?));
                    }
                }
                "delete" if child.in_namespace(NS_C) => {
                    if out.delete.is_some() {
                        self.dup(&child);
                    } else {
                        out.delete = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "axPos" if child.in_namespace(NS_C) => {
                    if out.ax_pos.is_some() {
                        self.dup(&child);
                    } else {
                        out.ax_pos = Some(Box::new(self.c_ax_pos(&child)?));
                    }
                }
                "majorGridlines" if child.in_namespace(NS_C) => {
                    if out.major_gridlines.is_some() {
                        self.dup(&child);
                    } else {
                        out.major_gridlines = Some(Box::new(self.c_chart_lines(&child)?));
                    }
                }
                "minorGridlines" if child.in_namespace(NS_C) => {
                    if out.minor_gridlines.is_some() {
                        self.dup(&child);
                    } else {
                        out.minor_gridlines = Some(Box::new(self.c_chart_lines(&child)?));
                    }
                }
                "title" if child.in_namespace(NS_C) => {
                    if out.title.is_some() {
                        self.dup(&child);
                    } else {
                        out.title = Some(Box::new(self.c_title(&child)?));
                    }
                }
                "numFmt" if child.in_namespace(NS_C) => {
                    if out.num_fmt.is_some() {
                        self.dup(&child);
                    } else {
                        out.num_fmt = Some(Box::new(self.c_num_fmt(&child)?));
                    }
                }
                "majorTickMark" if child.in_namespace(NS_C) => {
                    if out.major_tick_mark.is_some() {
                        self.dup(&child);
                    } else {
                        out.major_tick_mark = Some(Box::new(self.c_tick_mark(&child)?));
                    }
                }
                "minorTickMark" if child.in_namespace(NS_C) => {
                    if out.minor_tick_mark.is_some() {
                        self.dup(&child);
                    } else {
                        out.minor_tick_mark = Some(Box::new(self.c_tick_mark(&child)?));
                    }
                }
                "tickLblPos" if child.in_namespace(NS_C) => {
                    if out.tick_lbl_pos.is_some() {
                        self.dup(&child);
                    } else {
                        out.tick_lbl_pos = Some(Box::new(self.c_tick_lbl_pos(&child)?));
                    }
                }
                "spPr" if child.in_namespace(NS_C) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "txPr" if child.in_namespace(NS_C) => {
                    if out.tx_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.tx_pr = Some(self.text_body(&child)?);
                    }
                }
                "crossAx" if child.in_namespace(NS_C) => {
                    if out.cross_ax.is_some() {
                        self.dup(&child);
                    } else {
                        out.cross_ax = Some(self.axis_id(&child)?);
                    }
                }
                "crosses" if child.in_namespace(NS_C) => {
                    if out.crosses.is_some() {
                        self.dup(&child);
                    } else {
                        out.crosses = Some(Box::new(self.c_crosses(&child)?));
                    }
                }
                "crossesAt" if child.in_namespace(NS_C) => {
                    if out.crosses_at.is_some() {
                        self.dup(&child);
                    } else {
                        out.crosses_at = Some(Box::new(self.c_double(&child)?));
                    }
                }
                "crossBetween" if child.in_namespace(NS_C) => {
                    if out.cross_between.is_some() {
                        self.dup(&child);
                    } else {
                        out.cross_between = Some(Box::new(self.c_cross_between(&child)?));
                    }
                }
                "majorUnit" if child.in_namespace(NS_C) => {
                    if out.major_unit.is_some() {
                        self.dup(&child);
                    } else {
                        out.major_unit = Some(Box::new(self.c_axis_unit(&child)?));
                    }
                }
                "minorUnit" if child.in_namespace(NS_C) => {
                    if out.minor_unit.is_some() {
                        self.dup(&child);
                    } else {
                        out.minor_unit = Some(Box::new(self.c_axis_unit(&child)?));
                    }
                }
                "dispUnits" if child.in_namespace(NS_C) => {
                    if out.disp_units.is_some() {
                        self.dup(&child);
                    } else {
                        out.disp_units = Some(Box::new(self.c_disp_units(&child)?));
                    }
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.ax_id.is_none() {
            self.r.note(K::MissingRequired, el, Some("axId"));
        }
        if out.scaling.is_none() {
            self.r.note(K::MissingRequired, el, Some("scaling"));
        }
        if out.ax_pos.is_none() {
            self.r.note(K::MissingRequired, el, Some("axPos"));
        }
        if out.cross_ax.is_none() {
            self.r.note(K::MissingRequired, el, Some("crossAx"));
        }
        Ok(out)
    }

    pub(crate) fn c_plot_area(&mut self, el: &Elem) -> Res<PlotArea> {
        let e = el.clone();
        let mut out = PlotArea::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "layout" if child.in_namespace(NS_C) => {
                    if out.layout.is_some() {
                        self.dup(&child);
                    } else {
                        out.layout = Some(Box::new(self.c_layout(&child)?));
                    }
                }
                "areaChart" if child.in_namespace(NS_C) => {
                    out.charts.push(PlotAreaCharts::AreaChart(Box::new(self.c_area_chart(&child)?)));
                }
                "area3DChart" if child.in_namespace(NS_C) => {
                    out.charts.push(PlotAreaCharts::Area3DChart(Box::new(self.c_area3_d_chart(&child)?)));
                }
                "lineChart" if child.in_namespace(NS_C) => {
                    out.charts.push(PlotAreaCharts::LineChart(Box::new(self.c_line_chart(&child)?)));
                }
                "line3DChart" if child.in_namespace(NS_C) => {
                    out.charts.push(PlotAreaCharts::Line3DChart(Box::new(self.c_line3_d_chart(&child)?)));
                }
                "stockChart" if child.in_namespace(NS_C) => {
                    out.charts.push(PlotAreaCharts::StockChart(Box::new(self.c_stock_chart(&child)?)));
                }
                "radarChart" if child.in_namespace(NS_C) => {
                    out.charts.push(PlotAreaCharts::RadarChart(Box::new(self.c_radar_chart(&child)?)));
                }
                "scatterChart" if child.in_namespace(NS_C) => {
                    out.charts.push(PlotAreaCharts::ScatterChart(Box::new(self.c_scatter_chart(&child)?)));
                }
                "pieChart" if child.in_namespace(NS_C) => {
                    out.charts.push(PlotAreaCharts::PieChart(Box::new(self.c_pie_chart(&child)?)));
                }
                "pie3DChart" if child.in_namespace(NS_C) => {
                    out.charts.push(PlotAreaCharts::Pie3DChart(Box::new(self.c_pie3_d_chart(&child)?)));
                }
                "doughnutChart" if child.in_namespace(NS_C) => {
                    out.charts.push(PlotAreaCharts::DoughnutChart(Box::new(self.c_doughnut_chart(&child)?)));
                }
                "barChart" if child.in_namespace(NS_C) => {
                    out.charts.push(PlotAreaCharts::BarChart(Box::new(self.c_bar_chart(&child)?)));
                }
                "bar3DChart" if child.in_namespace(NS_C) => {
                    out.charts.push(PlotAreaCharts::Bar3DChart(Box::new(self.c_bar3_d_chart(&child)?)));
                }
                "ofPieChart" if child.in_namespace(NS_C) => {
                    out.charts.push(PlotAreaCharts::OfPieChart(Box::new(self.c_of_pie_chart(&child)?)));
                }
                "surfaceChart" if child.in_namespace(NS_C) => {
                    out.charts.push(PlotAreaCharts::SurfaceChart(Box::new(self.c_surface_chart(&child)?)));
                }
                "surface3DChart" if child.in_namespace(NS_C) => {
                    out.charts.push(PlotAreaCharts::Surface3DChart(Box::new(self.c_surface3_d_chart(&child)?)));
                }
                "bubbleChart" if child.in_namespace(NS_C) => {
                    out.charts.push(PlotAreaCharts::BubbleChart(Box::new(self.c_bubble_chart(&child)?)));
                }
                "valAx" if child.in_namespace(NS_C) => {
                    out.axes.push(PlotAreaAxes::ValAx(Box::new(self.c_val_ax(&child)?)));
                }
                "catAx" if child.in_namespace(NS_C) => {
                    out.axes.push(PlotAreaAxes::CatAx(Box::new(self.c_cat_ax(&child)?)));
                }
                "dateAx" if child.in_namespace(NS_C) => {
                    out.axes.push(PlotAreaAxes::DateAx(Box::new(self.c_date_ax(&child)?)));
                }
                "serAx" if child.in_namespace(NS_C) => {
                    out.axes.push(PlotAreaAxes::SerAx(Box::new(self.c_ser_ax(&child)?)));
                }
                "dTable" if child.in_namespace(NS_C) => {
                    if out.d_table.is_some() {
                        self.dup(&child);
                    } else {
                        out.d_table = Some(Box::new(self.c_d_table(&child)?));
                    }
                }
                "spPr" if child.in_namespace(NS_C) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        self.check_plot_area(el, &out);
        Ok(out)
    }

    pub(crate) fn c_pivot_fmt(&mut self, el: &Elem) -> Res<PivotFmt> {
        let e = el.clone();
        let mut out = PivotFmt::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "idx" if child.in_namespace(NS_C) => {
                    if out.idx.is_some() {
                        self.dup(&child);
                    } else {
                        out.idx = Some(Box::new(self.c_unsigned_int(&child)?));
                    }
                }
                "spPr" if child.in_namespace(NS_C) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "txPr" if child.in_namespace(NS_C) => {
                    if out.tx_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.tx_pr = Some(self.text_body(&child)?);
                    }
                }
                "marker" if child.in_namespace(NS_C) => {
                    if out.marker.is_some() {
                        self.dup(&child);
                    } else {
                        out.marker = Some(Box::new(self.c_marker(&child)?));
                    }
                }
                "dLbl" if child.in_namespace(NS_C) => {
                    if out.d_lbl.is_some() {
                        self.dup(&child);
                    } else {
                        out.d_lbl = Some(Box::new(self.c_d_lbl(&child)?));
                    }
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.idx.is_none() {
            self.r.note(K::MissingRequired, el, Some("idx"));
        }
        Ok(out)
    }

    pub(crate) fn c_pivot_fmts(&mut self, el: &Elem) -> Res<PivotFmts> {
        let e = el.clone();
        let mut out = PivotFmts::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "pivotFmt" if child.in_namespace(NS_C) => {
                    out.pivot_fmt.push(self.c_pivot_fmt(&child)?);
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_legend_pos(&mut self, el: &Elem) -> Res<LegendPos> {
        let mut e = el.clone();
        let mut out = LegendPos::default();
        out.val = self.r.attr::<LegendPosValue>(&mut e, "val")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_legend_entry(&mut self, el: &Elem) -> Res<LegendEntry> {
        let e = el.clone();
        let mut out = LegendEntry::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "idx" if child.in_namespace(NS_C) => {
                    if out.idx.is_some() {
                        self.dup(&child);
                    } else {
                        out.idx = Some(Box::new(self.c_unsigned_int(&child)?));
                    }
                }
                "delete" if child.in_namespace(NS_C) => {
                    if out.delete.is_some() {
                        self.dup(&child);
                    } else {
                        out.delete = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "txPr" if child.in_namespace(NS_C) => {
                    if out.tx_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.tx_pr = Some(self.text_body(&child)?);
                    }
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.idx.is_none() {
            self.r.note(K::MissingRequired, el, Some("idx"));
        }
        Ok(out)
    }

    pub(crate) fn c_legend(&mut self, el: &Elem) -> Res<Legend> {
        let e = el.clone();
        let mut out = Legend::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "legendPos" if child.in_namespace(NS_C) => {
                    if out.legend_pos.is_some() {
                        self.dup(&child);
                    } else {
                        out.legend_pos = Some(Box::new(self.c_legend_pos(&child)?));
                    }
                }
                "legendEntry" if child.in_namespace(NS_C) => {
                    out.legend_entry.push(self.c_legend_entry(&child)?);
                }
                "layout" if child.in_namespace(NS_C) => {
                    if out.layout.is_some() {
                        self.dup(&child);
                    } else {
                        out.layout = Some(Box::new(self.c_layout(&child)?));
                    }
                }
                "overlay" if child.in_namespace(NS_C) => {
                    if out.overlay.is_some() {
                        self.dup(&child);
                    } else {
                        out.overlay = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "spPr" if child.in_namespace(NS_C) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "txPr" if child.in_namespace(NS_C) => {
                    if out.tx_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.tx_pr = Some(self.text_body(&child)?);
                    }
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_disp_blanks_as(&mut self, el: &Elem) -> Res<DispBlanksAs> {
        let mut e = el.clone();
        let mut out = DispBlanksAs::default();
        out.val = self.r.attr::<DispBlanksAsValue>(&mut e, "val")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_chart(&mut self, el: &Elem) -> Res<Chart> {
        let e = el.clone();
        let mut out = Chart::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "title" if child.in_namespace(NS_C) => {
                    if out.title.is_some() {
                        self.dup(&child);
                    } else {
                        out.title = Some(Box::new(self.c_title(&child)?));
                    }
                }
                "autoTitleDeleted" if child.in_namespace(NS_C) => {
                    if out.auto_title_deleted.is_some() {
                        self.dup(&child);
                    } else {
                        out.auto_title_deleted = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "pivotFmts" if child.in_namespace(NS_C) => {
                    if out.pivot_fmts.is_some() {
                        self.dup(&child);
                    } else {
                        out.pivot_fmts = Some(Box::new(self.c_pivot_fmts(&child)?));
                    }
                }
                "view3D" if child.in_namespace(NS_C) => {
                    if out.view3_d.is_some() {
                        self.dup(&child);
                    } else {
                        out.view3_d = Some(Box::new(self.c_view3_d(&child)?));
                    }
                }
                "floor" if child.in_namespace(NS_C) => {
                    if out.floor.is_some() {
                        self.dup(&child);
                    } else {
                        out.floor = Some(Box::new(self.c_surface(&child)?));
                    }
                }
                "sideWall" if child.in_namespace(NS_C) => {
                    if out.side_wall.is_some() {
                        self.dup(&child);
                    } else {
                        out.side_wall = Some(Box::new(self.c_surface(&child)?));
                    }
                }
                "backWall" if child.in_namespace(NS_C) => {
                    if out.back_wall.is_some() {
                        self.dup(&child);
                    } else {
                        out.back_wall = Some(Box::new(self.c_surface(&child)?));
                    }
                }
                "plotArea" if child.in_namespace(NS_C) => {
                    if out.plot_area.is_some() {
                        self.dup(&child);
                    } else {
                        out.plot_area = Some(Box::new(self.c_plot_area(&child)?));
                    }
                }
                "legend" if child.in_namespace(NS_C) => {
                    if out.legend.is_some() {
                        self.dup(&child);
                    } else {
                        out.legend = Some(Box::new(self.c_legend(&child)?));
                    }
                }
                "plotVisOnly" if child.in_namespace(NS_C) => {
                    if out.plot_vis_only.is_some() {
                        self.dup(&child);
                    } else {
                        out.plot_vis_only = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "dispBlanksAs" if child.in_namespace(NS_C) => {
                    if out.disp_blanks_as.is_some() {
                        self.dup(&child);
                    } else {
                        out.disp_blanks_as = Some(Box::new(self.c_disp_blanks_as(&child)?));
                    }
                }
                "showDLblsOverMax" if child.in_namespace(NS_C) => {
                    if out.show_d_lbls_over_max.is_some() {
                        self.dup(&child);
                    } else {
                        out.show_d_lbls_over_max = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.plot_area.is_none() {
            self.r.note(K::MissingRequired, el, Some("plotArea"));
        }
        Ok(out)
    }

    pub(crate) fn c_style(&mut self, el: &Elem) -> Res<Style> {
        let mut e = el.clone();
        let mut out = Style::default();
        out.val = self.r.required(&mut e, "val", |v: &u8| *v >= 1 && *v <= 48)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_pivot_source(&mut self, el: &Elem) -> Res<PivotSource> {
        let e = el.clone();
        let mut out = PivotSource::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "name" if child.in_namespace(NS_C) => {
                    if out.name.is_some() {
                        self.dup(&child);
                    } else {
                        out.name = self.leaf_text(&child)?;
                    }
                }
                "fmtId" if child.in_namespace(NS_C) => {
                    if out.fmt_id.is_some() {
                        self.dup(&child);
                    } else {
                        out.fmt_id = Some(Box::new(self.c_unsigned_int(&child)?));
                    }
                }
                "extLst" if child.in_namespace(NS_C) => {
                    out.ext_lst.push(self.c_extension_list(&child)?);
                }
                _ => self.other(&child),
            }
        }
        if out.name.is_none() {
            self.r.note(K::MissingRequired, el, Some("name"));
        }
        if out.fmt_id.is_none() {
            self.r.note(K::MissingRequired, el, Some("fmtId"));
        }
        Ok(out)
    }

    pub(crate) fn c_protection(&mut self, el: &Elem) -> Res<Protection> {
        let e = el.clone();
        let mut out = Protection::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "chartObject" if child.in_namespace(NS_C) => {
                    if out.chart_object.is_some() {
                        self.dup(&child);
                    } else {
                        out.chart_object = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "data" if child.in_namespace(NS_C) => {
                    if out.data.is_some() {
                        self.dup(&child);
                    } else {
                        out.data = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "formatting" if child.in_namespace(NS_C) => {
                    if out.formatting.is_some() {
                        self.dup(&child);
                    } else {
                        out.formatting = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "selection" if child.in_namespace(NS_C) => {
                    if out.selection.is_some() {
                        self.dup(&child);
                    } else {
                        out.selection = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "userInterface" if child.in_namespace(NS_C) => {
                    if out.user_interface.is_some() {
                        self.dup(&child);
                    } else {
                        out.user_interface = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_header_footer(&mut self, el: &Elem) -> Res<HeaderFooter> {
        let mut e = el.clone();
        let mut out = HeaderFooter::default();
        out.align_with_margins = self.r.attr::<bool>(&mut e, "alignWithMargins")?;
        out.different_odd_even = self.r.attr::<bool>(&mut e, "differentOddEven")?;
        out.different_first = self.r.attr::<bool>(&mut e, "differentFirst")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "oddHeader" if child.in_namespace(NS_C) => {
                    if out.odd_header.is_some() {
                        self.dup(&child);
                    } else {
                        out.odd_header = self.leaf_text(&child)?;
                    }
                }
                "oddFooter" if child.in_namespace(NS_C) => {
                    if out.odd_footer.is_some() {
                        self.dup(&child);
                    } else {
                        out.odd_footer = self.leaf_text(&child)?;
                    }
                }
                "evenHeader" if child.in_namespace(NS_C) => {
                    if out.even_header.is_some() {
                        self.dup(&child);
                    } else {
                        out.even_header = self.leaf_text(&child)?;
                    }
                }
                "evenFooter" if child.in_namespace(NS_C) => {
                    if out.even_footer.is_some() {
                        self.dup(&child);
                    } else {
                        out.even_footer = self.leaf_text(&child)?;
                    }
                }
                "firstHeader" if child.in_namespace(NS_C) => {
                    if out.first_header.is_some() {
                        self.dup(&child);
                    } else {
                        out.first_header = self.leaf_text(&child)?;
                    }
                }
                "firstFooter" if child.in_namespace(NS_C) => {
                    if out.first_footer.is_some() {
                        self.dup(&child);
                    } else {
                        out.first_footer = self.leaf_text(&child)?;
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_page_margins(&mut self, el: &Elem) -> Res<PageMargins> {
        let mut e = el.clone();
        let mut out = PageMargins::default();
        out.l = self.r.required(&mut e, "l", |_: &Float64| true)?;
        out.r = self.r.required(&mut e, "r", |_: &Float64| true)?;
        out.t = self.r.required(&mut e, "t", |_: &Float64| true)?;
        out.b = self.r.required(&mut e, "b", |_: &Float64| true)?;
        out.header = self.r.required(&mut e, "header", |_: &Float64| true)?;
        out.footer = self.r.required(&mut e, "footer", |_: &Float64| true)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_external_data(&mut self, el: &Elem) -> Res<ExternalData> {
        let mut e = el.clone();
        let mut out = ExternalData::default();
        out.id = self.rel(&mut e, "id", true)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "autoUpdate" if child.in_namespace(NS_C) => {
                    if out.auto_update.is_some() {
                        self.dup(&child);
                    } else {
                        out.auto_update = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_page_setup(&mut self, el: &Elem) -> Res<PageSetup> {
        let mut e = el.clone();
        let mut out = PageSetup::default();
        out.paper_size = self.r.attr::<u32>(&mut e, "paperSize")?;
        out.paper_height = self.r.attr::<String>(&mut e, "paperHeight")?;
        out.paper_width = self.r.attr::<String>(&mut e, "paperWidth")?;
        out.first_page_number = self.r.attr::<u32>(&mut e, "firstPageNumber")?;
        out.orientation = self.r.attr::<PageSetupOrientationValue>(&mut e, "orientation")?;
        out.black_and_white = self.r.attr::<bool>(&mut e, "blackAndWhite")?;
        out.draft = self.r.attr::<bool>(&mut e, "draft")?;
        out.use_first_page_number = self.r.attr::<bool>(&mut e, "useFirstPageNumber")?;
        out.horizontal_dpi = self.r.attr::<i32>(&mut e, "horizontalDpi")?;
        out.vertical_dpi = self.r.attr::<i32>(&mut e, "verticalDpi")?;
        out.copies = self.r.attr::<u32>(&mut e, "copies")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_print_settings(&mut self, el: &Elem) -> Res<PrintSettings> {
        let e = el.clone();
        let mut out = PrintSettings::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "headerFooter" if child.in_namespace(NS_C) => {
                    if out.header_footer.is_some() {
                        self.dup(&child);
                    } else {
                        out.header_footer = Some(Box::new(self.c_header_footer(&child)?));
                    }
                }
                "pageMargins" if child.in_namespace(NS_C) => {
                    if out.page_margins.is_some() {
                        self.dup(&child);
                    } else {
                        out.page_margins = Some(Box::new(self.c_page_margins(&child)?));
                    }
                }
                "pageSetup" if child.in_namespace(NS_C) => {
                    if out.page_setup.is_some() {
                        self.dup(&child);
                    } else {
                        out.page_setup = Some(Box::new(self.c_page_setup(&child)?));
                    }
                }
                "legacyDrawingHF" if child.in_namespace(NS_C) => {
                    if out.legacy_drawing_hf.is_some() {
                        self.dup(&child);
                    } else {
                        out.legacy_drawing_hf = Some(Box::new(self.c_rel_id(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c_chart_space(&mut self, el: &Elem) -> Res<ChartSpace> {
        let e = el.clone();
        let mut out = ChartSpace::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "date1904" if child.in_namespace(NS_C) => {
                    if out.date1904.is_some() {
                        self.dup(&child);
                    } else {
                        out.date1904 = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "lang" if child.in_namespace(NS_C) => {
                    if out.lang.is_some() {
                        self.dup(&child);
                    } else {
                        out.lang = Some(Box::new(self.c_text_language_id(&child)?));
                    }
                }
                "roundedCorners" if child.in_namespace(NS_C) => {
                    if out.rounded_corners.is_some() {
                        self.dup(&child);
                    } else {
                        out.rounded_corners = Some(Box::new(self.c_boolean(&child)?));
                    }
                }
                "style" if child.in_namespace(NS_C) => {
                    if out.style.is_some() {
                        self.dup(&child);
                    } else {
                        out.style = Some(Box::new(self.c_style(&child)?));
                    }
                }
                "clrMapOvr" if child.in_namespace(NS_C) => {
                    if out.clr_map_ovr.is_some() {
                        self.dup(&child);
                    } else {
                        out.clr_map_ovr = Some(self.retain(&child));
                    }
                }
                "pivotSource" if child.in_namespace(NS_C) => {
                    if out.pivot_source.is_some() {
                        self.dup(&child);
                    } else {
                        out.pivot_source = Some(Box::new(self.c_pivot_source(&child)?));
                    }
                }
                "protection" if child.in_namespace(NS_C) => {
                    if out.protection.is_some() {
                        self.dup(&child);
                    } else {
                        out.protection = Some(Box::new(self.c_protection(&child)?));
                    }
                }
                "chart" if child.in_namespace(NS_C) => {
                    if out.chart.is_some() {
                        self.dup(&child);
                    } else {
                        out.chart = Some(Box::new(self.c_chart(&child)?));
                    }
                }
                "spPr" if child.in_namespace(NS_C) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "txPr" if child.in_namespace(NS_C) => {
                    if out.tx_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.tx_pr = Some(self.text_body(&child)?);
                    }
                }
                "externalData" if child.in_namespace(NS_C) => {
                    if out.external_data.is_some() {
                        self.dup(&child);
                    } else {
                        out.external_data = Some(Box::new(self.c_external_data(&child)?));
                    }
                }
                "printSettings" if child.in_namespace(NS_C) => {
                    if out.print_settings.is_some() {
                        self.dup(&child);
                    } else {
                        out.print_settings = Some(Box::new(self.c_print_settings(&child)?));
                    }
                }
                "userShapes" if child.in_namespace(NS_C) => {
                    if out.user_shapes.is_some() {
                        self.dup(&child);
                    } else {
                        out.user_shapes = Some(Box::new(self.c_rel_id(&child)?));
                    }
                }
                "extLst" if child.in_namespace(NS_C) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.c_extension_list(&child)?));
                    }
                }
                "AlternateContent" if child.in_namespace(NS_MC) && out.alternate_style.is_none() => {
                    out.alternate_style = self.alternate_style(&child)?;
                }
                _ => self.other(&child),
            }
        }
        if out.chart.is_none() {
            self.r.note(K::MissingRequired, el, Some("chart"));
        }
        Ok(out)
    }

}
