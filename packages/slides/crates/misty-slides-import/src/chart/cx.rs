// Generated once from ms-odrawxml-22.xsd by a tool that is not in this repository. Edit by hand, with care.
//! The reader for this namespace's types.

#[allow(unused_imports)] // Each namespace uses its own few of these.
use misty_slides_model::chart::{cx::*, OpenList, Open};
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
    pub(crate) fn cx_extension(&mut self, el: &Elem) -> Res<Extension> {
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

    pub(crate) fn cx_extension_list(&mut self, el: &Elem) -> Res<ExtensionList> {
        let e = el.clone();
        let mut out = ExtensionList::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "ext" if child.in_namespace(NS_CX) => {
                    self.charge(ChartBound::Extensions)?;
                    out.ext.push(self.cx_extension(&child)?);
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_number_format(&mut self, el: &Elem) -> Res<NumberFormat> {
        let mut e = el.clone();
        let mut out = NumberFormat::default();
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

    pub(crate) fn cx_value_colors(&mut self, el: &Elem) -> Res<ValueColors> {
        let e = el.clone();
        let mut out = ValueColors::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "minColor" if child.in_namespace(NS_CX) => {
                    if out.min_color.is_some() {
                        self.dup(&child);
                    } else {
                        out.min_color = Some(self.retain(&child));
                    }
                }
                "midColor" if child.in_namespace(NS_CX) => {
                    if out.mid_color.is_some() {
                        self.dup(&child);
                    } else {
                        out.mid_color = Some(self.retain(&child));
                    }
                }
                "maxColor" if child.in_namespace(NS_CX) => {
                    if out.max_color.is_some() {
                        self.dup(&child);
                    } else {
                        out.max_color = Some(self.retain(&child));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_external_data(&mut self, el: &Elem) -> Res<ExternalData> {
        let mut e = el.clone();
        let mut out = ExternalData::default();
        out.id = self.rel(&mut e, "id", true)?;
        out.auto_update = self.qualified_attr::<bool>(&mut e, NS_CX, "autoUpdate", false)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_formula(&mut self, el: &Elem) -> Res<Formula> {
        let mut e = el.clone();
        let mut out = Formula::default();
        out.dir = self.r.attr::<FormulaDirectionValue>(&mut e, "dir")?;
        self.r.finish(&e);
        out.value = self.r.text(el)?;
        let _ = &e;
        Ok(out)
    }

    pub(crate) fn cx_data_id(&mut self, el: &Elem) -> Res<DataId> {
        let mut e = el.clone();
        let mut out = DataId::default();
        out.val = self.r.required(&mut e, "val", |_: &u32| true)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_string_value(&mut self, el: &Elem) -> Res<StringValue> {
        let mut e = el.clone();
        let mut out = StringValue::default();
        out.idx = self.r.required(&mut e, "idx", |_: &u32| true)?;
        self.r.finish(&e);
        out.value = self.r.text(el)?;
        let _ = &e;
        Ok(out)
    }

    pub(crate) fn cx_string_level(&mut self, el: &Elem) -> Res<StringLevel> {
        let mut e = el.clone();
        let mut out = StringLevel::default();
        out.pt_count = self.r.required(&mut e, "ptCount", |_: &u32| true)?;
        out.name = self.r.attr::<String>(&mut e, "name")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "pt" if child.in_namespace(NS_CX) => {
                    self.charge(ChartBound::Points)?;
                    out.pt.push(self.cx_string_value(&child)?);
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_string_dimension(&mut self, el: &Elem) -> Res<StringDimension> {
        let mut e = el.clone();
        let mut out = StringDimension::default();
        out.type_ = self.r.required(&mut e, "type", |_: &StringDimensionTypeValue| true)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "f" if child.in_namespace(NS_CX) => {
                    if out.f.is_some() {
                        self.dup(&child);
                    } else {
                        out.f = Some(Box::new(self.cx_formula(&child)?));
                    }
                }
                "nf" if child.in_namespace(NS_CX) => {
                    if out.nf.is_some() {
                        self.dup(&child);
                    } else {
                        out.nf = Some(Box::new(self.cx_formula(&child)?));
                    }
                }
                "lvl" if child.in_namespace(NS_CX) => {
                    self.charge(ChartBound::Levels)?;
                    out.lvl.push(self.cx_string_level(&child)?);
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_numeric_value(&mut self, el: &Elem) -> Res<NumericValue> {
        let mut e = el.clone();
        let mut out = NumericValue::default();
        out.idx = self.r.required(&mut e, "idx", |_: &u32| true)?;
        self.r.finish(&e);
        out.value = self.r.typed_text::<Float64>(el)?;
        let _ = &e;
        Ok(out)
    }

    pub(crate) fn cx_numeric_level(&mut self, el: &Elem) -> Res<NumericLevel> {
        let mut e = el.clone();
        let mut out = NumericLevel::default();
        out.pt_count = self.r.required(&mut e, "ptCount", |_: &u32| true)?;
        out.format_code = self.r.attr::<String>(&mut e, "formatCode")?;
        out.name = self.r.attr::<String>(&mut e, "name")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "pt" if child.in_namespace(NS_CX) => {
                    self.charge(ChartBound::Points)?;
                    out.pt.push(self.cx_numeric_value(&child)?);
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_numeric_dimension(&mut self, el: &Elem) -> Res<NumericDimension> {
        let mut e = el.clone();
        let mut out = NumericDimension::default();
        out.type_ = self.r.required(&mut e, "type", |_: &NumericDimensionTypeValue| true)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "f" if child.in_namespace(NS_CX) => {
                    if out.f.is_some() {
                        self.dup(&child);
                    } else {
                        out.f = Some(Box::new(self.cx_formula(&child)?));
                    }
                }
                "nf" if child.in_namespace(NS_CX) => {
                    if out.nf.is_some() {
                        self.dup(&child);
                    } else {
                        out.nf = Some(Box::new(self.cx_formula(&child)?));
                    }
                }
                "lvl" if child.in_namespace(NS_CX) => {
                    self.charge(ChartBound::Levels)?;
                    out.lvl.push(self.cx_numeric_level(&child)?);
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_data(&mut self, el: &Elem) -> Res<Data> {
        let mut e = el.clone();
        let mut out = Data::default();
        out.id = self.r.required(&mut e, "id", |_: &u32| true)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "numDim" if child.in_namespace(NS_CX) => {
                    out.choice.push(DataChoice::NumDim(Box::new(self.cx_numeric_dimension(&child)?)));
                }
                "strDim" if child.in_namespace(NS_CX) => {
                    out.choice.push(DataChoice::StrDim(Box::new(self.cx_string_dimension(&child)?)));
                }
                "extLst" if child.in_namespace(NS_CX) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.cx_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_chart_data(&mut self, el: &Elem) -> Res<ChartData> {
        let e = el.clone();
        let mut out = ChartData::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "externalData" if child.in_namespace(NS_CX) => {
                    if out.external_data.is_some() {
                        self.dup(&child);
                    } else {
                        out.external_data = Some(Box::new(self.cx_external_data(&child)?));
                    }
                }
                "data" if child.in_namespace(NS_CX) => {
                    out.data.push(self.cx_data(&child)?);
                }
                "extLst" if child.in_namespace(NS_CX) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.cx_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.data.is_empty() {
            self.r.note(K::MissingRequired, el, Some("data"));
        }
        Ok(out)
    }

    pub(crate) fn cx_text_data(&mut self, el: &Elem) -> Res<TextData> {
        let e = el.clone();
        let mut out = TextData::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "f" if child.in_namespace(NS_CX) => {
                    if out.f.is_some() {
                        self.dup(&child);
                    } else {
                        out.f = Some(Box::new(self.cx_formula(&child)?));
                    }
                }
                "v" if child.in_namespace(NS_CX) => {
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

    pub(crate) fn cx_text(&mut self, el: &Elem) -> Res<Text> {
        let e = el.clone();
        let mut out = Text::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "txData" if child.in_namespace(NS_CX) => {
                    if out.tx_data.is_some() {
                        self.dup(&child);
                    } else {
                        out.tx_data = Some(Box::new(self.cx_text_data(&child)?));
                    }
                }
                "rich" if child.in_namespace(NS_CX) => {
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

    pub(crate) fn cx_offset(&mut self, el: &Elem) -> Res<Offset> {
        let mut e = el.clone();
        let mut out = Offset::default();
        out.top = self.r.required(&mut e, "top", |_: &Float64| true)?;
        out.left = self.r.required(&mut e, "left", |_: &Float64| true)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_chart_title(&mut self, el: &Elem) -> Res<ChartTitle> {
        let mut e = el.clone();
        let mut out = ChartTitle::default();
        out.pos = self.r.attr::<SidePosValue>(&mut e, "pos")?;
        out.align = self.r.attr::<PosAlignValue>(&mut e, "align")?;
        out.overlay = self.r.attr::<bool>(&mut e, "overlay")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "tx" if child.in_namespace(NS_CX) => {
                    if out.tx.is_some() {
                        self.dup(&child);
                    } else {
                        out.tx = Some(Box::new(self.cx_text(&child)?));
                    }
                }
                "spPr" if child.in_namespace(NS_CX) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "txPr" if child.in_namespace(NS_CX) => {
                    if out.tx_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.tx_pr = Some(self.text_body(&child)?);
                    }
                }
                "offset" if child.in_namespace(NS_CX) => {
                    if out.offset.is_some() {
                        self.dup(&child);
                    } else {
                        out.offset = Some(Box::new(self.cx_offset(&child)?));
                    }
                }
                "extLst" if child.in_namespace(NS_CX) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.cx_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_category_axis_scaling(&mut self, el: &Elem) -> Res<CategoryAxisScaling> {
        let mut e = el.clone();
        let mut out = CategoryAxisScaling::default();
        out.gap_width = self.r.attr::<String>(&mut e, "gapWidth")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_value_axis_scaling(&mut self, el: &Elem) -> Res<ValueAxisScaling> {
        let mut e = el.clone();
        let mut out = ValueAxisScaling::default();
        out.max = self.r.attr::<String>(&mut e, "max")?;
        out.min = self.r.attr::<String>(&mut e, "min")?;
        out.major_unit = self.r.attr::<String>(&mut e, "majorUnit")?;
        out.minor_unit = self.r.attr::<String>(&mut e, "minorUnit")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_axis_title(&mut self, el: &Elem) -> Res<AxisTitle> {
        let e = el.clone();
        let mut out = AxisTitle::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "tx" if child.in_namespace(NS_CX) => {
                    if out.tx.is_some() {
                        self.dup(&child);
                    } else {
                        out.tx = Some(Box::new(self.cx_text(&child)?));
                    }
                }
                "spPr" if child.in_namespace(NS_CX) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "txPr" if child.in_namespace(NS_CX) => {
                    if out.tx_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.tx_pr = Some(self.text_body(&child)?);
                    }
                }
                "offset" if child.in_namespace(NS_CX) => {
                    if out.offset.is_some() {
                        self.dup(&child);
                    } else {
                        out.offset = Some(Box::new(self.cx_offset(&child)?));
                    }
                }
                "extLst" if child.in_namespace(NS_CX) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.cx_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_axis_units_label(&mut self, el: &Elem) -> Res<AxisUnitsLabel> {
        let e = el.clone();
        let mut out = AxisUnitsLabel::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "tx" if child.in_namespace(NS_CX) => {
                    if out.tx.is_some() {
                        self.dup(&child);
                    } else {
                        out.tx = Some(Box::new(self.cx_text(&child)?));
                    }
                }
                "spPr" if child.in_namespace(NS_CX) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "txPr" if child.in_namespace(NS_CX) => {
                    if out.tx_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.tx_pr = Some(self.text_body(&child)?);
                    }
                }
                "extLst" if child.in_namespace(NS_CX) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.cx_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_axis_units(&mut self, el: &Elem) -> Res<AxisUnits> {
        let mut e = el.clone();
        let mut out = AxisUnits::default();
        out.unit = self.r.attr::<AxisUnitValue>(&mut e, "unit")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "unitsLabel" if child.in_namespace(NS_CX) => {
                    if out.units_label.is_some() {
                        self.dup(&child);
                    } else {
                        out.units_label = Some(Box::new(self.cx_axis_units_label(&child)?));
                    }
                }
                "extLst" if child.in_namespace(NS_CX) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.cx_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_gridlines(&mut self, el: &Elem) -> Res<Gridlines> {
        let e = el.clone();
        let mut out = Gridlines::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "spPr" if child.in_namespace(NS_CX) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "extLst" if child.in_namespace(NS_CX) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.cx_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_tick_marks(&mut self, el: &Elem) -> Res<TickMarks> {
        let mut e = el.clone();
        let mut out = TickMarks::default();
        out.type_ = self.r.attr::<TickMarksTypeValue>(&mut e, "type")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "extLst" if child.in_namespace(NS_CX) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.cx_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_tick_labels(&mut self, el: &Elem) -> Res<TickLabels> {
        let e = el.clone();
        let mut out = TickLabels::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "extLst" if child.in_namespace(NS_CX) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.cx_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_axis(&mut self, el: &Elem) -> Res<Axis> {
        let mut e = el.clone();
        let mut out = Axis::default();
        out.id = self.r.required(&mut e, "id", |_: &u32| true)?;
        out.hidden = self.r.attr::<bool>(&mut e, "hidden")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "catScaling" if child.in_namespace(NS_CX) => {
                    if out.cat_scaling.is_some() {
                        self.dup(&child);
                    } else {
                        out.cat_scaling = Some(Box::new(self.cx_category_axis_scaling(&child)?));
                    }
                }
                "valScaling" if child.in_namespace(NS_CX) => {
                    if out.val_scaling.is_some() {
                        self.dup(&child);
                    } else {
                        out.val_scaling = Some(Box::new(self.cx_value_axis_scaling(&child)?));
                    }
                }
                "title" if child.in_namespace(NS_CX) => {
                    if out.title.is_some() {
                        self.dup(&child);
                    } else {
                        out.title = Some(Box::new(self.cx_axis_title(&child)?));
                    }
                }
                "units" if child.in_namespace(NS_CX) => {
                    if out.units.is_some() {
                        self.dup(&child);
                    } else {
                        out.units = Some(Box::new(self.cx_axis_units(&child)?));
                    }
                }
                "majorGridlines" if child.in_namespace(NS_CX) => {
                    if out.major_gridlines.is_some() {
                        self.dup(&child);
                    } else {
                        out.major_gridlines = Some(Box::new(self.cx_gridlines(&child)?));
                    }
                }
                "minorGridlines" if child.in_namespace(NS_CX) => {
                    if out.minor_gridlines.is_some() {
                        self.dup(&child);
                    } else {
                        out.minor_gridlines = Some(Box::new(self.cx_gridlines(&child)?));
                    }
                }
                "majorTickMarks" if child.in_namespace(NS_CX) => {
                    if out.major_tick_marks.is_some() {
                        self.dup(&child);
                    } else {
                        out.major_tick_marks = Some(Box::new(self.cx_tick_marks(&child)?));
                    }
                }
                "minorTickMarks" if child.in_namespace(NS_CX) => {
                    if out.minor_tick_marks.is_some() {
                        self.dup(&child);
                    } else {
                        out.minor_tick_marks = Some(Box::new(self.cx_tick_marks(&child)?));
                    }
                }
                "tickLabels" if child.in_namespace(NS_CX) => {
                    if out.tick_labels.is_some() {
                        self.dup(&child);
                    } else {
                        out.tick_labels = Some(Box::new(self.cx_tick_labels(&child)?));
                    }
                }
                "numFmt" if child.in_namespace(NS_CX) => {
                    if out.num_fmt.is_some() {
                        self.dup(&child);
                    } else {
                        out.num_fmt = Some(Box::new(self.cx_number_format(&child)?));
                    }
                }
                "spPr" if child.in_namespace(NS_CX) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "txPr" if child.in_namespace(NS_CX) => {
                    if out.tx_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.tx_pr = Some(self.text_body(&child)?);
                    }
                }
                "extLst" if child.in_namespace(NS_CX) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.cx_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_parent_label_layout(&mut self, el: &Elem) -> Res<ParentLabelLayout> {
        let mut e = el.clone();
        let mut out = ParentLabelLayout::default();
        out.val = self.r.required(&mut e, "val", |_: &ParentLabelLayoutValue| true)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_region_label_layout(&mut self, el: &Elem) -> Res<RegionLabelLayout> {
        let mut e = el.clone();
        let mut out = RegionLabelLayout::default();
        out.val = self.r.required(&mut e, "val", |_: &RegionLabelLayoutValue| true)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_series_element_visibilities(&mut self, el: &Elem) -> Res<SeriesElementVisibilities> {
        let mut e = el.clone();
        let mut out = SeriesElementVisibilities::default();
        out.connector_lines = self.r.attr::<bool>(&mut e, "connectorLines")?;
        out.mean_line = self.r.attr::<bool>(&mut e, "meanLine")?;
        out.mean_marker = self.r.attr::<bool>(&mut e, "meanMarker")?;
        out.nonoutliers = self.r.attr::<bool>(&mut e, "nonoutliers")?;
        out.outliers = self.r.attr::<bool>(&mut e, "outliers")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_aggregation(&mut self, el: &Elem) -> Res<Aggregation> {
        let e = el.clone();
        let out = Aggregation::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_binning(&mut self, el: &Elem) -> Res<Binning> {
        let mut e = el.clone();
        let mut out = Binning::default();
        out.interval_closed = self.r.attr::<IntervalClosedSideValue>(&mut e, "intervalClosed")?;
        out.underflow = self.r.attr::<String>(&mut e, "underflow")?;
        out.overflow = self.r.attr::<String>(&mut e, "overflow")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "binSize" if child.in_namespace(NS_CX) => {
                    if out.bin_size.is_some() {
                        self.dup(&child);
                    } else {
                        out.bin_size = self.leaf_typed::<Float64>(&child)?;
                    }
                }
                "binCount" if child.in_namespace(NS_CX) => {
                    if out.bin_count.is_some() {
                        self.dup(&child);
                    } else {
                        out.bin_count = self.leaf_typed::<u32>(&child)?;
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_geo_location_query(&mut self, el: &Elem) -> Res<GeoLocationQuery> {
        let mut e = el.clone();
        let mut out = GeoLocationQuery::default();
        out.country_region = self.r.attr::<String>(&mut e, "countryRegion")?;
        out.admin_district1 = self.r.attr::<String>(&mut e, "adminDistrict1")?;
        out.admin_district2 = self.r.attr::<String>(&mut e, "adminDistrict2")?;
        out.postal_code = self.r.attr::<String>(&mut e, "postalCode")?;
        out.entity_type = self.r.required(&mut e, "entityType", |_: &EntityTypeValue| true)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_address(&mut self, el: &Elem) -> Res<Address> {
        let mut e = el.clone();
        let mut out = Address::default();
        out.address1 = self.r.attr::<String>(&mut e, "address1")?;
        out.country_region = self.r.attr::<String>(&mut e, "countryRegion")?;
        out.admin_district1 = self.r.attr::<String>(&mut e, "adminDistrict1")?;
        out.admin_district2 = self.r.attr::<String>(&mut e, "adminDistrict2")?;
        out.postal_code = self.r.attr::<String>(&mut e, "postalCode")?;
        out.locality = self.r.attr::<String>(&mut e, "locality")?;
        out.iso_country_code = self.r.attr::<String>(&mut e, "isoCountryCode")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_geo_location(&mut self, el: &Elem) -> Res<GeoLocation> {
        let mut e = el.clone();
        let mut out = GeoLocation::default();
        out.latitude = self.r.attr::<Float64>(&mut e, "latitude")?;
        out.longitude = self.r.attr::<Float64>(&mut e, "longitude")?;
        out.entity_name = self.r.required(&mut e, "entityName", |_: &String| true)?;
        out.entity_type = self.r.required(&mut e, "entityType", |_: &EntityTypeValue| true)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "address" if child.in_namespace(NS_CX) => {
                    if out.address.is_some() {
                        self.dup(&child);
                    } else {
                        out.address = Some(Box::new(self.cx_address(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_geo_locations(&mut self, el: &Elem) -> Res<GeoLocations> {
        let e = el.clone();
        let mut out = GeoLocations::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "geoLocation" if child.in_namespace(NS_CX) => {
                    if out.geo_location.is_some() {
                        self.dup(&child);
                    } else {
                        out.geo_location = Some(Box::new(self.cx_geo_location(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_geo_location_query_result(&mut self, el: &Elem) -> Res<GeoLocationQueryResult> {
        let e = el.clone();
        let mut out = GeoLocationQueryResult::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "geoLocationQuery" if child.in_namespace(NS_CX) => {
                    if out.geo_location_query.is_some() {
                        self.dup(&child);
                    } else {
                        out.geo_location_query = Some(Box::new(self.cx_geo_location_query(&child)?));
                    }
                }
                "geoLocations" if child.in_namespace(NS_CX) => {
                    if out.geo_locations.is_some() {
                        self.dup(&child);
                    } else {
                        out.geo_locations = Some(Box::new(self.cx_geo_locations(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_geo_location_query_results(&mut self, el: &Elem) -> Res<GeoLocationQueryResults> {
        let e = el.clone();
        let mut out = GeoLocationQueryResults::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "geoLocationQueryResult" if child.in_namespace(NS_CX) => {
                    out.geo_location_query_result.push(self.cx_geo_location_query_result(&child)?);
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_geo_polygon(&mut self, el: &Elem) -> Res<GeoPolygon> {
        let mut e = el.clone();
        let mut out = GeoPolygon::default();
        out.polygon_id = self.r.required(&mut e, "polygonId", |_: &String| true)?;
        out.num_points = self.r.required(&mut e, "numPoints", |_: &i64| true)?;
        out.pca_rings = self.r.required(&mut e, "pcaRings", |_: &String| true)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_geo_polygons(&mut self, el: &Elem) -> Res<GeoPolygons> {
        let e = el.clone();
        let mut out = GeoPolygons::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "geoPolygon" if child.in_namespace(NS_CX) => {
                    out.geo_polygon.push(self.cx_geo_polygon(&child)?);
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_copyrights(&mut self, el: &Elem) -> Res<Copyrights> {
        let e = el.clone();
        let mut out = Copyrights::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "copyright" if child.in_namespace(NS_CX) => {
                    out.copyright.extend(self.leaf_text(&child)?);
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_geo_data(&mut self, el: &Elem) -> Res<GeoData> {
        let mut e = el.clone();
        let mut out = GeoData::default();
        out.entity_name = self.r.required(&mut e, "entityName", |_: &String| true)?;
        out.entity_id = self.r.required(&mut e, "entityId", |_: &String| true)?;
        out.east = self.r.required(&mut e, "east", |_: &Float64| true)?;
        out.west = self.r.required(&mut e, "west", |_: &Float64| true)?;
        out.north = self.r.required(&mut e, "north", |_: &Float64| true)?;
        out.south = self.r.required(&mut e, "south", |_: &Float64| true)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "geoPolygons" if child.in_namespace(NS_CX) => {
                    if out.geo_polygons.is_some() {
                        self.dup(&child);
                    } else {
                        out.geo_polygons = Some(Box::new(self.cx_geo_polygons(&child)?));
                    }
                }
                "copyrights" if child.in_namespace(NS_CX) => {
                    if out.copyrights.is_some() {
                        self.dup(&child);
                    } else {
                        out.copyrights = Some(Box::new(self.cx_copyrights(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_geo_data_entity_query(&mut self, el: &Elem) -> Res<GeoDataEntityQuery> {
        let mut e = el.clone();
        let mut out = GeoDataEntityQuery::default();
        out.entity_type = self.r.required(&mut e, "entityType", |_: &EntityTypeValue| true)?;
        out.entity_id = self.r.required(&mut e, "entityId", |_: &String| true)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_geo_data_entity_query_result(&mut self, el: &Elem) -> Res<GeoDataEntityQueryResult> {
        let e = el.clone();
        let mut out = GeoDataEntityQueryResult::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "geoDataEntityQuery" if child.in_namespace(NS_CX) => {
                    if out.geo_data_entity_query.is_some() {
                        self.dup(&child);
                    } else {
                        out.geo_data_entity_query = Some(Box::new(self.cx_geo_data_entity_query(&child)?));
                    }
                }
                "geoData" if child.in_namespace(NS_CX) => {
                    if out.geo_data.is_some() {
                        self.dup(&child);
                    } else {
                        out.geo_data = Some(Box::new(self.cx_geo_data(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_geo_data_entity_query_results(&mut self, el: &Elem) -> Res<GeoDataEntityQueryResults> {
        let e = el.clone();
        let mut out = GeoDataEntityQueryResults::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "geoDataEntityQueryResult" if child.in_namespace(NS_CX) => {
                    out.geo_data_entity_query_result.push(self.cx_geo_data_entity_query_result(&child)?);
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_geo_data_point_query(&mut self, el: &Elem) -> Res<GeoDataPointQuery> {
        let mut e = el.clone();
        let mut out = GeoDataPointQuery::default();
        out.entity_type = self.r.required(&mut e, "entityType", |_: &EntityTypeValue| true)?;
        out.latitude = self.r.required(&mut e, "latitude", |_: &Float64| true)?;
        out.longitude = self.r.required(&mut e, "longitude", |_: &Float64| true)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_geo_data_point_to_entity_query(&mut self, el: &Elem) -> Res<GeoDataPointToEntityQuery> {
        let mut e = el.clone();
        let mut out = GeoDataPointToEntityQuery::default();
        out.entity_type = self.r.required(&mut e, "entityType", |_: &EntityTypeValue| true)?;
        out.entity_id = self.r.required(&mut e, "entityId", |_: &String| true)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_geo_data_point_to_entity_query_result(&mut self, el: &Elem) -> Res<GeoDataPointToEntityQueryResult> {
        let e = el.clone();
        let mut out = GeoDataPointToEntityQueryResult::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "geoDataPointQuery" if child.in_namespace(NS_CX) => {
                    if out.geo_data_point_query.is_some() {
                        self.dup(&child);
                    } else {
                        out.geo_data_point_query = Some(Box::new(self.cx_geo_data_point_query(&child)?));
                    }
                }
                "geoDataPointToEntityQuery" if child.in_namespace(NS_CX) => {
                    if out.geo_data_point_to_entity_query.is_some() {
                        self.dup(&child);
                    } else {
                        out.geo_data_point_to_entity_query = Some(Box::new(self.cx_geo_data_point_to_entity_query(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_geo_data_point_to_entity_query_results(&mut self, el: &Elem) -> Res<GeoDataPointToEntityQueryResults> {
        let e = el.clone();
        let mut out = GeoDataPointToEntityQueryResults::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "geoDataPointToEntityQueryResult" if child.in_namespace(NS_CX) => {
                    out.geo_data_point_to_entity_query_result.push(self.cx_geo_data_point_to_entity_query_result(&child)?);
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_geo_child_types(&mut self, el: &Elem) -> Res<GeoChildTypes> {
        let e = el.clone();
        let mut out = GeoChildTypes::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "entityType" if child.in_namespace(NS_CX) => {
                    out.entity_type.extend(self.leaf_typed::<EntityTypeValue>(&child)?);
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_geo_child_entities_query(&mut self, el: &Elem) -> Res<GeoChildEntitiesQuery> {
        let mut e = el.clone();
        let mut out = GeoChildEntitiesQuery::default();
        out.entity_id = self.r.required(&mut e, "entityId", |_: &String| true)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "geoChildTypes" if child.in_namespace(NS_CX) => {
                    if out.geo_child_types.is_some() {
                        self.dup(&child);
                    } else {
                        out.geo_child_types = Some(Box::new(self.cx_geo_child_types(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_geo_hierarchy_entity(&mut self, el: &Elem) -> Res<GeoHierarchyEntity> {
        let mut e = el.clone();
        let mut out = GeoHierarchyEntity::default();
        out.entity_name = self.r.required(&mut e, "entityName", |_: &String| true)?;
        out.entity_id = self.r.required(&mut e, "entityId", |_: &String| true)?;
        out.entity_type = self.r.required(&mut e, "entityType", |_: &EntityTypeValue| true)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_geo_child_entities(&mut self, el: &Elem) -> Res<GeoChildEntities> {
        let e = el.clone();
        let mut out = GeoChildEntities::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "geoHierarchyEntity" if child.in_namespace(NS_CX) => {
                    out.geo_hierarchy_entity.push(self.cx_geo_hierarchy_entity(&child)?);
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_geo_child_entities_query_result(&mut self, el: &Elem) -> Res<GeoChildEntitiesQueryResult> {
        let e = el.clone();
        let mut out = GeoChildEntitiesQueryResult::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "geoChildEntitiesQuery" if child.in_namespace(NS_CX) => {
                    if out.geo_child_entities_query.is_some() {
                        self.dup(&child);
                    } else {
                        out.geo_child_entities_query = Some(Box::new(self.cx_geo_child_entities_query(&child)?));
                    }
                }
                "geoChildEntities" if child.in_namespace(NS_CX) => {
                    if out.geo_child_entities.is_some() {
                        self.dup(&child);
                    } else {
                        out.geo_child_entities = Some(Box::new(self.cx_geo_child_entities(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_geo_child_entities_query_results(&mut self, el: &Elem) -> Res<GeoChildEntitiesQueryResults> {
        let e = el.clone();
        let mut out = GeoChildEntitiesQueryResults::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "geoChildEntitiesQueryResult" if child.in_namespace(NS_CX) => {
                    out.geo_child_entities_query_result.push(self.cx_geo_child_entities_query_result(&child)?);
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_geo_parent_entities_query(&mut self, el: &Elem) -> Res<GeoParentEntitiesQuery> {
        let mut e = el.clone();
        let mut out = GeoParentEntitiesQuery::default();
        out.entity_id = self.r.required(&mut e, "entityId", |_: &String| true)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_geo_entity(&mut self, el: &Elem) -> Res<GeoEntity> {
        let mut e = el.clone();
        let mut out = GeoEntity::default();
        out.entity_name = self.r.required(&mut e, "entityName", |_: &String| true)?;
        out.entity_type = self.r.required(&mut e, "entityType", |_: &EntityTypeValue| true)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_geo_parent_entity(&mut self, el: &Elem) -> Res<GeoParentEntity> {
        let mut e = el.clone();
        let mut out = GeoParentEntity::default();
        out.entity_id = self.r.required(&mut e, "entityId", |_: &String| true)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_geo_parent_entities_query_result(&mut self, el: &Elem) -> Res<GeoParentEntitiesQueryResult> {
        let e = el.clone();
        let mut out = GeoParentEntitiesQueryResult::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "geoParentEntitiesQuery" if child.in_namespace(NS_CX) => {
                    if out.geo_parent_entities_query.is_some() {
                        self.dup(&child);
                    } else {
                        out.geo_parent_entities_query = Some(Box::new(self.cx_geo_parent_entities_query(&child)?));
                    }
                }
                "geoEntity" if child.in_namespace(NS_CX) => {
                    if out.geo_entity.is_some() {
                        self.dup(&child);
                    } else {
                        out.geo_entity = Some(Box::new(self.cx_geo_entity(&child)?));
                    }
                }
                "geoParentEntity" if child.in_namespace(NS_CX) => {
                    if out.geo_parent_entity.is_some() {
                        self.dup(&child);
                    } else {
                        out.geo_parent_entity = Some(Box::new(self.cx_geo_parent_entity(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.geo_parent_entities_query.is_none() {
            self.r.note(K::MissingRequired, el, Some("geoParentEntitiesQuery"));
        }
        Ok(out)
    }

    pub(crate) fn cx_geo_parent_entities_query_results(&mut self, el: &Elem) -> Res<GeoParentEntitiesQueryResults> {
        let e = el.clone();
        let mut out = GeoParentEntitiesQueryResults::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "geoParentEntitiesQueryResult" if child.in_namespace(NS_CX) => {
                    out.geo_parent_entities_query_result.push(self.cx_geo_parent_entities_query_result(&child)?);
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_clear(&mut self, el: &Elem) -> Res<Clear> {
        let e = el.clone();
        let mut out = Clear::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "geoLocationQueryResults" if child.in_namespace(NS_CX) => {
                    if out.geo_location_query_results.is_some() {
                        self.dup(&child);
                    } else {
                        out.geo_location_query_results = Some(Box::new(self.cx_geo_location_query_results(&child)?));
                    }
                }
                "geoDataEntityQueryResults" if child.in_namespace(NS_CX) => {
                    if out.geo_data_entity_query_results.is_some() {
                        self.dup(&child);
                    } else {
                        out.geo_data_entity_query_results = Some(Box::new(self.cx_geo_data_entity_query_results(&child)?));
                    }
                }
                "geoDataPointToEntityQueryResults" if child.in_namespace(NS_CX) => {
                    if out.geo_data_point_to_entity_query_results.is_some() {
                        self.dup(&child);
                    } else {
                        out.geo_data_point_to_entity_query_results = Some(Box::new(self.cx_geo_data_point_to_entity_query_results(&child)?));
                    }
                }
                "geoChildEntitiesQueryResults" if child.in_namespace(NS_CX) => {
                    if out.geo_child_entities_query_results.is_some() {
                        self.dup(&child);
                    } else {
                        out.geo_child_entities_query_results = Some(Box::new(self.cx_geo_child_entities_query_results(&child)?));
                    }
                }
                "geoParentEntitiesQueryResults" if child.in_namespace(NS_CX) => {
                    if out.geo_parent_entities_query_results.is_some() {
                        self.dup(&child);
                    } else {
                        out.geo_parent_entities_query_results = Some(Box::new(self.cx_geo_parent_entities_query_results(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_geo_cache(&mut self, el: &Elem) -> Res<GeoCache> {
        let mut e = el.clone();
        let mut out = GeoCache::default();
        out.provider = self.r.required(&mut e, "provider", |_: &String| true)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "binary" if child.in_namespace(NS_CX) => {
                    out.choice.push(GeoCacheChoice::Binary(self.choice_text(&child)?));
                }
                "clear" if child.in_namespace(NS_CX) => {
                    out.choice.push(GeoCacheChoice::Clear(Box::new(self.cx_clear(&child)?)));
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_geography(&mut self, el: &Elem) -> Res<Geography> {
        let mut e = el.clone();
        let mut out = Geography::default();
        out.projection_type = self.r.attr::<GeoProjectionTypeValue>(&mut e, "projectionType")?;
        out.viewed_region_type = self.r.attr::<GeoMappingLevelValue>(&mut e, "viewedRegionType")?;
        out.culture_language = self.r.required(&mut e, "cultureLanguage", |_: &String| true)?;
        out.culture_region = self.r.required(&mut e, "cultureRegion", |_: &String| true)?;
        out.attribution = self.r.required(&mut e, "attribution", |_: &String| true)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "geoCache" if child.in_namespace(NS_CX) => {
                    if out.geo_cache.is_some() {
                        self.dup(&child);
                    } else {
                        out.geo_cache = Some(Box::new(self.cx_geo_cache(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_statistics(&mut self, el: &Elem) -> Res<Statistics> {
        let mut e = el.clone();
        let mut out = Statistics::default();
        out.quartile_method = self.r.attr::<QuartileMethodValue>(&mut e, "quartileMethod")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_subtotal_index(&mut self, el: &Elem) -> Res<SubtotalIndex> {
        let mut e = el.clone();
        let mut out = SubtotalIndex::default();
        out.val = self.r.required(&mut e, "val", |_: &u32| true)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_subtotals(&mut self, el: &Elem) -> Res<Subtotals> {
        let e = el.clone();
        let mut out = Subtotals::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "idx" if child.in_namespace(NS_CX) => {
                    out.idx.push(self.cx_subtotal_index(&child)?);
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_series_layout_properties(&mut self, el: &Elem) -> Res<SeriesLayoutProperties> {
        let e = el.clone();
        let mut out = SeriesLayoutProperties::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "parentLabelLayout" if child.in_namespace(NS_CX) => {
                    if out.parent_label_layout.is_some() {
                        self.dup(&child);
                    } else {
                        out.parent_label_layout = Some(Box::new(self.cx_parent_label_layout(&child)?));
                    }
                }
                "regionLabelLayout" if child.in_namespace(NS_CX) => {
                    if out.region_label_layout.is_some() {
                        self.dup(&child);
                    } else {
                        out.region_label_layout = Some(Box::new(self.cx_region_label_layout(&child)?));
                    }
                }
                "visibility" if child.in_namespace(NS_CX) => {
                    if out.visibility.is_some() {
                        self.dup(&child);
                    } else {
                        out.visibility = Some(Box::new(self.cx_series_element_visibilities(&child)?));
                    }
                }
                "aggregation" if child.in_namespace(NS_CX) => {
                    if out.aggregation.is_some() {
                        self.dup(&child);
                    } else {
                        out.aggregation = Some(Box::new(self.cx_aggregation(&child)?));
                    }
                }
                "binning" if child.in_namespace(NS_CX) => {
                    if out.binning.is_some() {
                        self.dup(&child);
                    } else {
                        out.binning = Some(Box::new(self.cx_binning(&child)?));
                    }
                }
                "geography" if child.in_namespace(NS_CX) => {
                    if out.geography.is_some() {
                        self.dup(&child);
                    } else {
                        out.geography = Some(Box::new(self.cx_geography(&child)?));
                    }
                }
                "statistics" if child.in_namespace(NS_CX) => {
                    if out.statistics.is_some() {
                        self.dup(&child);
                    } else {
                        out.statistics = Some(Box::new(self.cx_statistics(&child)?));
                    }
                }
                "subtotals" if child.in_namespace(NS_CX) => {
                    if out.subtotals.is_some() {
                        self.dup(&child);
                    } else {
                        out.subtotals = Some(Box::new(self.cx_subtotals(&child)?));
                    }
                }
                "extLst" if child.in_namespace(NS_CX) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.cx_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_data_point(&mut self, el: &Elem) -> Res<DataPoint> {
        let mut e = el.clone();
        let mut out = DataPoint::default();
        out.idx = self.r.required(&mut e, "idx", |_: &u32| true)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "spPr" if child.in_namespace(NS_CX) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "extLst" if child.in_namespace(NS_CX) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.cx_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_extreme_value_color_position(&mut self, el: &Elem) -> Res<ExtremeValueColorPosition> {
        let e = el.clone();
        let out = ExtremeValueColorPosition::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_number_color_position(&mut self, el: &Elem) -> Res<NumberColorPosition> {
        let mut e = el.clone();
        let mut out = NumberColorPosition::default();
        out.val = self.r.required(&mut e, "val", |_: &Float64| true)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_percentage_color_position(&mut self, el: &Elem) -> Res<PercentageColorPosition> {
        let mut e = el.clone();
        let mut out = PercentageColorPosition::default();
        out.val = self.r.required(&mut e, "val", |_: &Float64| true)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_value_color_end_position(&mut self, el: &Elem) -> Res<ValueColorEndPosition> {
        let e = el.clone();
        let mut out = ValueColorEndPosition::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "extremeValue" if child.in_namespace(NS_CX) => {
                    if out.extreme_value.is_some() {
                        self.dup(&child);
                    } else {
                        out.extreme_value = Some(Box::new(self.cx_extreme_value_color_position(&child)?));
                    }
                }
                "number" if child.in_namespace(NS_CX) => {
                    if out.number.is_some() {
                        self.dup(&child);
                    } else {
                        out.number = Some(Box::new(self.cx_number_color_position(&child)?));
                    }
                }
                "percent" if child.in_namespace(NS_CX) => {
                    if out.percent.is_some() {
                        self.dup(&child);
                    } else {
                        out.percent = Some(Box::new(self.cx_percentage_color_position(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_value_color_middle_position(&mut self, el: &Elem) -> Res<ValueColorMiddlePosition> {
        let e = el.clone();
        let mut out = ValueColorMiddlePosition::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "number" if child.in_namespace(NS_CX) => {
                    if out.number.is_some() {
                        self.dup(&child);
                    } else {
                        out.number = Some(Box::new(self.cx_number_color_position(&child)?));
                    }
                }
                "percent" if child.in_namespace(NS_CX) => {
                    if out.percent.is_some() {
                        self.dup(&child);
                    } else {
                        out.percent = Some(Box::new(self.cx_percentage_color_position(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_value_color_positions(&mut self, el: &Elem) -> Res<ValueColorPositions> {
        let mut e = el.clone();
        let mut out = ValueColorPositions::default();
        out.count = self.r.attr_in(&mut e, "count", |v: &i32| *v >= 2 && *v <= 3)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "min" if child.in_namespace(NS_CX) => {
                    if out.min.is_some() {
                        self.dup(&child);
                    } else {
                        out.min = Some(Box::new(self.cx_value_color_end_position(&child)?));
                    }
                }
                "mid" if child.in_namespace(NS_CX) => {
                    if out.mid.is_some() {
                        self.dup(&child);
                    } else {
                        out.mid = Some(Box::new(self.cx_value_color_middle_position(&child)?));
                    }
                }
                "max" if child.in_namespace(NS_CX) => {
                    if out.max.is_some() {
                        self.dup(&child);
                    } else {
                        out.max = Some(Box::new(self.cx_value_color_end_position(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_data_label_visibilities(&mut self, el: &Elem) -> Res<DataLabelVisibilities> {
        let mut e = el.clone();
        let mut out = DataLabelVisibilities::default();
        out.series_name = self.r.attr::<bool>(&mut e, "seriesName")?;
        out.category_name = self.r.attr::<bool>(&mut e, "categoryName")?;
        out.value = self.r.attr::<bool>(&mut e, "value")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_data_label(&mut self, el: &Elem) -> Res<DataLabel> {
        let mut e = el.clone();
        let mut out = DataLabel::default();
        out.idx = self.r.required(&mut e, "idx", |_: &u32| true)?;
        out.pos = self.r.attr::<DataLabelPosValue>(&mut e, "pos")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "numFmt" if child.in_namespace(NS_CX) => {
                    if out.num_fmt.is_some() {
                        self.dup(&child);
                    } else {
                        out.num_fmt = Some(Box::new(self.cx_number_format(&child)?));
                    }
                }
                "spPr" if child.in_namespace(NS_CX) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "txPr" if child.in_namespace(NS_CX) => {
                    if out.tx_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.tx_pr = Some(self.text_body(&child)?);
                    }
                }
                "visibility" if child.in_namespace(NS_CX) => {
                    if out.visibility.is_some() {
                        self.dup(&child);
                    } else {
                        out.visibility = Some(Box::new(self.cx_data_label_visibilities(&child)?));
                    }
                }
                "separator" if child.in_namespace(NS_CX) => {
                    if out.separator.is_some() {
                        self.dup(&child);
                    } else {
                        out.separator = self.leaf_text(&child)?;
                    }
                }
                "extLst" if child.in_namespace(NS_CX) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.cx_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_data_label_hidden(&mut self, el: &Elem) -> Res<DataLabelHidden> {
        let mut e = el.clone();
        let mut out = DataLabelHidden::default();
        out.idx = self.r.required(&mut e, "idx", |_: &u32| true)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_data_labels(&mut self, el: &Elem) -> Res<DataLabels> {
        let mut e = el.clone();
        let mut out = DataLabels::default();
        out.pos = self.r.attr::<DataLabelPosValue>(&mut e, "pos")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "numFmt" if child.in_namespace(NS_CX) => {
                    if out.num_fmt.is_some() {
                        self.dup(&child);
                    } else {
                        out.num_fmt = Some(Box::new(self.cx_number_format(&child)?));
                    }
                }
                "spPr" if child.in_namespace(NS_CX) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "txPr" if child.in_namespace(NS_CX) => {
                    if out.tx_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.tx_pr = Some(self.text_body(&child)?);
                    }
                }
                "visibility" if child.in_namespace(NS_CX) => {
                    if out.visibility.is_some() {
                        self.dup(&child);
                    } else {
                        out.visibility = Some(Box::new(self.cx_data_label_visibilities(&child)?));
                    }
                }
                "separator" if child.in_namespace(NS_CX) => {
                    if out.separator.is_some() {
                        self.dup(&child);
                    } else {
                        out.separator = self.leaf_text(&child)?;
                    }
                }
                "dataLabel" if child.in_namespace(NS_CX) => {
                    self.charge(ChartBound::DataLabels)?;
                    out.data_label.push(self.cx_data_label(&child)?);
                }
                "dataLabelHidden" if child.in_namespace(NS_CX) => {
                    out.data_label_hidden.push(self.cx_data_label_hidden(&child)?);
                }
                "extLst" if child.in_namespace(NS_CX) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.cx_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_series(&mut self, el: &Elem) -> Res<Series> {
        let mut e = el.clone();
        let mut out = Series::default();
        out.layout_id = self.r.required(&mut e, "layoutId", |_: &SeriesLayoutValue| true)?;
        out.hidden = self.r.attr::<bool>(&mut e, "hidden")?;
        out.owner_idx = self.r.attr::<u32>(&mut e, "ownerIdx")?;
        out.unique_id = self.r.attr::<String>(&mut e, "uniqueId")?;
        out.format_idx = self.r.attr::<u32>(&mut e, "formatIdx")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "tx" if child.in_namespace(NS_CX) => {
                    if out.tx.is_some() {
                        self.dup(&child);
                    } else {
                        out.tx = Some(Box::new(self.cx_text(&child)?));
                    }
                }
                "spPr" if child.in_namespace(NS_CX) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "valueColors" if child.in_namespace(NS_CX) => {
                    if out.value_colors.is_some() {
                        self.dup(&child);
                    } else {
                        out.value_colors = Some(Box::new(self.cx_value_colors(&child)?));
                    }
                }
                "valueColorPositions" if child.in_namespace(NS_CX) => {
                    if out.value_color_positions.is_some() {
                        self.dup(&child);
                    } else {
                        out.value_color_positions = Some(Box::new(self.cx_value_color_positions(&child)?));
                    }
                }
                "dataPt" if child.in_namespace(NS_CX) => {
                    out.data_pt.push(self.cx_data_point(&child)?);
                }
                "dataLabels" if child.in_namespace(NS_CX) => {
                    if out.data_labels.is_some() {
                        self.dup(&child);
                    } else {
                        out.data_labels = Some(Box::new(self.cx_data_labels(&child)?));
                    }
                }
                "dataId" if child.in_namespace(NS_CX) => {
                    if out.data_id.is_some() {
                        self.dup(&child);
                    } else {
                        out.data_id = Some(Box::new(self.cx_data_id(&child)?));
                    }
                }
                "layoutPr" if child.in_namespace(NS_CX) => {
                    if out.layout_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.layout_pr = Some(Box::new(self.cx_series_layout_properties(&child)?));
                    }
                }
                "axisId" if child.in_namespace(NS_CX) => {
                    out.axis_id.extend(self.leaf_typed::<u32>(&child)?);
                }
                "extLst" if child.in_namespace(NS_CX) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.cx_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_legend(&mut self, el: &Elem) -> Res<Legend> {
        let mut e = el.clone();
        let mut out = Legend::default();
        out.pos = self.r.attr::<SidePosValue>(&mut e, "pos")?;
        out.align = self.r.attr::<PosAlignValue>(&mut e, "align")?;
        out.overlay = self.r.attr::<bool>(&mut e, "overlay")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "spPr" if child.in_namespace(NS_CX) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "txPr" if child.in_namespace(NS_CX) => {
                    if out.tx_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.tx_pr = Some(self.text_body(&child)?);
                    }
                }
                "offset" if child.in_namespace(NS_CX) => {
                    if out.offset.is_some() {
                        self.dup(&child);
                    } else {
                        out.offset = Some(Box::new(self.cx_offset(&child)?));
                    }
                }
                "extLst" if child.in_namespace(NS_CX) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.cx_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_plot_surface(&mut self, el: &Elem) -> Res<PlotSurface> {
        let e = el.clone();
        let mut out = PlotSurface::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "spPr" if child.in_namespace(NS_CX) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "extLst" if child.in_namespace(NS_CX) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.cx_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_plot_area_region(&mut self, el: &Elem) -> Res<PlotAreaRegion> {
        let e = el.clone();
        let mut out = PlotAreaRegion::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "plotSurface" if child.in_namespace(NS_CX) => {
                    if out.plot_surface.is_some() {
                        self.dup(&child);
                    } else {
                        out.plot_surface = Some(Box::new(self.cx_plot_surface(&child)?));
                    }
                }
                "series" if child.in_namespace(NS_CX) => {
                    self.charge(ChartBound::Series)?;
                    out.series.push(self.cx_series(&child)?);
                }
                "extLst" if child.in_namespace(NS_CX) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.cx_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_plot_area(&mut self, el: &Elem) -> Res<PlotArea> {
        let e = el.clone();
        let mut out = PlotArea::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "plotAreaRegion" if child.in_namespace(NS_CX) => {
                    if out.plot_area_region.is_some() {
                        self.dup(&child);
                    } else {
                        out.plot_area_region = Some(Box::new(self.cx_plot_area_region(&child)?));
                    }
                }
                "axis" if child.in_namespace(NS_CX) => {
                    out.axis.push(self.cx_axis(&child)?);
                }
                "spPr" if child.in_namespace(NS_CX) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "extLst" if child.in_namespace(NS_CX) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.cx_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.plot_area_region.is_none() {
            self.r.note(K::MissingRequired, el, Some("plotAreaRegion"));
        }
        Ok(out)
    }

    pub(crate) fn cx_chart(&mut self, el: &Elem) -> Res<Chart> {
        let e = el.clone();
        let mut out = Chart::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "title" if child.in_namespace(NS_CX) => {
                    if out.title.is_some() {
                        self.dup(&child);
                    } else {
                        out.title = Some(Box::new(self.cx_chart_title(&child)?));
                    }
                }
                "plotArea" if child.in_namespace(NS_CX) => {
                    if out.plot_area.is_some() {
                        self.dup(&child);
                    } else {
                        out.plot_area = Some(Box::new(self.cx_plot_area(&child)?));
                    }
                }
                "legend" if child.in_namespace(NS_CX) => {
                    if out.legend.is_some() {
                        self.dup(&child);
                    } else {
                        out.legend = Some(Box::new(self.cx_legend(&child)?));
                    }
                }
                "extLst" if child.in_namespace(NS_CX) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.cx_extension_list(&child)?));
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

    pub(crate) fn cx_binding(&mut self, el: &Elem) -> Res<Binding> {
        let mut e = el.clone();
        let mut out = Binding::default();
        out.name = self.r.required(&mut e, "name", |_: &String| true)?;
        out.id = self.r.required(&mut e, "id", |_: &u32| true)?;
        out.type_ = self.r.required(&mut e, "type", |_: &String| true)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_bindings(&mut self, el: &Elem) -> Res<Bindings> {
        let e = el.clone();
        let mut out = Bindings::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "binding" if child.in_namespace(NS_CX) => {
                    out.binding.push(self.cx_binding(&child)?);
                }
                "extLst" if child.in_namespace(NS_CX) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.cx_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_artifact(&mut self, el: &Elem) -> Res<Artifact> {
        let mut e = el.clone();
        let mut out = Artifact::default();
        out.source = self.r.attr::<String>(&mut e, "source")?;
        out.name = self.r.required(&mut e, "name", |_: &String| true)?;
        out.type_ = self.r.required(&mut e, "type", |_: &ArtifactTypeValue| true)?;
        self.r.finish(&e);
        out.value = self.r.text(el)?;
        let _ = &e;
        Ok(out)
    }

    pub(crate) fn cx_artifacts(&mut self, el: &Elem) -> Res<Artifacts> {
        let e = el.clone();
        let mut out = Artifacts::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "artifact" if child.in_namespace(NS_CX) => {
                    out.artifact.push(self.cx_artifact(&child)?);
                }
                "extLst" if child.in_namespace(NS_CX) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.cx_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.artifact.is_empty() {
            self.r.note(K::MissingRequired, el, Some("artifact"));
        }
        Ok(out)
    }

    pub(crate) fn cx_dashboard(&mut self, el: &Elem) -> Res<Dashboard> {
        let mut e = el.clone();
        let mut out = Dashboard::default();
        out.entrypoint = self.r.required(&mut e, "entrypoint", |_: &String| true)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "bindings" if child.in_namespace(NS_CX) => {
                    if out.bindings.is_some() {
                        self.dup(&child);
                    } else {
                        out.bindings = Some(Box::new(self.cx_bindings(&child)?));
                    }
                }
                "artifacts" if child.in_namespace(NS_CX) => {
                    if out.artifacts.is_some() {
                        self.dup(&child);
                    } else {
                        out.artifacts = Some(Box::new(self.cx_artifacts(&child)?));
                    }
                }
                "extLst" if child.in_namespace(NS_CX) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.cx_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.bindings.is_none() {
            self.r.note(K::MissingRequired, el, Some("bindings"));
        }
        if out.artifacts.is_none() {
            self.r.note(K::MissingRequired, el, Some("artifacts"));
        }
        Ok(out)
    }

    pub(crate) fn cx_format_override(&mut self, el: &Elem) -> Res<FormatOverride> {
        let mut e = el.clone();
        let mut out = FormatOverride::default();
        out.idx = self.r.required(&mut e, "idx", |_: &u32| true)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "spPr" if child.in_namespace(NS_CX) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "extLst" if child.in_namespace(NS_CX) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.cx_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_format_overrides(&mut self, el: &Elem) -> Res<FormatOverrides> {
        let e = el.clone();
        let mut out = FormatOverrides::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "fmtOvr" if child.in_namespace(NS_CX) => {
                    out.fmt_ovr.push(self.cx_format_override(&child)?);
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_header_footer(&mut self, el: &Elem) -> Res<HeaderFooter> {
        let mut e = el.clone();
        let mut out = HeaderFooter::default();
        out.align_with_margins = self.r.attr::<bool>(&mut e, "alignWithMargins")?;
        out.different_odd_even = self.r.attr::<bool>(&mut e, "differentOddEven")?;
        out.different_first = self.r.attr::<bool>(&mut e, "differentFirst")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "oddHeader" if child.in_namespace(NS_CX) => {
                    if out.odd_header.is_some() {
                        self.dup(&child);
                    } else {
                        out.odd_header = self.leaf_text(&child)?;
                    }
                }
                "oddFooter" if child.in_namespace(NS_CX) => {
                    if out.odd_footer.is_some() {
                        self.dup(&child);
                    } else {
                        out.odd_footer = self.leaf_text(&child)?;
                    }
                }
                "evenHeader" if child.in_namespace(NS_CX) => {
                    if out.even_header.is_some() {
                        self.dup(&child);
                    } else {
                        out.even_header = self.leaf_text(&child)?;
                    }
                }
                "evenFooter" if child.in_namespace(NS_CX) => {
                    if out.even_footer.is_some() {
                        self.dup(&child);
                    } else {
                        out.even_footer = self.leaf_text(&child)?;
                    }
                }
                "firstHeader" if child.in_namespace(NS_CX) => {
                    if out.first_header.is_some() {
                        self.dup(&child);
                    } else {
                        out.first_header = self.leaf_text(&child)?;
                    }
                }
                "firstFooter" if child.in_namespace(NS_CX) => {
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

    pub(crate) fn cx_page_margins(&mut self, el: &Elem) -> Res<PageMargins> {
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

    pub(crate) fn cx_page_setup(&mut self, el: &Elem) -> Res<PageSetup> {
        let mut e = el.clone();
        let mut out = PageSetup::default();
        out.paper_size = self.r.attr::<u32>(&mut e, "paperSize")?;
        out.first_page_number = self.r.attr::<u32>(&mut e, "firstPageNumber")?;
        out.orientation = self.r.attr::<PageOrientationValue>(&mut e, "orientation")?;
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

    pub(crate) fn cx_print_settings(&mut self, el: &Elem) -> Res<PrintSettings> {
        let e = el.clone();
        let mut out = PrintSettings::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "headerFooter" if child.in_namespace(NS_CX) => {
                    if out.header_footer.is_some() {
                        self.dup(&child);
                    } else {
                        out.header_footer = Some(Box::new(self.cx_header_footer(&child)?));
                    }
                }
                "pageMargins" if child.in_namespace(NS_CX) => {
                    if out.page_margins.is_some() {
                        self.dup(&child);
                    } else {
                        out.page_margins = Some(Box::new(self.cx_page_margins(&child)?));
                    }
                }
                "pageSetup" if child.in_namespace(NS_CX) => {
                    if out.page_setup.is_some() {
                        self.dup(&child);
                    } else {
                        out.page_setup = Some(Box::new(self.cx_page_setup(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cx_chart_space(&mut self, el: &Elem) -> Res<ChartSpace> {
        let mut e = el.clone();
        let mut out = ChartSpace::default();
        out.version = self.r.attr::<String>(&mut e, "version")?;
        out.feature_list = self.r.attr::<String>(&mut e, "featureList")?;
        out.fallback_img = self.r.attr::<String>(&mut e, "fallbackImg")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "chartData" if child.in_namespace(NS_CX) => {
                    if out.chart_data.is_some() {
                        self.dup(&child);
                    } else {
                        out.chart_data = Some(Box::new(self.cx_chart_data(&child)?));
                    }
                }
                "chart" if child.in_namespace(NS_CX) => {
                    if out.chart.is_some() {
                        self.dup(&child);
                    } else {
                        out.chart = Some(Box::new(self.cx_chart(&child)?));
                    }
                }
                "dashboard" if child.in_namespace(NS_CX) => {
                    if out.dashboard.is_some() {
                        self.dup(&child);
                    } else {
                        out.dashboard = Some(Box::new(self.cx_dashboard(&child)?));
                    }
                }
                "spPr" if child.in_namespace(NS_CX) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "txPr" if child.in_namespace(NS_CX) => {
                    if out.tx_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.tx_pr = Some(self.text_body(&child)?);
                    }
                }
                "clrMapOvr" if child.in_namespace(NS_CX) => {
                    if out.clr_map_ovr.is_some() {
                        self.dup(&child);
                    } else {
                        out.clr_map_ovr = Some(self.retain(&child));
                    }
                }
                "fmtOvrs" if child.in_namespace(NS_CX) => {
                    if out.fmt_ovrs.is_some() {
                        self.dup(&child);
                    } else {
                        out.fmt_ovrs = Some(Box::new(self.cx_format_overrides(&child)?));
                    }
                }
                "printSettings" if child.in_namespace(NS_CX) => {
                    if out.print_settings.is_some() {
                        self.dup(&child);
                    } else {
                        out.print_settings = Some(Box::new(self.cx_print_settings(&child)?));
                    }
                }
                "extLst" if child.in_namespace(NS_CX) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(Box::new(self.cx_extension_list(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.chart_data.is_none() {
            self.r.note(K::MissingRequired, el, Some("chartData"));
        }
        Ok(out)
    }

}
