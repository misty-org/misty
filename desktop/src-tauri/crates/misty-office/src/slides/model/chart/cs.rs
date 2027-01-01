// Generated once from ms-odrawxml-15.xsd by a tool that is not in this repository. Edit by hand, with care.
//! Plain typed values for this namespace's types.

#[allow(unused_imports)]
use super::{AxisId, ExtItem, Open, OpenList, Retained};
#[allow(unused_imports)]
use crate::slides::model::color::Color;
#[allow(unused_imports)]
use crate::slides::model::drawing::ShapeProperties;
#[allow(unused_imports)]
use crate::slides::model::properties::{Float64, token_enum};
#[allow(unused_imports)]
use crate::slides::model::text::TextBody;

token_enum!(
    ColorStyleMethodEnumValue {
        Cycle = "cycle",
        WithinLinear = "withinLinear",
        AcrossLinear = "acrossLinear",
        WithinLinearReversed = "withinLinearReversed",
        AcrossLinearReversed = "acrossLinearReversed",
    }
);

token_enum!(
    StyleReferenceModifierEnumValue {
        IgnoreCSTransforms = "ignoreCSTransforms",
    }
);

token_enum!(
    StyleColorEnumValue {
        Auto = "auto",
    }
);

token_enum!(
    StyleEntryModifierEnumValue {
        AllowNoFillOverride = "allowNoFillOverride",
        AllowNoLineOverride = "allowNoLineOverride",
    }
);

token_enum!(
    MarkerStyleValue {
        Circle = "circle",
        Dash = "dash",
        Diamond = "diamond",
        Dot = "dot",
        Plus = "plus",
        Square = "square",
        Star = "star",
        Triangle = "triangle",
        X = "x",
    }
);

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ColorStyleVariation {
    pub transforms: Vec<Retained>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ColorStyle {
    pub meth: Option<Open<ColorStyleMethodEnumValue>>,
    pub id: Option<u32>,
    pub colors: Vec<Color>,
    pub variation: Vec<ColorStyleVariation>,
    pub ext_lst: Option<Retained>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StyleColor {
    pub val: Option<Open<StyleColorEnumValue>>,
    pub transforms: Vec<Retained>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StyleReference {
    pub idx: Option<String>,
    pub mods: Option<OpenList<StyleReferenceModifierEnumValue>>,
    pub color: Option<Color>,
    pub style_clr: Option<Box<StyleColor>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FontReference {
    pub idx: Option<String>,
    pub mods: Option<OpenList<StyleReferenceModifierEnumValue>>,
    pub color: Option<Color>,
    pub style_clr: Option<Box<StyleColor>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MarkerLayout {
    pub symbol: Option<MarkerStyleValue>,
    pub size: Option<u8>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StyleEntry {
    pub mods: Option<OpenList<StyleEntryModifierEnumValue>>,
    pub ln_ref: Option<Box<StyleReference>>,
    pub line_width_scale: Option<Float64>,
    pub fill_ref: Option<Box<StyleReference>>,
    pub effect_ref: Option<Box<StyleReference>>,
    pub font_ref: Option<Box<FontReference>>,
    pub sp_pr: Option<Box<ShapeProperties>>,
    pub def_r_pr: Option<Retained>,
    pub body_pr: Option<Retained>,
    pub ext_lst: Option<Retained>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChartStyle {
    pub id: Option<u32>,
    pub axis_title: Option<Box<StyleEntry>>,
    pub category_axis: Option<Box<StyleEntry>>,
    pub chart_area: Option<Box<StyleEntry>>,
    pub data_label: Option<Box<StyleEntry>>,
    pub data_label_callout: Option<Box<StyleEntry>>,
    pub data_point: Option<Box<StyleEntry>>,
    pub data_point3_d: Option<Box<StyleEntry>>,
    pub data_point_line: Option<Box<StyleEntry>>,
    pub data_point_marker: Option<Box<StyleEntry>>,
    pub data_point_marker_layout: Option<Box<MarkerLayout>>,
    pub data_point_wireframe: Option<Box<StyleEntry>>,
    pub data_table: Option<Box<StyleEntry>>,
    pub down_bar: Option<Box<StyleEntry>>,
    pub drop_line: Option<Box<StyleEntry>>,
    pub error_bar: Option<Box<StyleEntry>>,
    pub floor: Option<Box<StyleEntry>>,
    pub gridline_major: Option<Box<StyleEntry>>,
    pub gridline_minor: Option<Box<StyleEntry>>,
    pub hi_lo_line: Option<Box<StyleEntry>>,
    pub leader_line: Option<Box<StyleEntry>>,
    pub legend: Option<Box<StyleEntry>>,
    pub plot_area: Option<Box<StyleEntry>>,
    pub plot_area3_d: Option<Box<StyleEntry>>,
    pub series_axis: Option<Box<StyleEntry>>,
    pub series_line: Option<Box<StyleEntry>>,
    pub title: Option<Box<StyleEntry>>,
    pub trendline: Option<Box<StyleEntry>>,
    pub trendline_label: Option<Box<StyleEntry>>,
    pub up_bar: Option<Box<StyleEntry>>,
    pub value_axis: Option<Box<StyleEntry>>,
    pub wall: Option<Box<StyleEntry>>,
    pub ext_lst: Option<Retained>,
}

