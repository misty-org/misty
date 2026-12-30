// Generated once from ms-odrawxml-15.xsd by a tool that is not in this repository. Edit by hand, with care.
//! The reader for this namespace's types.

#[allow(unused_imports)] // Each namespace uses its own few of these.
use misty_slides_model::chart::{cs::*, OpenList, Open};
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
    pub(crate) fn cs_color_style_variation(&mut self, el: &Elem) -> Res<ColorStyleVariation> {
        let e = el.clone();
        let mut out = ColorStyleVariation::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "tint" | "shade" | "comp" | "inv" | "gray" | "alpha" | "alphaOff" | "alphaMod" | "hue" | "hueOff" | "hueMod" | "sat" | "satOff" | "satMod" | "lum" | "lumOff" | "lumMod" | "red" | "redOff" | "redMod" | "green" | "greenOff" | "greenMod" | "blue" | "blueOff" | "blueMod" | "gamma" | "invGamma" if child.in_namespace(ns::DML) => {
                    out.transforms.push(self.retain(&child));
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cs_color_style(&mut self, el: &Elem) -> Res<ColorStyle> {
        let mut e = el.clone();
        let mut out = ColorStyle::default();
        out.meth = self.r.required(&mut e, "meth", |_: &Open<ColorStyleMethodEnumValue>| true)?;
        out.id = self.r.attr::<u32>(&mut e, "id")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "scrgbClr" | "srgbClr" | "hslClr" | "sysClr" | "schemeClr" | "prstClr" if child.in_namespace(ns::DML) => {
                    out.colors.extend(self.color_value(&child));
                }
                "variation" if child.in_namespace(NS_CS) => {
                    out.variation.push(self.cs_color_style_variation(&child)?);
                }
                "extLst" if child.in_namespace(NS_CS) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(self.retain(&child));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.colors.is_empty() {
            self.r.note(K::MissingRequired, el, Some("scrgbClr"));
        }
        Ok(out)
    }

    pub(crate) fn cs_style_color(&mut self, el: &Elem) -> Res<StyleColor> {
        let mut e = el.clone();
        let mut out = StyleColor::default();
        out.val = self.r.attr::<Open<StyleColorEnumValue>>(&mut e, "val")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "tint" | "shade" | "comp" | "inv" | "gray" | "alpha" | "alphaOff" | "alphaMod" | "hue" | "hueOff" | "hueMod" | "sat" | "satOff" | "satMod" | "lum" | "lumOff" | "lumMod" | "red" | "redOff" | "redMod" | "green" | "greenOff" | "greenMod" | "blue" | "blueOff" | "blueMod" | "gamma" | "invGamma" if child.in_namespace(ns::DML) => {
                    out.transforms.push(self.retain(&child));
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cs_style_reference(&mut self, el: &Elem) -> Res<StyleReference> {
        let mut e = el.clone();
        let mut out = StyleReference::default();
        out.idx = self.r.required(&mut e, "idx", |_: &String| true)?;
        out.mods = self.r.attr::<OpenList<StyleReferenceModifierEnumValue>>(&mut e, "mods")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "scrgbClr" | "srgbClr" | "hslClr" | "sysClr" | "schemeClr" | "prstClr" if child.in_namespace(ns::DML) => {
                    if out.color.is_some() {
                        self.dup(&child);
                    } else {
                        out.color = self.color_value(&child);
                    }
                }
                "styleClr" if child.in_namespace(NS_CS) => {
                    if out.style_clr.is_some() {
                        self.dup(&child);
                    } else {
                        out.style_clr = Some(Box::new(self.cs_style_color(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cs_font_reference(&mut self, el: &Elem) -> Res<FontReference> {
        let mut e = el.clone();
        let mut out = FontReference::default();
        out.idx = self.r.required(&mut e, "idx", |_: &String| true)?;
        out.mods = self.r.attr::<OpenList<StyleReferenceModifierEnumValue>>(&mut e, "mods")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "scrgbClr" | "srgbClr" | "hslClr" | "sysClr" | "schemeClr" | "prstClr" if child.in_namespace(ns::DML) => {
                    if out.color.is_some() {
                        self.dup(&child);
                    } else {
                        out.color = self.color_value(&child);
                    }
                }
                "styleClr" if child.in_namespace(NS_CS) => {
                    if out.style_clr.is_some() {
                        self.dup(&child);
                    } else {
                        out.style_clr = Some(Box::new(self.cs_style_color(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cs_marker_layout(&mut self, el: &Elem) -> Res<MarkerLayout> {
        let mut e = el.clone();
        let mut out = MarkerLayout::default();
        out.symbol = self.r.attr::<MarkerStyleValue>(&mut e, "symbol")?;
        out.size = self.r.attr_in(&mut e, "size", |v: &u8| *v >= 2 && *v <= 72)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn cs_style_entry(&mut self, el: &Elem) -> Res<StyleEntry> {
        let mut e = el.clone();
        let mut out = StyleEntry::default();
        out.mods = self.r.attr::<OpenList<StyleEntryModifierEnumValue>>(&mut e, "mods")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "lnRef" if child.in_namespace(NS_CS) => {
                    if out.ln_ref.is_some() {
                        self.dup(&child);
                    } else {
                        out.ln_ref = Some(Box::new(self.cs_style_reference(&child)?));
                    }
                }
                "lineWidthScale" if child.in_namespace(NS_CS) => {
                    if out.line_width_scale.is_some() {
                        self.dup(&child);
                    } else {
                        out.line_width_scale = self.leaf_typed::<Float64>(&child)?;
                    }
                }
                "fillRef" if child.in_namespace(NS_CS) => {
                    if out.fill_ref.is_some() {
                        self.dup(&child);
                    } else {
                        out.fill_ref = Some(Box::new(self.cs_style_reference(&child)?));
                    }
                }
                "effectRef" if child.in_namespace(NS_CS) => {
                    if out.effect_ref.is_some() {
                        self.dup(&child);
                    } else {
                        out.effect_ref = Some(Box::new(self.cs_style_reference(&child)?));
                    }
                }
                "fontRef" if child.in_namespace(NS_CS) => {
                    if out.font_ref.is_some() {
                        self.dup(&child);
                    } else {
                        out.font_ref = Some(Box::new(self.cs_font_reference(&child)?));
                    }
                }
                "spPr" if child.in_namespace(NS_CS) => {
                    if out.sp_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.sp_pr = Some(self.shape(&child)?);
                    }
                }
                "defRPr" if child.in_namespace(NS_CS) => {
                    if out.def_r_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.def_r_pr = Some(self.retain(&child));
                    }
                }
                "bodyPr" if child.in_namespace(NS_CS) => {
                    if out.body_pr.is_some() {
                        self.dup(&child);
                    } else {
                        out.body_pr = Some(self.retain(&child));
                    }
                }
                "extLst" if child.in_namespace(NS_CS) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(self.retain(&child));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.ln_ref.is_none() {
            self.r.note(K::MissingRequired, el, Some("lnRef"));
        }
        if out.fill_ref.is_none() {
            self.r.note(K::MissingRequired, el, Some("fillRef"));
        }
        if out.effect_ref.is_none() {
            self.r.note(K::MissingRequired, el, Some("effectRef"));
        }
        if out.font_ref.is_none() {
            self.r.note(K::MissingRequired, el, Some("fontRef"));
        }
        Ok(out)
    }

    pub(crate) fn cs_chart_style(&mut self, el: &Elem) -> Res<ChartStyle> {
        let mut e = el.clone();
        let mut out = ChartStyle::default();
        out.id = self.r.attr::<u32>(&mut e, "id")?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "axisTitle" if child.in_namespace(NS_CS) => {
                    if out.axis_title.is_some() {
                        self.dup(&child);
                    } else {
                        out.axis_title = Some(Box::new(self.cs_style_entry(&child)?));
                    }
                }
                "categoryAxis" if child.in_namespace(NS_CS) => {
                    if out.category_axis.is_some() {
                        self.dup(&child);
                    } else {
                        out.category_axis = Some(Box::new(self.cs_style_entry(&child)?));
                    }
                }
                "chartArea" if child.in_namespace(NS_CS) => {
                    if out.chart_area.is_some() {
                        self.dup(&child);
                    } else {
                        out.chart_area = Some(Box::new(self.cs_style_entry(&child)?));
                    }
                }
                "dataLabel" if child.in_namespace(NS_CS) => {
                    if out.data_label.is_some() {
                        self.dup(&child);
                    } else {
                        out.data_label = Some(Box::new(self.cs_style_entry(&child)?));
                    }
                }
                "dataLabelCallout" if child.in_namespace(NS_CS) => {
                    if out.data_label_callout.is_some() {
                        self.dup(&child);
                    } else {
                        out.data_label_callout = Some(Box::new(self.cs_style_entry(&child)?));
                    }
                }
                "dataPoint" if child.in_namespace(NS_CS) => {
                    if out.data_point.is_some() {
                        self.dup(&child);
                    } else {
                        out.data_point = Some(Box::new(self.cs_style_entry(&child)?));
                    }
                }
                "dataPoint3D" if child.in_namespace(NS_CS) => {
                    if out.data_point3_d.is_some() {
                        self.dup(&child);
                    } else {
                        out.data_point3_d = Some(Box::new(self.cs_style_entry(&child)?));
                    }
                }
                "dataPointLine" if child.in_namespace(NS_CS) => {
                    if out.data_point_line.is_some() {
                        self.dup(&child);
                    } else {
                        out.data_point_line = Some(Box::new(self.cs_style_entry(&child)?));
                    }
                }
                "dataPointMarker" if child.in_namespace(NS_CS) => {
                    if out.data_point_marker.is_some() {
                        self.dup(&child);
                    } else {
                        out.data_point_marker = Some(Box::new(self.cs_style_entry(&child)?));
                    }
                }
                "dataPointMarkerLayout" if child.in_namespace(NS_CS) => {
                    if out.data_point_marker_layout.is_some() {
                        self.dup(&child);
                    } else {
                        out.data_point_marker_layout = Some(Box::new(self.cs_marker_layout(&child)?));
                    }
                }
                "dataPointWireframe" if child.in_namespace(NS_CS) => {
                    if out.data_point_wireframe.is_some() {
                        self.dup(&child);
                    } else {
                        out.data_point_wireframe = Some(Box::new(self.cs_style_entry(&child)?));
                    }
                }
                "dataTable" if child.in_namespace(NS_CS) => {
                    if out.data_table.is_some() {
                        self.dup(&child);
                    } else {
                        out.data_table = Some(Box::new(self.cs_style_entry(&child)?));
                    }
                }
                "downBar" if child.in_namespace(NS_CS) => {
                    if out.down_bar.is_some() {
                        self.dup(&child);
                    } else {
                        out.down_bar = Some(Box::new(self.cs_style_entry(&child)?));
                    }
                }
                "dropLine" if child.in_namespace(NS_CS) => {
                    if out.drop_line.is_some() {
                        self.dup(&child);
                    } else {
                        out.drop_line = Some(Box::new(self.cs_style_entry(&child)?));
                    }
                }
                "errorBar" if child.in_namespace(NS_CS) => {
                    if out.error_bar.is_some() {
                        self.dup(&child);
                    } else {
                        out.error_bar = Some(Box::new(self.cs_style_entry(&child)?));
                    }
                }
                "floor" if child.in_namespace(NS_CS) => {
                    if out.floor.is_some() {
                        self.dup(&child);
                    } else {
                        out.floor = Some(Box::new(self.cs_style_entry(&child)?));
                    }
                }
                "gridlineMajor" if child.in_namespace(NS_CS) => {
                    if out.gridline_major.is_some() {
                        self.dup(&child);
                    } else {
                        out.gridline_major = Some(Box::new(self.cs_style_entry(&child)?));
                    }
                }
                "gridlineMinor" if child.in_namespace(NS_CS) => {
                    if out.gridline_minor.is_some() {
                        self.dup(&child);
                    } else {
                        out.gridline_minor = Some(Box::new(self.cs_style_entry(&child)?));
                    }
                }
                "hiLoLine" if child.in_namespace(NS_CS) => {
                    if out.hi_lo_line.is_some() {
                        self.dup(&child);
                    } else {
                        out.hi_lo_line = Some(Box::new(self.cs_style_entry(&child)?));
                    }
                }
                "leaderLine" if child.in_namespace(NS_CS) => {
                    if out.leader_line.is_some() {
                        self.dup(&child);
                    } else {
                        out.leader_line = Some(Box::new(self.cs_style_entry(&child)?));
                    }
                }
                "legend" if child.in_namespace(NS_CS) => {
                    if out.legend.is_some() {
                        self.dup(&child);
                    } else {
                        out.legend = Some(Box::new(self.cs_style_entry(&child)?));
                    }
                }
                "plotArea" if child.in_namespace(NS_CS) => {
                    if out.plot_area.is_some() {
                        self.dup(&child);
                    } else {
                        out.plot_area = Some(Box::new(self.cs_style_entry(&child)?));
                    }
                }
                "plotArea3D" if child.in_namespace(NS_CS) => {
                    if out.plot_area3_d.is_some() {
                        self.dup(&child);
                    } else {
                        out.plot_area3_d = Some(Box::new(self.cs_style_entry(&child)?));
                    }
                }
                "seriesAxis" if child.in_namespace(NS_CS) => {
                    if out.series_axis.is_some() {
                        self.dup(&child);
                    } else {
                        out.series_axis = Some(Box::new(self.cs_style_entry(&child)?));
                    }
                }
                "seriesLine" if child.in_namespace(NS_CS) => {
                    if out.series_line.is_some() {
                        self.dup(&child);
                    } else {
                        out.series_line = Some(Box::new(self.cs_style_entry(&child)?));
                    }
                }
                "title" if child.in_namespace(NS_CS) => {
                    if out.title.is_some() {
                        self.dup(&child);
                    } else {
                        out.title = Some(Box::new(self.cs_style_entry(&child)?));
                    }
                }
                "trendline" if child.in_namespace(NS_CS) => {
                    if out.trendline.is_some() {
                        self.dup(&child);
                    } else {
                        out.trendline = Some(Box::new(self.cs_style_entry(&child)?));
                    }
                }
                "trendlineLabel" if child.in_namespace(NS_CS) => {
                    if out.trendline_label.is_some() {
                        self.dup(&child);
                    } else {
                        out.trendline_label = Some(Box::new(self.cs_style_entry(&child)?));
                    }
                }
                "upBar" if child.in_namespace(NS_CS) => {
                    if out.up_bar.is_some() {
                        self.dup(&child);
                    } else {
                        out.up_bar = Some(Box::new(self.cs_style_entry(&child)?));
                    }
                }
                "valueAxis" if child.in_namespace(NS_CS) => {
                    if out.value_axis.is_some() {
                        self.dup(&child);
                    } else {
                        out.value_axis = Some(Box::new(self.cs_style_entry(&child)?));
                    }
                }
                "wall" if child.in_namespace(NS_CS) => {
                    if out.wall.is_some() {
                        self.dup(&child);
                    } else {
                        out.wall = Some(Box::new(self.cs_style_entry(&child)?));
                    }
                }
                "extLst" if child.in_namespace(NS_CS) => {
                    if out.ext_lst.is_some() {
                        self.dup(&child);
                    } else {
                        out.ext_lst = Some(self.retain(&child));
                    }
                }
                _ => self.other(&child),
            }
        }
        if out.axis_title.is_none() {
            self.r.note(K::MissingRequired, el, Some("axisTitle"));
        }
        if out.category_axis.is_none() {
            self.r.note(K::MissingRequired, el, Some("categoryAxis"));
        }
        if out.chart_area.is_none() {
            self.r.note(K::MissingRequired, el, Some("chartArea"));
        }
        if out.data_label.is_none() {
            self.r.note(K::MissingRequired, el, Some("dataLabel"));
        }
        if out.data_point.is_none() {
            self.r.note(K::MissingRequired, el, Some("dataPoint"));
        }
        if out.data_point3_d.is_none() {
            self.r.note(K::MissingRequired, el, Some("dataPoint3D"));
        }
        if out.data_point_line.is_none() {
            self.r.note(K::MissingRequired, el, Some("dataPointLine"));
        }
        if out.data_point_marker.is_none() {
            self.r.note(K::MissingRequired, el, Some("dataPointMarker"));
        }
        if out.data_point_wireframe.is_none() {
            self.r.note(K::MissingRequired, el, Some("dataPointWireframe"));
        }
        if out.data_table.is_none() {
            self.r.note(K::MissingRequired, el, Some("dataTable"));
        }
        if out.down_bar.is_none() {
            self.r.note(K::MissingRequired, el, Some("downBar"));
        }
        if out.drop_line.is_none() {
            self.r.note(K::MissingRequired, el, Some("dropLine"));
        }
        if out.error_bar.is_none() {
            self.r.note(K::MissingRequired, el, Some("errorBar"));
        }
        if out.floor.is_none() {
            self.r.note(K::MissingRequired, el, Some("floor"));
        }
        if out.gridline_major.is_none() {
            self.r.note(K::MissingRequired, el, Some("gridlineMajor"));
        }
        if out.gridline_minor.is_none() {
            self.r.note(K::MissingRequired, el, Some("gridlineMinor"));
        }
        if out.hi_lo_line.is_none() {
            self.r.note(K::MissingRequired, el, Some("hiLoLine"));
        }
        if out.leader_line.is_none() {
            self.r.note(K::MissingRequired, el, Some("leaderLine"));
        }
        if out.legend.is_none() {
            self.r.note(K::MissingRequired, el, Some("legend"));
        }
        if out.plot_area.is_none() {
            self.r.note(K::MissingRequired, el, Some("plotArea"));
        }
        if out.plot_area3_d.is_none() {
            self.r.note(K::MissingRequired, el, Some("plotArea3D"));
        }
        if out.series_axis.is_none() {
            self.r.note(K::MissingRequired, el, Some("seriesAxis"));
        }
        if out.series_line.is_none() {
            self.r.note(K::MissingRequired, el, Some("seriesLine"));
        }
        if out.title.is_none() {
            self.r.note(K::MissingRequired, el, Some("title"));
        }
        if out.trendline.is_none() {
            self.r.note(K::MissingRequired, el, Some("trendline"));
        }
        if out.trendline_label.is_none() {
            self.r.note(K::MissingRequired, el, Some("trendlineLabel"));
        }
        if out.up_bar.is_none() {
            self.r.note(K::MissingRequired, el, Some("upBar"));
        }
        if out.value_axis.is_none() {
            self.r.note(K::MissingRequired, el, Some("valueAxis"));
        }
        if out.wall.is_none() {
            self.r.note(K::MissingRequired, el, Some("wall"));
        }
        Ok(out)
    }

}
