// Generated once from ms-odrawxml-15.xsd by a tool that is not in this repository. Edit by hand, with care.
//! Plain typed values for this namespace's types.

#[allow(unused_imports)] // Each namespace uses its own few of these.
use super::{AxisId, ExtItem, Open, OpenList, Retained};
#[allow(unused_imports)]
use crate::color::Color;
#[allow(unused_imports)]
use crate::drawing::ShapeProperties;
#[allow(unused_imports)]
use crate::properties::{Float64, token_enum};
#[allow(unused_imports)]
use crate::text::TextBody;

token_enum!(
    /// `cs:ST_ColorStyleMethodEnum`.
    ColorStyleMethodEnumValue {
        Cycle = "cycle",
        WithinLinear = "withinLinear",
        AcrossLinear = "acrossLinear",
        WithinLinearReversed = "withinLinearReversed",
        AcrossLinearReversed = "acrossLinearReversed",
    }
);

token_enum!(
    /// `cs:ST_StyleReferenceModifierEnum`.
    StyleReferenceModifierEnumValue {
        IgnoreCSTransforms = "ignoreCSTransforms",
    }
);

token_enum!(
    /// `cs:ST_StyleColorEnum`.
    StyleColorEnumValue {
        Auto = "auto",
    }
);

token_enum!(
    /// `cs:ST_StyleEntryModifierEnum`.
    StyleEntryModifierEnumValue {
        AllowNoFillOverride = "allowNoFillOverride",
        AllowNoLineOverride = "allowNoLineOverride",
    }
);

token_enum!(
    /// `cs:` chart style marker styles.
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

/// `cs:CT_ColorStyleVariation`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ColorStyleVariation {
    /// a colour transform, `a:EG_ColorTransform`, kept in the tree.
    pub transforms: Vec<Retained>,
}

/// `cs:CT_ColorStyle`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ColorStyle {
    /// `meth`.
    pub meth: Option<Open<ColorStyleMethodEnumValue>>,
    /// `id`.
    pub id: Option<u32>,
    /// a colour, `a:EG_ColorChoice`.
    pub colors: Vec<Color>,
    /// `variation`.
    pub variation: Vec<ColorStyleVariation>,
    /// `extLst`.
    pub ext_lst: Option<Retained>,
}

/// `cs:CT_StyleColor`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StyleColor {
    /// `val`.
    pub val: Option<Open<StyleColorEnumValue>>,
    /// a colour transform, `a:EG_ColorTransform`, kept in the tree.
    pub transforms: Vec<Retained>,
}

/// `cs:CT_StyleReference`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StyleReference {
    /// `idx`.
    pub idx: Option<String>,
    /// `mods`.
    pub mods: Option<OpenList<StyleReferenceModifierEnumValue>>,
    /// a colour, `a:EG_ColorChoice`.
    pub color: Option<Color>,
    /// `styleClr`.
    pub style_clr: Option<Box<StyleColor>>,
}

/// `cs:CT_FontReference`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FontReference {
    /// `idx`.
    pub idx: Option<String>,
    /// `mods`.
    pub mods: Option<OpenList<StyleReferenceModifierEnumValue>>,
    /// a colour, `a:EG_ColorChoice`.
    pub color: Option<Color>,
    /// `styleClr`.
    pub style_clr: Option<Box<StyleColor>>,
}

/// `cs:CT_MarkerLayout`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MarkerLayout {
    /// `symbol`.
    pub symbol: Option<MarkerStyleValue>,
    /// `size`.
    pub size: Option<u8>,
}

/// `cs:CT_StyleEntry`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StyleEntry {
    /// `mods`.
    pub mods: Option<OpenList<StyleEntryModifierEnumValue>>,
    /// `lnRef`.
    pub ln_ref: Option<Box<StyleReference>>,
    /// `lineWidthScale`.
    pub line_width_scale: Option<Float64>,
    /// `fillRef`.
    pub fill_ref: Option<Box<StyleReference>>,
    /// `effectRef`.
    pub effect_ref: Option<Box<StyleReference>>,
    /// `fontRef`.
    pub font_ref: Option<Box<FontReference>>,
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
    /// `defRPr`.
    pub def_r_pr: Option<Retained>,
    /// `bodyPr`.
    pub body_pr: Option<Retained>,
    /// `extLst`.
    pub ext_lst: Option<Retained>,
}

/// `cs:CT_ChartStyle`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChartStyle {
    /// `id`.
    pub id: Option<u32>,
    /// `axisTitle`.
    pub axis_title: Option<Box<StyleEntry>>,
    /// `categoryAxis`.
    pub category_axis: Option<Box<StyleEntry>>,
    /// `chartArea`.
    pub chart_area: Option<Box<StyleEntry>>,
    /// `dataLabel`.
    pub data_label: Option<Box<StyleEntry>>,
    /// `dataLabelCallout`.
    pub data_label_callout: Option<Box<StyleEntry>>,
    /// `dataPoint`.
    pub data_point: Option<Box<StyleEntry>>,
    /// `dataPoint3D`.
    pub data_point3_d: Option<Box<StyleEntry>>,
    /// `dataPointLine`.
    pub data_point_line: Option<Box<StyleEntry>>,
    /// `dataPointMarker`.
    pub data_point_marker: Option<Box<StyleEntry>>,
    /// `dataPointMarkerLayout`.
    pub data_point_marker_layout: Option<Box<MarkerLayout>>,
    /// `dataPointWireframe`.
    pub data_point_wireframe: Option<Box<StyleEntry>>,
    /// `dataTable`.
    pub data_table: Option<Box<StyleEntry>>,
    /// `downBar`.
    pub down_bar: Option<Box<StyleEntry>>,
    /// `dropLine`.
    pub drop_line: Option<Box<StyleEntry>>,
    /// `errorBar`.
    pub error_bar: Option<Box<StyleEntry>>,
    /// `floor`.
    pub floor: Option<Box<StyleEntry>>,
    /// `gridlineMajor`.
    pub gridline_major: Option<Box<StyleEntry>>,
    /// `gridlineMinor`.
    pub gridline_minor: Option<Box<StyleEntry>>,
    /// `hiLoLine`.
    pub hi_lo_line: Option<Box<StyleEntry>>,
    /// `leaderLine`.
    pub leader_line: Option<Box<StyleEntry>>,
    /// `legend`.
    pub legend: Option<Box<StyleEntry>>,
    /// `plotArea`.
    pub plot_area: Option<Box<StyleEntry>>,
    /// `plotArea3D`.
    pub plot_area3_d: Option<Box<StyleEntry>>,
    /// `seriesAxis`.
    pub series_axis: Option<Box<StyleEntry>>,
    /// `seriesLine`.
    pub series_line: Option<Box<StyleEntry>>,
    /// `title`.
    pub title: Option<Box<StyleEntry>>,
    /// `trendline`.
    pub trendline: Option<Box<StyleEntry>>,
    /// `trendlineLabel`.
    pub trendline_label: Option<Box<StyleEntry>>,
    /// `upBar`.
    pub up_bar: Option<Box<StyleEntry>>,
    /// `valueAxis`.
    pub value_axis: Option<Box<StyleEntry>>,
    /// `wall`.
    pub wall: Option<Box<StyleEntry>>,
    /// `extLst`.
    pub ext_lst: Option<Retained>,
}

