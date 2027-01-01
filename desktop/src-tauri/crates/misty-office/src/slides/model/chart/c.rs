// Generated once from dml-chart.xsd by a tool that is not in this repository. Edit by hand, with care.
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
    LayoutTargetValue {
        Inner = "inner",
        Outer = "outer",
    }
);

token_enum!(
    LayoutModeValue {
        Edge = "edge",
        Factor = "factor",
    }
);

token_enum!(
    SizeRepresentsValue {
        Area = "area",
        W = "w",
    }
);

token_enum!(
    SplitTypeValue {
        Auto = "auto",
        Cust = "cust",
        Percent = "percent",
        Pos = "pos",
        Val = "val",
    }
);

token_enum!(
    LblAlgnValue {
        Ctr = "ctr",
        L = "l",
        R = "r",
    }
);

token_enum!(
    DLblPosValue {
        BestFit = "bestFit",
        B = "b",
        Ctr = "ctr",
        InBase = "inBase",
        InEnd = "inEnd",
        L = "l",
        OutEnd = "outEnd",
        R = "r",
        T = "t",
    }
);

token_enum!(
    MarkerStyleValue {
        Circle = "circle",
        Dash = "dash",
        Diamond = "diamond",
        Dot = "dot",
        None = "none",
        Picture = "picture",
        Plus = "plus",
        Square = "square",
        Star = "star",
        Triangle = "triangle",
        X = "x",
        Auto = "auto",
    }
);

token_enum!(
    TrendlineTypeValue {
        Exp = "exp",
        Linear = "linear",
        Log = "log",
        MovingAvg = "movingAvg",
        Poly = "poly",
        Power = "power",
    }
);

token_enum!(
    ErrDirValue {
        X = "x",
        Y = "y",
    }
);

token_enum!(
    ErrBarTypeValue {
        Both = "both",
        Minus = "minus",
        Plus = "plus",
    }
);

token_enum!(
    ErrValTypeValue {
        Cust = "cust",
        FixedVal = "fixedVal",
        Percentage = "percentage",
        StdDev = "stdDev",
        StdErr = "stdErr",
    }
);

token_enum!(
    GroupingValue {
        PercentStacked = "percentStacked",
        Standard = "standard",
        Stacked = "stacked",
    }
);

token_enum!(
    ScatterStyleValue {
        None = "none",
        Line = "line",
        LineMarker = "lineMarker",
        Marker = "marker",
        Smooth = "smooth",
        SmoothMarker = "smoothMarker",
    }
);

token_enum!(
    RadarStyleValue {
        Standard = "standard",
        Marker = "marker",
        Filled = "filled",
    }
);

token_enum!(
    BarGroupingValue {
        PercentStacked = "percentStacked",
        Clustered = "clustered",
        Standard = "standard",
        Stacked = "stacked",
    }
);

token_enum!(
    BarDirValue {
        Bar = "bar",
        Col = "col",
    }
);

token_enum!(
    ShapeValue {
        Cone = "cone",
        ConeToMax = "coneToMax",
        Box = "box",
        Cylinder = "cylinder",
        Pyramid = "pyramid",
        PyramidToMax = "pyramidToMax",
    }
);

token_enum!(
    OfPieTypeValue {
        Pie = "pie",
        Bar = "bar",
    }
);

token_enum!(
    AxPosValue {
        B = "b",
        L = "l",
        R = "r",
        T = "t",
    }
);

token_enum!(
    CrossesValue {
        AutoZero = "autoZero",
        Max = "max",
        Min = "min",
    }
);

token_enum!(
    CrossBetweenValue {
        Between = "between",
        MidCat = "midCat",
    }
);

token_enum!(
    TickMarkValue {
        Cross = "cross",
        In = "in",
        None = "none",
        Out = "out",
    }
);

token_enum!(
    TickLblPosValue {
        High = "high",
        Low = "low",
        NextTo = "nextTo",
        None = "none",
    }
);

token_enum!(
    TimeUnitValue {
        Days = "days",
        Months = "months",
        Years = "years",
    }
);

token_enum!(
    BuiltInUnitValue {
        Hundreds = "hundreds",
        Thousands = "thousands",
        TenThousands = "tenThousands",
        HundredThousands = "hundredThousands",
        Millions = "millions",
        TenMillions = "tenMillions",
        HundredMillions = "hundredMillions",
        Billions = "billions",
        Trillions = "trillions",
    }
);

token_enum!(
    PictureFormatValue {
        Stretch = "stretch",
        Stack = "stack",
        StackScale = "stackScale",
    }
);

token_enum!(
    OrientationValue {
        MaxMin = "maxMin",
        MinMax = "minMax",
    }
);

token_enum!(
    LegendPosValue {
        B = "b",
        Tr = "tr",
        L = "l",
        R = "r",
        T = "t",
    }
);

token_enum!(
    DispBlanksAsValue {
        Span = "span",
        Gap = "gap",
        Zero = "zero",
    }
);

token_enum!(
    PageSetupOrientationValue {
        Default = "default",
        Portrait = "portrait",
        Landscape = "landscape",
    }
);

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Boolean {
    pub val: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Double {
    pub val: Option<Float64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UnsignedInt {
    pub val: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RelId {
    pub id: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Extension {
    pub uri: Option<String>,
    pub items: Vec<ExtItem>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExtensionList {
    pub ext: Vec<Extension>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NumVal {
    pub idx: Option<u32>,
    pub format_code: Option<String>,
    pub v: Option<String>,
    pub formatcode2: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NumData {
    pub format_code: Option<String>,
    pub pt_count: Option<Box<UnsignedInt>>,
    pub pt: Vec<NumVal>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NumRef {
    pub f: Option<String>,
    pub num_cache: Option<Box<NumData>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NumDataSource {
    pub num_ref: Option<Box<NumRef>>,
    pub num_lit: Option<Box<NumData>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StrVal {
    pub idx: Option<u32>,
    pub v: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StrData {
    pub pt_count: Option<Box<UnsignedInt>>,
    pub pt: Vec<StrVal>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StrRef {
    pub f: Option<String>,
    pub str_cache: Option<Box<StrData>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tx {
    pub str_ref: Option<Box<StrRef>>,
    pub rich: Option<Box<TextBody>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextLanguageID {
    pub val: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Lvl {
    pub pt: Vec<StrVal>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MultiLvlStrData {
    pub pt_count: Option<Box<UnsignedInt>>,
    pub lvl: Vec<Lvl>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MultiLvlStrRef {
    pub f: Option<String>,
    pub multi_lvl_str_cache: Option<Box<MultiLvlStrData>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AxDataSource {
    pub multi_lvl_str_ref: Option<Box<MultiLvlStrRef>>,
    pub num_ref: Option<Box<NumRef>>,
    pub num_lit: Option<Box<NumData>>,
    pub str_ref: Option<Box<StrRef>>,
    pub str_lit: Option<Box<StrData>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SerTx {
    pub str_ref: Option<Box<StrRef>>,
    pub v: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LayoutTarget {
    pub val: Option<LayoutTargetValue>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LayoutMode {
    pub val: Option<LayoutModeValue>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ManualLayout {
    pub layout_target: Option<Box<LayoutTarget>>,
    pub x_mode: Option<Box<LayoutMode>>,
    pub y_mode: Option<Box<LayoutMode>>,
    pub w_mode: Option<Box<LayoutMode>>,
    pub h_mode: Option<Box<LayoutMode>>,
    pub x: Option<Box<Double>>,
    pub y: Option<Box<Double>>,
    pub w: Option<Box<Double>>,
    pub h: Option<Box<Double>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Layout {
    pub manual_layout: Option<Box<ManualLayout>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Title {
    pub tx: Option<Box<Tx>>,
    pub layout: Option<Box<Layout>>,
    pub overlay: Option<Box<Boolean>>,
    pub sp_pr: Option<Box<ShapeProperties>>,
    pub tx_pr: Option<Box<TextBody>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RotX {
    pub val: Option<i8>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HPercent {
    pub val: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RotY {
    pub val: Option<u16>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DepthPercent {
    pub val: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Perspective {
    pub val: Option<u8>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct View3D {
    pub rot_x: Option<Box<RotX>>,
    pub h_percent: Option<Box<HPercent>>,
    pub rot_y: Option<Box<RotY>>,
    pub depth_percent: Option<Box<DepthPercent>>,
    pub r_ang_ax: Option<Box<Boolean>>,
    pub perspective: Option<Box<Perspective>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Surface {
    pub thickness: Option<Box<Thickness>>,
    pub sp_pr: Option<Box<ShapeProperties>>,
    pub picture_options: Option<Box<PictureOptions>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Thickness {
    pub val: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DTable {
    pub show_horz_border: Option<Box<Boolean>>,
    pub show_vert_border: Option<Box<Boolean>>,
    pub show_outline: Option<Box<Boolean>>,
    pub show_keys: Option<Box<Boolean>>,
    pub sp_pr: Option<Box<ShapeProperties>>,
    pub tx_pr: Option<Box<TextBody>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GapAmount {
    pub val: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Overlap {
    pub val: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BubbleScale {
    pub val: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SizeRepresents {
    pub val: Option<SizeRepresentsValue>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FirstSliceAng {
    pub val: Option<u16>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HoleSize {
    pub val: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SplitType {
    pub val: Option<SplitTypeValue>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CustSplit {
    pub second_pie_pt: Vec<UnsignedInt>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SecondPieSize {
    pub val: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NumFmt {
    pub format_code: Option<String>,
    pub source_linked: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LblAlgn {
    pub val: Option<LblAlgnValue>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DLblPos {
    pub val: Option<DLblPosValue>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DLbl {
    pub idx: Option<Box<UnsignedInt>>,
    pub delete: Option<Box<Boolean>>,
    pub layout: Option<Box<Layout>>,
    pub tx: Option<Box<Tx>>,
    pub num_fmt: Option<Box<NumFmt>>,
    pub sp_pr: Option<Box<ShapeProperties>>,
    pub tx_pr: Option<Box<TextBody>>,
    pub d_lbl_pos: Option<Box<DLblPos>>,
    pub show_legend_key: Option<Box<Boolean>>,
    pub show_val: Option<Box<Boolean>>,
    pub show_cat_name: Option<Box<Boolean>>,
    pub show_ser_name: Option<Box<Boolean>>,
    pub show_percent: Option<Box<Boolean>>,
    pub show_bubble_size: Option<Box<Boolean>>,
    pub separator: Option<String>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DLbls {
    pub d_lbl: Vec<DLbl>,
    pub delete: Option<Box<Boolean>>,
    pub num_fmt: Option<Box<NumFmt>>,
    pub sp_pr: Option<Box<ShapeProperties>>,
    pub tx_pr: Option<Box<TextBody>>,
    pub d_lbl_pos: Option<Box<DLblPos>>,
    pub show_legend_key: Option<Box<Boolean>>,
    pub show_val: Option<Box<Boolean>>,
    pub show_cat_name: Option<Box<Boolean>>,
    pub show_ser_name: Option<Box<Boolean>>,
    pub show_percent: Option<Box<Boolean>>,
    pub show_bubble_size: Option<Box<Boolean>>,
    pub separator: Option<String>,
    pub show_leader_lines: Option<Box<Boolean>>,
    pub leader_lines: Option<Box<ChartLines>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MarkerStyle {
    pub val: Option<MarkerStyleValue>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MarkerSize {
    pub val: Option<u8>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Marker {
    pub symbol: Option<Box<MarkerStyle>>,
    pub size: Option<Box<MarkerSize>>,
    pub sp_pr: Option<Box<ShapeProperties>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DPt {
    pub idx: Option<Box<UnsignedInt>>,
    pub invert_if_negative: Option<Box<Boolean>>,
    pub marker: Option<Box<Marker>>,
    pub bubble3_d: Option<Box<Boolean>>,
    pub explosion: Option<Box<UnsignedInt>>,
    pub sp_pr: Option<Box<ShapeProperties>>,
    pub picture_options: Option<Box<PictureOptions>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrendlineType {
    pub val: Option<TrendlineTypeValue>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Order {
    pub val: Option<u8>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Period {
    pub val: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrendlineLbl {
    pub layout: Option<Box<Layout>>,
    pub tx: Option<Box<Tx>>,
    pub num_fmt: Option<Box<NumFmt>>,
    pub sp_pr: Option<Box<ShapeProperties>>,
    pub tx_pr: Option<Box<TextBody>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Trendline {
    pub name: Option<String>,
    pub sp_pr: Option<Box<ShapeProperties>>,
    pub trendline_type: Option<Box<TrendlineType>>,
    pub order: Option<Box<Order>>,
    pub period: Option<Box<Period>>,
    pub forward: Option<Box<Double>>,
    pub backward: Option<Box<Double>>,
    pub intercept: Option<Box<Double>>,
    pub disp_r_sqr: Option<Box<Boolean>>,
    pub disp_eq: Option<Box<Boolean>>,
    pub trendline_lbl: Option<Box<TrendlineLbl>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ErrDir {
    pub val: Option<ErrDirValue>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ErrBarType {
    pub val: Option<ErrBarTypeValue>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ErrValType {
    pub val: Option<ErrValTypeValue>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ErrBars {
    pub err_dir: Option<Box<ErrDir>>,
    pub err_bar_type: Option<Box<ErrBarType>>,
    pub err_val_type: Option<Box<ErrValType>>,
    pub no_end_cap: Option<Box<Boolean>>,
    pub plus: Option<Box<NumDataSource>>,
    pub minus: Option<Box<NumDataSource>>,
    pub val: Option<Box<Double>>,
    pub sp_pr: Option<Box<ShapeProperties>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UpDownBar {
    pub sp_pr: Option<Box<ShapeProperties>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UpDownBars {
    pub gap_width: Option<Box<GapAmount>>,
    pub up_bars: Option<Box<UpDownBar>>,
    pub down_bars: Option<Box<UpDownBar>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LineSer {
    pub idx: Option<Box<UnsignedInt>>,
    pub order: Option<Box<UnsignedInt>>,
    pub tx: Option<Box<SerTx>>,
    pub sp_pr: Option<Box<ShapeProperties>>,
    pub marker: Option<Box<Marker>>,
    pub d_pt: Vec<DPt>,
    pub d_lbls: Option<Box<DLbls>>,
    pub trendline: Vec<Trendline>,
    pub err_bars: Option<Box<ErrBars>>,
    pub cat: Option<Box<AxDataSource>>,
    pub val: Option<Box<NumDataSource>>,
    pub smooth: Option<Box<Boolean>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScatterSer {
    pub idx: Option<Box<UnsignedInt>>,
    pub order: Option<Box<UnsignedInt>>,
    pub tx: Option<Box<SerTx>>,
    pub sp_pr: Option<Box<ShapeProperties>>,
    pub marker: Option<Box<Marker>>,
    pub d_pt: Vec<DPt>,
    pub d_lbls: Option<Box<DLbls>>,
    pub trendline: Vec<Trendline>,
    pub err_bars: Vec<ErrBars>,
    pub x_val: Option<Box<AxDataSource>>,
    pub y_val: Option<Box<NumDataSource>>,
    pub smooth: Option<Box<Boolean>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RadarSer {
    pub idx: Option<Box<UnsignedInt>>,
    pub order: Option<Box<UnsignedInt>>,
    pub tx: Option<Box<SerTx>>,
    pub sp_pr: Option<Box<ShapeProperties>>,
    pub marker: Option<Box<Marker>>,
    pub d_pt: Vec<DPt>,
    pub d_lbls: Option<Box<DLbls>>,
    pub cat: Option<Box<AxDataSource>>,
    pub val: Option<Box<NumDataSource>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BarSer {
    pub idx: Option<Box<UnsignedInt>>,
    pub order: Option<Box<UnsignedInt>>,
    pub tx: Option<Box<SerTx>>,
    pub sp_pr: Option<Box<ShapeProperties>>,
    pub invert_if_negative: Option<Box<Boolean>>,
    pub picture_options: Option<Box<PictureOptions>>,
    pub d_pt: Vec<DPt>,
    pub d_lbls: Option<Box<DLbls>>,
    pub trendline: Vec<Trendline>,
    pub err_bars: Option<Box<ErrBars>>,
    pub cat: Option<Box<AxDataSource>>,
    pub val: Option<Box<NumDataSource>>,
    pub shape: Option<Box<Shape>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AreaSer {
    pub idx: Option<Box<UnsignedInt>>,
    pub order: Option<Box<UnsignedInt>>,
    pub tx: Option<Box<SerTx>>,
    pub sp_pr: Option<Box<ShapeProperties>>,
    pub picture_options: Option<Box<PictureOptions>>,
    pub d_pt: Vec<DPt>,
    pub d_lbls: Option<Box<DLbls>>,
    pub trendline: Vec<Trendline>,
    pub err_bars: Vec<ErrBars>,
    pub cat: Option<Box<AxDataSource>>,
    pub val: Option<Box<NumDataSource>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PieSer {
    pub idx: Option<Box<UnsignedInt>>,
    pub order: Option<Box<UnsignedInt>>,
    pub tx: Option<Box<SerTx>>,
    pub sp_pr: Option<Box<ShapeProperties>>,
    pub explosion: Option<Box<UnsignedInt>>,
    pub d_pt: Vec<DPt>,
    pub d_lbls: Option<Box<DLbls>>,
    pub cat: Option<Box<AxDataSource>>,
    pub val: Option<Box<NumDataSource>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BubbleSer {
    pub idx: Option<Box<UnsignedInt>>,
    pub order: Option<Box<UnsignedInt>>,
    pub tx: Option<Box<SerTx>>,
    pub sp_pr: Option<Box<ShapeProperties>>,
    pub invert_if_negative: Option<Box<Boolean>>,
    pub d_pt: Vec<DPt>,
    pub d_lbls: Option<Box<DLbls>>,
    pub trendline: Vec<Trendline>,
    pub err_bars: Vec<ErrBars>,
    pub x_val: Option<Box<AxDataSource>>,
    pub y_val: Option<Box<NumDataSource>>,
    pub bubble_size: Option<Box<NumDataSource>>,
    pub bubble3_d: Option<Box<Boolean>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SurfaceSer {
    pub idx: Option<Box<UnsignedInt>>,
    pub order: Option<Box<UnsignedInt>>,
    pub tx: Option<Box<SerTx>>,
    pub sp_pr: Option<Box<ShapeProperties>>,
    pub cat: Option<Box<AxDataSource>>,
    pub val: Option<Box<NumDataSource>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Grouping {
    pub val: Option<GroupingValue>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChartLines {
    pub sp_pr: Option<Box<ShapeProperties>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LineChart {
    pub grouping: Option<Box<Grouping>>,
    pub vary_colors: Option<Box<Boolean>>,
    pub ser: Vec<LineSer>,
    pub d_lbls: Option<Box<DLbls>>,
    pub drop_lines: Option<Box<ChartLines>>,
    pub hi_low_lines: Option<Box<ChartLines>>,
    pub up_down_bars: Option<Box<UpDownBars>>,
    pub marker: Option<Box<Boolean>>,
    pub smooth: Option<Box<Boolean>>,
    pub ax_id: Vec<AxisId>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Line3DChart {
    pub grouping: Option<Box<Grouping>>,
    pub vary_colors: Option<Box<Boolean>>,
    pub ser: Vec<LineSer>,
    pub d_lbls: Option<Box<DLbls>>,
    pub drop_lines: Option<Box<ChartLines>>,
    pub gap_depth: Option<Box<GapAmount>>,
    pub ax_id: Vec<AxisId>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StockChart {
    pub ser: Vec<LineSer>,
    pub d_lbls: Option<Box<DLbls>>,
    pub drop_lines: Option<Box<ChartLines>>,
    pub hi_low_lines: Option<Box<ChartLines>>,
    pub up_down_bars: Option<Box<UpDownBars>>,
    pub ax_id: Vec<AxisId>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScatterStyle {
    pub val: Option<ScatterStyleValue>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScatterChart {
    pub scatter_style: Option<Box<ScatterStyle>>,
    pub vary_colors: Option<Box<Boolean>>,
    pub ser: Vec<ScatterSer>,
    pub d_lbls: Option<Box<DLbls>>,
    pub ax_id: Vec<AxisId>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RadarStyle {
    pub val: Option<RadarStyleValue>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RadarChart {
    pub radar_style: Option<Box<RadarStyle>>,
    pub vary_colors: Option<Box<Boolean>>,
    pub ser: Vec<RadarSer>,
    pub d_lbls: Option<Box<DLbls>>,
    pub ax_id: Vec<AxisId>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BarGrouping {
    pub val: Option<BarGroupingValue>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BarDir {
    pub val: Option<BarDirValue>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Shape {
    pub val: Option<ShapeValue>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BarChart {
    pub bar_dir: Option<Box<BarDir>>,
    pub grouping: Option<Box<BarGrouping>>,
    pub vary_colors: Option<Box<Boolean>>,
    pub ser: Vec<BarSer>,
    pub d_lbls: Option<Box<DLbls>>,
    pub gap_width: Option<Box<GapAmount>>,
    pub overlap: Option<Box<Overlap>>,
    pub ser_lines: Vec<ChartLines>,
    pub ax_id: Vec<AxisId>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Bar3DChart {
    pub bar_dir: Option<Box<BarDir>>,
    pub grouping: Option<Box<BarGrouping>>,
    pub vary_colors: Option<Box<Boolean>>,
    pub ser: Vec<BarSer>,
    pub d_lbls: Option<Box<DLbls>>,
    pub gap_width: Option<Box<GapAmount>>,
    pub gap_depth: Option<Box<GapAmount>>,
    pub shape: Option<Box<Shape>>,
    pub ax_id: Vec<AxisId>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AreaChart {
    pub grouping: Option<Box<Grouping>>,
    pub vary_colors: Option<Box<Boolean>>,
    pub ser: Vec<AreaSer>,
    pub d_lbls: Option<Box<DLbls>>,
    pub drop_lines: Option<Box<ChartLines>>,
    pub ax_id: Vec<AxisId>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Area3DChart {
    pub grouping: Option<Box<Grouping>>,
    pub vary_colors: Option<Box<Boolean>>,
    pub ser: Vec<AreaSer>,
    pub d_lbls: Option<Box<DLbls>>,
    pub drop_lines: Option<Box<ChartLines>>,
    pub gap_depth: Option<Box<GapAmount>>,
    pub ax_id: Vec<AxisId>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PieChart {
    pub vary_colors: Option<Box<Boolean>>,
    pub ser: Vec<PieSer>,
    pub d_lbls: Option<Box<DLbls>>,
    pub first_slice_ang: Option<Box<FirstSliceAng>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pie3DChart {
    pub vary_colors: Option<Box<Boolean>>,
    pub ser: Vec<PieSer>,
    pub d_lbls: Option<Box<DLbls>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DoughnutChart {
    pub vary_colors: Option<Box<Boolean>>,
    pub ser: Vec<PieSer>,
    pub d_lbls: Option<Box<DLbls>>,
    pub first_slice_ang: Option<Box<FirstSliceAng>>,
    pub hole_size: Option<Box<HoleSize>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OfPieType {
    pub val: Option<OfPieTypeValue>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OfPieChart {
    pub of_pie_type: Option<Box<OfPieType>>,
    pub vary_colors: Option<Box<Boolean>>,
    pub ser: Vec<PieSer>,
    pub d_lbls: Option<Box<DLbls>>,
    pub gap_width: Option<Box<GapAmount>>,
    pub split_type: Option<Box<SplitType>>,
    pub split_pos: Option<Box<Double>>,
    pub cust_split: Option<Box<CustSplit>>,
    pub second_pie_size: Option<Box<SecondPieSize>>,
    pub ser_lines: Vec<ChartLines>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BubbleChart {
    pub vary_colors: Option<Box<Boolean>>,
    pub ser: Vec<BubbleSer>,
    pub d_lbls: Option<Box<DLbls>>,
    pub bubble3_d: Option<Box<Boolean>>,
    pub bubble_scale: Option<Box<BubbleScale>>,
    pub show_neg_bubbles: Option<Box<Boolean>>,
    pub size_represents: Option<Box<SizeRepresents>>,
    pub ax_id: Vec<AxisId>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BandFmt {
    pub idx: Option<Box<UnsignedInt>>,
    pub sp_pr: Option<Box<ShapeProperties>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BandFmts {
    pub band_fmt: Vec<BandFmt>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SurfaceChart {
    pub wireframe: Option<Box<Boolean>>,
    pub ser: Vec<SurfaceSer>,
    pub band_fmts: Option<Box<BandFmts>>,
    pub ax_id: Vec<AxisId>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Surface3DChart {
    pub wireframe: Option<Box<Boolean>>,
    pub ser: Vec<SurfaceSer>,
    pub band_fmts: Option<Box<BandFmts>>,
    pub ax_id: Vec<AxisId>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AxPos {
    pub val: Option<AxPosValue>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Crosses {
    pub val: Option<CrossesValue>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CrossBetween {
    pub val: Option<CrossBetweenValue>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TickMark {
    pub val: Option<TickMarkValue>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TickLblPos {
    pub val: Option<TickLblPosValue>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Skip {
    pub val: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TimeUnit {
    pub val: Option<TimeUnitValue>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AxisUnit {
    pub val: Option<Float64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BuiltInUnit {
    pub val: Option<BuiltInUnitValue>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PictureFormat {
    pub val: Option<PictureFormatValue>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PictureStackUnit {
    pub val: Option<Float64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PictureOptions {
    pub apply_to_front: Option<Box<Boolean>>,
    pub apply_to_sides: Option<Box<Boolean>>,
    pub apply_to_end: Option<Box<Boolean>>,
    pub picture_format: Option<Box<PictureFormat>>,
    pub picture_stack_unit: Option<Box<PictureStackUnit>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DispUnitsLbl {
    pub layout: Option<Box<Layout>>,
    pub tx: Option<Box<Tx>>,
    pub sp_pr: Option<Box<ShapeProperties>>,
    pub tx_pr: Option<Box<TextBody>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DispUnits {
    pub cust_unit: Option<Box<Double>>,
    pub built_in_unit: Option<Box<BuiltInUnit>>,
    pub disp_units_lbl: Option<Box<DispUnitsLbl>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Orientation {
    pub val: Option<OrientationValue>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LogBase {
    pub val: Option<Float64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Scaling {
    pub log_base: Option<Box<LogBase>>,
    pub orientation: Option<Box<Orientation>>,
    pub max: Option<Box<Double>>,
    pub min: Option<Box<Double>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LblOffset {
    pub val: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CatAx {
    pub ax_id: Option<AxisId>,
    pub scaling: Option<Box<Scaling>>,
    pub delete: Option<Box<Boolean>>,
    pub ax_pos: Option<Box<AxPos>>,
    pub major_gridlines: Option<Box<ChartLines>>,
    pub minor_gridlines: Option<Box<ChartLines>>,
    pub title: Option<Box<Title>>,
    pub num_fmt: Option<Box<NumFmt>>,
    pub major_tick_mark: Option<Box<TickMark>>,
    pub minor_tick_mark: Option<Box<TickMark>>,
    pub tick_lbl_pos: Option<Box<TickLblPos>>,
    pub sp_pr: Option<Box<ShapeProperties>>,
    pub tx_pr: Option<Box<TextBody>>,
    pub cross_ax: Option<AxisId>,
    pub crosses: Option<Box<Crosses>>,
    pub crosses_at: Option<Box<Double>>,
    pub auto: Option<Box<Boolean>>,
    pub lbl_algn: Option<Box<LblAlgn>>,
    pub lbl_offset: Option<Box<LblOffset>>,
    pub tick_lbl_skip: Option<Box<Skip>>,
    pub tick_mark_skip: Option<Box<Skip>>,
    pub no_multi_lvl_lbl: Option<Box<Boolean>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DateAx {
    pub ax_id: Option<AxisId>,
    pub scaling: Option<Box<Scaling>>,
    pub delete: Option<Box<Boolean>>,
    pub ax_pos: Option<Box<AxPos>>,
    pub major_gridlines: Option<Box<ChartLines>>,
    pub minor_gridlines: Option<Box<ChartLines>>,
    pub title: Option<Box<Title>>,
    pub num_fmt: Option<Box<NumFmt>>,
    pub major_tick_mark: Option<Box<TickMark>>,
    pub minor_tick_mark: Option<Box<TickMark>>,
    pub tick_lbl_pos: Option<Box<TickLblPos>>,
    pub sp_pr: Option<Box<ShapeProperties>>,
    pub tx_pr: Option<Box<TextBody>>,
    pub cross_ax: Option<AxisId>,
    pub crosses: Option<Box<Crosses>>,
    pub crosses_at: Option<Box<Double>>,
    pub auto: Option<Box<Boolean>>,
    pub lbl_offset: Option<Box<LblOffset>>,
    pub base_time_unit: Option<Box<TimeUnit>>,
    pub major_unit: Option<Box<AxisUnit>>,
    pub major_time_unit: Option<Box<TimeUnit>>,
    pub minor_unit: Option<Box<AxisUnit>>,
    pub minor_time_unit: Option<Box<TimeUnit>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SerAx {
    pub ax_id: Option<AxisId>,
    pub scaling: Option<Box<Scaling>>,
    pub delete: Option<Box<Boolean>>,
    pub ax_pos: Option<Box<AxPos>>,
    pub major_gridlines: Option<Box<ChartLines>>,
    pub minor_gridlines: Option<Box<ChartLines>>,
    pub title: Option<Box<Title>>,
    pub num_fmt: Option<Box<NumFmt>>,
    pub major_tick_mark: Option<Box<TickMark>>,
    pub minor_tick_mark: Option<Box<TickMark>>,
    pub tick_lbl_pos: Option<Box<TickLblPos>>,
    pub sp_pr: Option<Box<ShapeProperties>>,
    pub tx_pr: Option<Box<TextBody>>,
    pub cross_ax: Option<AxisId>,
    pub crosses: Option<Box<Crosses>>,
    pub crosses_at: Option<Box<Double>>,
    pub tick_lbl_skip: Option<Box<Skip>>,
    pub tick_mark_skip: Option<Box<Skip>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ValAx {
    pub ax_id: Option<AxisId>,
    pub scaling: Option<Box<Scaling>>,
    pub delete: Option<Box<Boolean>>,
    pub ax_pos: Option<Box<AxPos>>,
    pub major_gridlines: Option<Box<ChartLines>>,
    pub minor_gridlines: Option<Box<ChartLines>>,
    pub title: Option<Box<Title>>,
    pub num_fmt: Option<Box<NumFmt>>,
    pub major_tick_mark: Option<Box<TickMark>>,
    pub minor_tick_mark: Option<Box<TickMark>>,
    pub tick_lbl_pos: Option<Box<TickLblPos>>,
    pub sp_pr: Option<Box<ShapeProperties>>,
    pub tx_pr: Option<Box<TextBody>>,
    pub cross_ax: Option<AxisId>,
    pub crosses: Option<Box<Crosses>>,
    pub crosses_at: Option<Box<Double>>,
    pub cross_between: Option<Box<CrossBetween>>,
    pub major_unit: Option<Box<AxisUnit>>,
    pub minor_unit: Option<Box<AxisUnit>>,
    pub disp_units: Option<Box<DispUnits>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlotAreaCharts {
    AreaChart(Box<AreaChart>),
    Area3DChart(Box<Area3DChart>),
    LineChart(Box<LineChart>),
    Line3DChart(Box<Line3DChart>),
    StockChart(Box<StockChart>),
    RadarChart(Box<RadarChart>),
    ScatterChart(Box<ScatterChart>),
    PieChart(Box<PieChart>),
    Pie3DChart(Box<Pie3DChart>),
    DoughnutChart(Box<DoughnutChart>),
    BarChart(Box<BarChart>),
    Bar3DChart(Box<Bar3DChart>),
    OfPieChart(Box<OfPieChart>),
    SurfaceChart(Box<SurfaceChart>),
    Surface3DChart(Box<Surface3DChart>),
    BubbleChart(Box<BubbleChart>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlotAreaAxes {
    ValAx(Box<ValAx>),
    CatAx(Box<CatAx>),
    DateAx(Box<DateAx>),
    SerAx(Box<SerAx>),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlotArea {
    pub layout: Option<Box<Layout>>,
    pub charts: Vec<PlotAreaCharts>,
    pub axes: Vec<PlotAreaAxes>,
    pub d_table: Option<Box<DTable>>,
    pub sp_pr: Option<Box<ShapeProperties>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PivotFmt {
    pub idx: Option<Box<UnsignedInt>>,
    pub sp_pr: Option<Box<ShapeProperties>>,
    pub tx_pr: Option<Box<TextBody>>,
    pub marker: Option<Box<Marker>>,
    pub d_lbl: Option<Box<DLbl>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PivotFmts {
    pub pivot_fmt: Vec<PivotFmt>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LegendPos {
    pub val: Option<LegendPosValue>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LegendEntry {
    pub idx: Option<Box<UnsignedInt>>,
    pub delete: Option<Box<Boolean>>,
    pub tx_pr: Option<Box<TextBody>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Legend {
    pub legend_pos: Option<Box<LegendPos>>,
    pub legend_entry: Vec<LegendEntry>,
    pub layout: Option<Box<Layout>>,
    pub overlay: Option<Box<Boolean>>,
    pub sp_pr: Option<Box<ShapeProperties>>,
    pub tx_pr: Option<Box<TextBody>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DispBlanksAs {
    pub val: Option<DispBlanksAsValue>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Chart {
    pub title: Option<Box<Title>>,
    pub auto_title_deleted: Option<Box<Boolean>>,
    pub pivot_fmts: Option<Box<PivotFmts>>,
    pub view3_d: Option<Box<View3D>>,
    pub floor: Option<Box<Surface>>,
    pub side_wall: Option<Box<Surface>>,
    pub back_wall: Option<Box<Surface>>,
    pub plot_area: Option<Box<PlotArea>>,
    pub legend: Option<Box<Legend>>,
    pub plot_vis_only: Option<Box<Boolean>>,
    pub disp_blanks_as: Option<Box<DispBlanksAs>>,
    pub show_d_lbls_over_max: Option<Box<Boolean>>,
    pub ext_lst: Option<Box<ExtensionList>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Style {
    pub val: Option<u8>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PivotSource {
    pub name: Option<String>,
    pub fmt_id: Option<Box<UnsignedInt>>,
    pub ext_lst: Vec<ExtensionList>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Protection {
    pub chart_object: Option<Box<Boolean>>,
    pub data: Option<Box<Boolean>>,
    pub formatting: Option<Box<Boolean>>,
    pub selection: Option<Box<Boolean>>,
    pub user_interface: Option<Box<Boolean>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HeaderFooter {
    pub align_with_margins: Option<bool>,
    pub different_odd_even: Option<bool>,
    pub different_first: Option<bool>,
    pub odd_header: Option<String>,
    pub odd_footer: Option<String>,
    pub even_header: Option<String>,
    pub even_footer: Option<String>,
    pub first_header: Option<String>,
    pub first_footer: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageMargins {
    pub l: Option<Float64>,
    pub r: Option<Float64>,
    pub t: Option<Float64>,
    pub b: Option<Float64>,
    pub header: Option<Float64>,
    pub footer: Option<Float64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExternalData {
    pub id: Option<String>,
    pub auto_update: Option<Box<Boolean>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageSetup {
    pub paper_size: Option<u32>,
    pub paper_height: Option<String>,
    pub paper_width: Option<String>,
    pub first_page_number: Option<u32>,
    pub orientation: Option<PageSetupOrientationValue>,
    pub black_and_white: Option<bool>,
    pub draft: Option<bool>,
    pub use_first_page_number: Option<bool>,
    pub horizontal_dpi: Option<i32>,
    pub vertical_dpi: Option<i32>,
    pub copies: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PrintSettings {
    pub header_footer: Option<Box<HeaderFooter>>,
    pub page_margins: Option<Box<PageMargins>>,
    pub page_setup: Option<Box<PageSetup>>,
    pub legacy_drawing_hf: Option<Box<RelId>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChartSpace {
    pub date1904: Option<Box<Boolean>>,
    pub lang: Option<Box<TextLanguageID>>,
    pub rounded_corners: Option<Box<Boolean>>,
    pub style: Option<Box<Style>>,
    pub clr_map_ovr: Option<Retained>,
    pub pivot_source: Option<Box<PivotSource>>,
    pub protection: Option<Box<Protection>>,
    pub chart: Option<Box<Chart>>,
    pub sp_pr: Option<Box<ShapeProperties>>,
    pub tx_pr: Option<Box<TextBody>>,
    pub external_data: Option<Box<ExternalData>>,
    pub print_settings: Option<Box<PrintSettings>>,
    pub user_shapes: Option<Box<RelId>>,
    pub ext_lst: Option<Box<ExtensionList>>,
    pub alternate_style: Option<super::AlternateStyle>,
}

