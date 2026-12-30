// Generated once from dml-chart.xsd by a tool that is not in this repository. Edit by hand, with care.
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
    /// `c:ST_LayoutTarget`.
    LayoutTargetValue {
        Inner = "inner",
        Outer = "outer",
    }
);

token_enum!(
    /// `c:ST_LayoutMode`.
    LayoutModeValue {
        Edge = "edge",
        Factor = "factor",
    }
);

token_enum!(
    /// `c:ST_SizeRepresents`.
    SizeRepresentsValue {
        Area = "area",
        W = "w",
    }
);

token_enum!(
    /// `c:ST_SplitType`.
    SplitTypeValue {
        Auto = "auto",
        Cust = "cust",
        Percent = "percent",
        Pos = "pos",
        Val = "val",
    }
);

token_enum!(
    /// `c:ST_LblAlgn`.
    LblAlgnValue {
        Ctr = "ctr",
        L = "l",
        R = "r",
    }
);

token_enum!(
    /// `c:ST_DLblPos`.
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
    /// `c:ST_MarkerStyle`.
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
    /// `c:ST_TrendlineType`.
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
    /// `c:ST_ErrDir`.
    ErrDirValue {
        X = "x",
        Y = "y",
    }
);

token_enum!(
    /// `c:ST_ErrBarType`.
    ErrBarTypeValue {
        Both = "both",
        Minus = "minus",
        Plus = "plus",
    }
);

token_enum!(
    /// `c:ST_ErrValType`.
    ErrValTypeValue {
        Cust = "cust",
        FixedVal = "fixedVal",
        Percentage = "percentage",
        StdDev = "stdDev",
        StdErr = "stdErr",
    }
);

token_enum!(
    /// `c:ST_Grouping`.
    GroupingValue {
        PercentStacked = "percentStacked",
        Standard = "standard",
        Stacked = "stacked",
    }
);

token_enum!(
    /// `c:ST_ScatterStyle`.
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
    /// `c:ST_RadarStyle`.
    RadarStyleValue {
        Standard = "standard",
        Marker = "marker",
        Filled = "filled",
    }
);

token_enum!(
    /// `c:ST_BarGrouping`.
    BarGroupingValue {
        PercentStacked = "percentStacked",
        Clustered = "clustered",
        Standard = "standard",
        Stacked = "stacked",
    }
);

token_enum!(
    /// `c:ST_BarDir`.
    BarDirValue {
        Bar = "bar",
        Col = "col",
    }
);

token_enum!(
    /// `c:ST_Shape`.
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
    /// `c:ST_OfPieType`.
    OfPieTypeValue {
        Pie = "pie",
        Bar = "bar",
    }
);

token_enum!(
    /// `c:ST_AxPos`.
    AxPosValue {
        B = "b",
        L = "l",
        R = "r",
        T = "t",
    }
);

token_enum!(
    /// `c:ST_Crosses`.
    CrossesValue {
        AutoZero = "autoZero",
        Max = "max",
        Min = "min",
    }
);

token_enum!(
    /// `c:ST_CrossBetween`.
    CrossBetweenValue {
        Between = "between",
        MidCat = "midCat",
    }
);

token_enum!(
    /// `c:ST_TickMark`.
    TickMarkValue {
        Cross = "cross",
        In = "in",
        None = "none",
        Out = "out",
    }
);

token_enum!(
    /// `c:ST_TickLblPos`.
    TickLblPosValue {
        High = "high",
        Low = "low",
        NextTo = "nextTo",
        None = "none",
    }
);

token_enum!(
    /// `c:ST_TimeUnit`.
    TimeUnitValue {
        Days = "days",
        Months = "months",
        Years = "years",
    }
);

token_enum!(
    /// `c:ST_BuiltInUnit`.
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
    /// `c:ST_PictureFormat`.
    PictureFormatValue {
        Stretch = "stretch",
        Stack = "stack",
        StackScale = "stackScale",
    }
);

token_enum!(
    /// `c:ST_Orientation`.
    OrientationValue {
        MaxMin = "maxMin",
        MinMax = "minMax",
    }
);

token_enum!(
    /// `c:ST_LegendPos`.
    LegendPosValue {
        B = "b",
        Tr = "tr",
        L = "l",
        R = "r",
        T = "t",
    }
);

token_enum!(
    /// `c:ST_DispBlanksAs`.
    DispBlanksAsValue {
        Span = "span",
        Gap = "gap",
        Zero = "zero",
    }
);

token_enum!(
    /// `c:ST_PageSetupOrientation`.
    PageSetupOrientationValue {
        Default = "default",
        Portrait = "portrait",
        Landscape = "landscape",
    }
);

/// `c:CT_Boolean`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Boolean {
    /// `val`.
    pub val: Option<bool>,
}

/// `c:CT_Double`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Double {
    /// `val`.
    pub val: Option<Float64>,
}

/// `c:CT_UnsignedInt`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UnsignedInt {
    /// `val`.
    pub val: Option<u32>,
}

/// `c:CT_RelId`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RelId {
    /// `id`.
    pub id: Option<String>,
}

/// `c:CT_Extension`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Extension {
    /// `uri`.
    pub uri: Option<String>,
    /// what an extension holds.
    pub items: Vec<ExtItem>,
}

/// `c:CT_ExtensionList`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExtensionList {
    /// `ext`.
    pub ext: Vec<Extension>,
}

/// `c:CT_NumVal`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NumVal {
    /// `idx`.
    pub idx: Option<u32>,
    /// `formatCode`.
    pub format_code: Option<String>,
    /// `v`.
    pub v: Option<String>,
    /// `c16r2:formatcode2` on a point, kept where Ignorable says it may be.
    pub formatcode2: Option<String>,
}

/// `c:CT_NumData`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NumData {
    /// `formatCode`.
    pub format_code: Option<String>,
    /// `ptCount`.
    pub pt_count: Option<Box<UnsignedInt>>,
    /// `pt`.
    pub pt: Vec<NumVal>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_NumRef`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NumRef {
    /// `f`.
    pub f: Option<String>,
    /// `numCache`.
    pub num_cache: Option<Box<NumData>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_NumDataSource`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NumDataSource {
    /// `numRef`.
    pub num_ref: Option<Box<NumRef>>,
    /// `numLit`.
    pub num_lit: Option<Box<NumData>>,
}

/// `c:CT_StrVal`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StrVal {
    /// `idx`.
    pub idx: Option<u32>,
    /// `v`.
    pub v: Option<String>,
}

/// `c:CT_StrData`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StrData {
    /// `ptCount`.
    pub pt_count: Option<Box<UnsignedInt>>,
    /// `pt`.
    pub pt: Vec<StrVal>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_StrRef`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StrRef {
    /// `f`.
    pub f: Option<String>,
    /// `strCache`.
    pub str_cache: Option<Box<StrData>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_Tx`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tx {
    /// `strRef`.
    pub str_ref: Option<Box<StrRef>>,
    /// `rich`.
    pub rich: Option<Box<TextBody>>,
}

/// `c:CT_TextLanguageID`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextLanguageID {
    /// `val`.
    pub val: Option<String>,
}

/// `c:CT_Lvl`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Lvl {
    /// `pt`.
    pub pt: Vec<StrVal>,
}

/// `c:CT_MultiLvlStrData`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MultiLvlStrData {
    /// `ptCount`.
    pub pt_count: Option<Box<UnsignedInt>>,
    /// `lvl`.
    pub lvl: Vec<Lvl>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_MultiLvlStrRef`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MultiLvlStrRef {
    /// `f`.
    pub f: Option<String>,
    /// `multiLvlStrCache`.
    pub multi_lvl_str_cache: Option<Box<MultiLvlStrData>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_AxDataSource`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AxDataSource {
    /// `multiLvlStrRef`.
    pub multi_lvl_str_ref: Option<Box<MultiLvlStrRef>>,
    /// `numRef`.
    pub num_ref: Option<Box<NumRef>>,
    /// `numLit`.
    pub num_lit: Option<Box<NumData>>,
    /// `strRef`.
    pub str_ref: Option<Box<StrRef>>,
    /// `strLit`.
    pub str_lit: Option<Box<StrData>>,
}

/// `c:CT_SerTx`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SerTx {
    /// `strRef`.
    pub str_ref: Option<Box<StrRef>>,
    /// `v`.
    pub v: Option<String>,
}

/// `c:CT_LayoutTarget`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LayoutTarget {
    /// `val`.
    pub val: Option<LayoutTargetValue>,
}

/// `c:CT_LayoutMode`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LayoutMode {
    /// `val`.
    pub val: Option<LayoutModeValue>,
}

/// `c:CT_ManualLayout`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ManualLayout {
    /// `layoutTarget`.
    pub layout_target: Option<Box<LayoutTarget>>,
    /// `xMode`.
    pub x_mode: Option<Box<LayoutMode>>,
    /// `yMode`.
    pub y_mode: Option<Box<LayoutMode>>,
    /// `wMode`.
    pub w_mode: Option<Box<LayoutMode>>,
    /// `hMode`.
    pub h_mode: Option<Box<LayoutMode>>,
    /// `x`.
    pub x: Option<Box<Double>>,
    /// `y`.
    pub y: Option<Box<Double>>,
    /// `w`.
    pub w: Option<Box<Double>>,
    /// `h`.
    pub h: Option<Box<Double>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_Layout`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Layout {
    /// `manualLayout`.
    pub manual_layout: Option<Box<ManualLayout>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_Title`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Title {
    /// `tx`.
    pub tx: Option<Box<Tx>>,
    /// `layout`.
    pub layout: Option<Box<Layout>>,
    /// `overlay`.
    pub overlay: Option<Box<Boolean>>,
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
    /// `txPr`.
    pub tx_pr: Option<Box<TextBody>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_RotX`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RotX {
    /// `val`.
    pub val: Option<i8>,
}

/// `c:CT_HPercent`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HPercent {
    /// `val`.
    pub val: Option<String>,
}

/// `c:CT_RotY`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RotY {
    /// `val`.
    pub val: Option<u16>,
}

/// `c:CT_DepthPercent`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DepthPercent {
    /// `val`.
    pub val: Option<String>,
}

/// `c:CT_Perspective`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Perspective {
    /// `val`.
    pub val: Option<u8>,
}

/// `c:CT_View3D`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct View3D {
    /// `rotX`.
    pub rot_x: Option<Box<RotX>>,
    /// `hPercent`.
    pub h_percent: Option<Box<HPercent>>,
    /// `rotY`.
    pub rot_y: Option<Box<RotY>>,
    /// `depthPercent`.
    pub depth_percent: Option<Box<DepthPercent>>,
    /// `rAngAx`.
    pub r_ang_ax: Option<Box<Boolean>>,
    /// `perspective`.
    pub perspective: Option<Box<Perspective>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_Surface`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Surface {
    /// `thickness`.
    pub thickness: Option<Box<Thickness>>,
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
    /// `pictureOptions`.
    pub picture_options: Option<Box<PictureOptions>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_Thickness`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Thickness {
    /// `val`.
    pub val: Option<String>,
}

/// `c:CT_DTable`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DTable {
    /// `showHorzBorder`.
    pub show_horz_border: Option<Box<Boolean>>,
    /// `showVertBorder`.
    pub show_vert_border: Option<Box<Boolean>>,
    /// `showOutline`.
    pub show_outline: Option<Box<Boolean>>,
    /// `showKeys`.
    pub show_keys: Option<Box<Boolean>>,
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
    /// `txPr`.
    pub tx_pr: Option<Box<TextBody>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_GapAmount`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GapAmount {
    /// `val`.
    pub val: Option<String>,
}

/// `c:CT_Overlap`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Overlap {
    /// `val`.
    pub val: Option<String>,
}

/// `c:CT_BubbleScale`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BubbleScale {
    /// `val`.
    pub val: Option<String>,
}

/// `c:CT_SizeRepresents`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SizeRepresents {
    /// `val`.
    pub val: Option<SizeRepresentsValue>,
}

/// `c:CT_FirstSliceAng`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FirstSliceAng {
    /// `val`.
    pub val: Option<u16>,
}

/// `c:CT_HoleSize`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HoleSize {
    /// `val`.
    pub val: Option<String>,
}

/// `c:CT_SplitType`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SplitType {
    /// `val`.
    pub val: Option<SplitTypeValue>,
}

/// `c:CT_CustSplit`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CustSplit {
    /// `secondPiePt`.
    pub second_pie_pt: Vec<UnsignedInt>,
}

/// `c:CT_SecondPieSize`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SecondPieSize {
    /// `val`.
    pub val: Option<String>,
}

/// `c:CT_NumFmt`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NumFmt {
    /// `formatCode`.
    pub format_code: Option<String>,
    /// `sourceLinked`.
    pub source_linked: Option<bool>,
}

/// `c:CT_LblAlgn`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LblAlgn {
    /// `val`.
    pub val: Option<LblAlgnValue>,
}

/// `c:CT_DLblPos`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DLblPos {
    /// `val`.
    pub val: Option<DLblPosValue>,
}

/// `c:CT_DLbl`, with `c:EG_DLblShared`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DLbl {
    /// `idx`.
    pub idx: Option<Box<UnsignedInt>>,
    /// `delete`.
    pub delete: Option<Box<Boolean>>,
    /// `layout`, as in `dLbl/layout`.
    pub layout: Option<Box<Layout>>,
    /// `tx`, as in `dLbl/tx`.
    pub tx: Option<Box<Tx>>,
    /// `numFmt`, as in `dLbl/numFmt`.
    pub num_fmt: Option<Box<NumFmt>>,
    /// `spPr`, as in `dLbl/spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
    /// `txPr`, as in `dLbl/txPr`.
    pub tx_pr: Option<Box<TextBody>>,
    /// `dLblPos`, as in `dLbl/dLblPos`.
    pub d_lbl_pos: Option<Box<DLblPos>>,
    /// `showLegendKey`, as in `dLbl/showLegendKey`.
    pub show_legend_key: Option<Box<Boolean>>,
    /// `showVal`, as in `dLbl/showVal`.
    pub show_val: Option<Box<Boolean>>,
    /// `showCatName`, as in `dLbl/showCatName`.
    pub show_cat_name: Option<Box<Boolean>>,
    /// `showSerName`, as in `dLbl/showSerName`.
    pub show_ser_name: Option<Box<Boolean>>,
    /// `showPercent`, as in `dLbl/showPercent`.
    pub show_percent: Option<Box<Boolean>>,
    /// `showBubbleSize`, as in `dLbl/showBubbleSize`.
    pub show_bubble_size: Option<Box<Boolean>>,
    /// `separator`, as in `dLbl/separator`.
    pub separator: Option<String>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_DLbls`, with `c:EG_DLblShared`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DLbls {
    /// `dLbl`.
    pub d_lbl: Vec<DLbl>,
    /// `delete`.
    pub delete: Option<Box<Boolean>>,
    /// `numFmt`, as in `dLbls/numFmt`.
    pub num_fmt: Option<Box<NumFmt>>,
    /// `spPr`, as in `dLbls/spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
    /// `txPr`, as in `dLbls/txPr`.
    pub tx_pr: Option<Box<TextBody>>,
    /// `dLblPos`, as in `dLbls/dLblPos`.
    pub d_lbl_pos: Option<Box<DLblPos>>,
    /// `showLegendKey`, as in `dLbls/showLegendKey`.
    pub show_legend_key: Option<Box<Boolean>>,
    /// `showVal`, as in `dLbls/showVal`.
    pub show_val: Option<Box<Boolean>>,
    /// `showCatName`, as in `dLbls/showCatName`.
    pub show_cat_name: Option<Box<Boolean>>,
    /// `showSerName`, as in `dLbls/showSerName`.
    pub show_ser_name: Option<Box<Boolean>>,
    /// `showPercent`, as in `dLbls/showPercent`.
    pub show_percent: Option<Box<Boolean>>,
    /// `showBubbleSize`, as in `dLbls/showBubbleSize`.
    pub show_bubble_size: Option<Box<Boolean>>,
    /// `separator`, as in `dLbls/separator`.
    pub separator: Option<String>,
    /// `showLeaderLines`, as in `dLbls/showLeaderLines`.
    pub show_leader_lines: Option<Box<Boolean>>,
    /// `leaderLines`, as in `dLbls/leaderLines`.
    pub leader_lines: Option<Box<ChartLines>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_MarkerStyle`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MarkerStyle {
    /// `val`.
    pub val: Option<MarkerStyleValue>,
}

/// `c:CT_MarkerSize`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MarkerSize {
    /// `val`.
    pub val: Option<u8>,
}

/// `c:CT_Marker`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Marker {
    /// `symbol`.
    pub symbol: Option<Box<MarkerStyle>>,
    /// `size`.
    pub size: Option<Box<MarkerSize>>,
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_DPt`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DPt {
    /// `idx`.
    pub idx: Option<Box<UnsignedInt>>,
    /// `invertIfNegative`.
    pub invert_if_negative: Option<Box<Boolean>>,
    /// `marker`.
    pub marker: Option<Box<Marker>>,
    /// `bubble3D`.
    pub bubble3_d: Option<Box<Boolean>>,
    /// `explosion`.
    pub explosion: Option<Box<UnsignedInt>>,
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
    /// `pictureOptions`.
    pub picture_options: Option<Box<PictureOptions>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_TrendlineType`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrendlineType {
    /// `val`.
    pub val: Option<TrendlineTypeValue>,
}

/// `c:CT_Order`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Order {
    /// `val`.
    pub val: Option<u8>,
}

/// `c:CT_Period`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Period {
    /// `val`.
    pub val: Option<u32>,
}

/// `c:CT_TrendlineLbl`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrendlineLbl {
    /// `layout`.
    pub layout: Option<Box<Layout>>,
    /// `tx`.
    pub tx: Option<Box<Tx>>,
    /// `numFmt`.
    pub num_fmt: Option<Box<NumFmt>>,
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
    /// `txPr`.
    pub tx_pr: Option<Box<TextBody>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_Trendline`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Trendline {
    /// `name`.
    pub name: Option<String>,
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
    /// `trendlineType`.
    pub trendline_type: Option<Box<TrendlineType>>,
    /// `order`.
    pub order: Option<Box<Order>>,
    /// `period`.
    pub period: Option<Box<Period>>,
    /// `forward`.
    pub forward: Option<Box<Double>>,
    /// `backward`.
    pub backward: Option<Box<Double>>,
    /// `intercept`.
    pub intercept: Option<Box<Double>>,
    /// `dispRSqr`.
    pub disp_r_sqr: Option<Box<Boolean>>,
    /// `dispEq`.
    pub disp_eq: Option<Box<Boolean>>,
    /// `trendlineLbl`.
    pub trendline_lbl: Option<Box<TrendlineLbl>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_ErrDir`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ErrDir {
    /// `val`.
    pub val: Option<ErrDirValue>,
}

/// `c:CT_ErrBarType`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ErrBarType {
    /// `val`.
    pub val: Option<ErrBarTypeValue>,
}

/// `c:CT_ErrValType`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ErrValType {
    /// `val`.
    pub val: Option<ErrValTypeValue>,
}

/// `c:CT_ErrBars`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ErrBars {
    /// `errDir`.
    pub err_dir: Option<Box<ErrDir>>,
    /// `errBarType`.
    pub err_bar_type: Option<Box<ErrBarType>>,
    /// `errValType`.
    pub err_val_type: Option<Box<ErrValType>>,
    /// `noEndCap`.
    pub no_end_cap: Option<Box<Boolean>>,
    /// `plus`.
    pub plus: Option<Box<NumDataSource>>,
    /// `minus`.
    pub minus: Option<Box<NumDataSource>>,
    /// `val`.
    pub val: Option<Box<Double>>,
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_UpDownBar`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UpDownBar {
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
}

/// `c:CT_UpDownBars`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UpDownBars {
    /// `gapWidth`.
    pub gap_width: Option<Box<GapAmount>>,
    /// `upBars`.
    pub up_bars: Option<Box<UpDownBar>>,
    /// `downBars`.
    pub down_bars: Option<Box<UpDownBar>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_LineSer`, with `c:EG_SerShared`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LineSer {
    /// `idx`.
    pub idx: Option<Box<UnsignedInt>>,
    /// `order`.
    pub order: Option<Box<UnsignedInt>>,
    /// `tx`.
    pub tx: Option<Box<SerTx>>,
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
    /// `marker`.
    pub marker: Option<Box<Marker>>,
    /// `dPt`.
    pub d_pt: Vec<DPt>,
    /// `dLbls`.
    pub d_lbls: Option<Box<DLbls>>,
    /// `trendline`.
    pub trendline: Vec<Trendline>,
    /// `errBars`.
    pub err_bars: Option<Box<ErrBars>>,
    /// `cat`.
    pub cat: Option<Box<AxDataSource>>,
    /// `val`.
    pub val: Option<Box<NumDataSource>>,
    /// `smooth`.
    pub smooth: Option<Box<Boolean>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_ScatterSer`, with `c:EG_SerShared`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScatterSer {
    /// `idx`.
    pub idx: Option<Box<UnsignedInt>>,
    /// `order`.
    pub order: Option<Box<UnsignedInt>>,
    /// `tx`.
    pub tx: Option<Box<SerTx>>,
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
    /// `marker`.
    pub marker: Option<Box<Marker>>,
    /// `dPt`.
    pub d_pt: Vec<DPt>,
    /// `dLbls`.
    pub d_lbls: Option<Box<DLbls>>,
    /// `trendline`.
    pub trendline: Vec<Trendline>,
    /// `errBars`.
    pub err_bars: Vec<ErrBars>,
    /// `xVal`.
    pub x_val: Option<Box<AxDataSource>>,
    /// `yVal`.
    pub y_val: Option<Box<NumDataSource>>,
    /// `smooth`.
    pub smooth: Option<Box<Boolean>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_RadarSer`, with `c:EG_SerShared`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RadarSer {
    /// `idx`.
    pub idx: Option<Box<UnsignedInt>>,
    /// `order`.
    pub order: Option<Box<UnsignedInt>>,
    /// `tx`.
    pub tx: Option<Box<SerTx>>,
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
    /// `marker`.
    pub marker: Option<Box<Marker>>,
    /// `dPt`.
    pub d_pt: Vec<DPt>,
    /// `dLbls`.
    pub d_lbls: Option<Box<DLbls>>,
    /// `cat`.
    pub cat: Option<Box<AxDataSource>>,
    /// `val`.
    pub val: Option<Box<NumDataSource>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_BarSer`, with `c:EG_SerShared`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BarSer {
    /// `idx`.
    pub idx: Option<Box<UnsignedInt>>,
    /// `order`.
    pub order: Option<Box<UnsignedInt>>,
    /// `tx`.
    pub tx: Option<Box<SerTx>>,
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
    /// `invertIfNegative`.
    pub invert_if_negative: Option<Box<Boolean>>,
    /// `pictureOptions`.
    pub picture_options: Option<Box<PictureOptions>>,
    /// `dPt`.
    pub d_pt: Vec<DPt>,
    /// `dLbls`.
    pub d_lbls: Option<Box<DLbls>>,
    /// `trendline`.
    pub trendline: Vec<Trendline>,
    /// `errBars`.
    pub err_bars: Option<Box<ErrBars>>,
    /// `cat`.
    pub cat: Option<Box<AxDataSource>>,
    /// `val`.
    pub val: Option<Box<NumDataSource>>,
    /// `shape`.
    pub shape: Option<Box<Shape>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_AreaSer`, with `c:EG_SerShared`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AreaSer {
    /// `idx`.
    pub idx: Option<Box<UnsignedInt>>,
    /// `order`.
    pub order: Option<Box<UnsignedInt>>,
    /// `tx`.
    pub tx: Option<Box<SerTx>>,
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
    /// `pictureOptions`.
    pub picture_options: Option<Box<PictureOptions>>,
    /// `dPt`.
    pub d_pt: Vec<DPt>,
    /// `dLbls`.
    pub d_lbls: Option<Box<DLbls>>,
    /// `trendline`.
    pub trendline: Vec<Trendline>,
    /// `errBars`.
    pub err_bars: Vec<ErrBars>,
    /// `cat`.
    pub cat: Option<Box<AxDataSource>>,
    /// `val`.
    pub val: Option<Box<NumDataSource>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_PieSer`, with `c:EG_SerShared`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PieSer {
    /// `idx`.
    pub idx: Option<Box<UnsignedInt>>,
    /// `order`.
    pub order: Option<Box<UnsignedInt>>,
    /// `tx`.
    pub tx: Option<Box<SerTx>>,
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
    /// `explosion`.
    pub explosion: Option<Box<UnsignedInt>>,
    /// `dPt`.
    pub d_pt: Vec<DPt>,
    /// `dLbls`.
    pub d_lbls: Option<Box<DLbls>>,
    /// `cat`.
    pub cat: Option<Box<AxDataSource>>,
    /// `val`.
    pub val: Option<Box<NumDataSource>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_BubbleSer`, with `c:EG_SerShared`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BubbleSer {
    /// `idx`.
    pub idx: Option<Box<UnsignedInt>>,
    /// `order`.
    pub order: Option<Box<UnsignedInt>>,
    /// `tx`.
    pub tx: Option<Box<SerTx>>,
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
    /// `invertIfNegative`.
    pub invert_if_negative: Option<Box<Boolean>>,
    /// `dPt`.
    pub d_pt: Vec<DPt>,
    /// `dLbls`.
    pub d_lbls: Option<Box<DLbls>>,
    /// `trendline`.
    pub trendline: Vec<Trendline>,
    /// `errBars`.
    pub err_bars: Vec<ErrBars>,
    /// `xVal`.
    pub x_val: Option<Box<AxDataSource>>,
    /// `yVal`.
    pub y_val: Option<Box<NumDataSource>>,
    /// `bubbleSize`.
    pub bubble_size: Option<Box<NumDataSource>>,
    /// `bubble3D`.
    pub bubble3_d: Option<Box<Boolean>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_SurfaceSer`, with `c:EG_SerShared`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SurfaceSer {
    /// `idx`.
    pub idx: Option<Box<UnsignedInt>>,
    /// `order`.
    pub order: Option<Box<UnsignedInt>>,
    /// `tx`.
    pub tx: Option<Box<SerTx>>,
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
    /// `cat`.
    pub cat: Option<Box<AxDataSource>>,
    /// `val`.
    pub val: Option<Box<NumDataSource>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_Grouping`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Grouping {
    /// `val`.
    pub val: Option<GroupingValue>,
}

/// `c:CT_ChartLines`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChartLines {
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
}

/// `c:CT_LineChart`, with `c:EG_LineChartShared`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LineChart {
    /// `grouping`.
    pub grouping: Option<Box<Grouping>>,
    /// `varyColors`.
    pub vary_colors: Option<Box<Boolean>>,
    /// `ser`.
    pub ser: Vec<LineSer>,
    /// `dLbls`.
    pub d_lbls: Option<Box<DLbls>>,
    /// `dropLines`.
    pub drop_lines: Option<Box<ChartLines>>,
    /// `hiLowLines`.
    pub hi_low_lines: Option<Box<ChartLines>>,
    /// `upDownBars`.
    pub up_down_bars: Option<Box<UpDownBars>>,
    /// `marker`.
    pub marker: Option<Box<Boolean>>,
    /// `smooth`.
    pub smooth: Option<Box<Boolean>>,
    /// `axId`.
    pub ax_id: Vec<AxisId>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_Line3DChart`, with `c:EG_LineChartShared`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Line3DChart {
    /// `grouping`.
    pub grouping: Option<Box<Grouping>>,
    /// `varyColors`.
    pub vary_colors: Option<Box<Boolean>>,
    /// `ser`.
    pub ser: Vec<LineSer>,
    /// `dLbls`.
    pub d_lbls: Option<Box<DLbls>>,
    /// `dropLines`.
    pub drop_lines: Option<Box<ChartLines>>,
    /// `gapDepth`.
    pub gap_depth: Option<Box<GapAmount>>,
    /// `axId`.
    pub ax_id: Vec<AxisId>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_StockChart`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StockChart {
    /// `ser`.
    pub ser: Vec<LineSer>,
    /// `dLbls`.
    pub d_lbls: Option<Box<DLbls>>,
    /// `dropLines`.
    pub drop_lines: Option<Box<ChartLines>>,
    /// `hiLowLines`.
    pub hi_low_lines: Option<Box<ChartLines>>,
    /// `upDownBars`.
    pub up_down_bars: Option<Box<UpDownBars>>,
    /// `axId`.
    pub ax_id: Vec<AxisId>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_ScatterStyle`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScatterStyle {
    /// `val`.
    pub val: Option<ScatterStyleValue>,
}

/// `c:CT_ScatterChart`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScatterChart {
    /// `scatterStyle`.
    pub scatter_style: Option<Box<ScatterStyle>>,
    /// `varyColors`.
    pub vary_colors: Option<Box<Boolean>>,
    /// `ser`.
    pub ser: Vec<ScatterSer>,
    /// `dLbls`.
    pub d_lbls: Option<Box<DLbls>>,
    /// `axId`.
    pub ax_id: Vec<AxisId>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_RadarStyle`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RadarStyle {
    /// `val`.
    pub val: Option<RadarStyleValue>,
}

/// `c:CT_RadarChart`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RadarChart {
    /// `radarStyle`.
    pub radar_style: Option<Box<RadarStyle>>,
    /// `varyColors`.
    pub vary_colors: Option<Box<Boolean>>,
    /// `ser`.
    pub ser: Vec<RadarSer>,
    /// `dLbls`.
    pub d_lbls: Option<Box<DLbls>>,
    /// `axId`.
    pub ax_id: Vec<AxisId>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_BarGrouping`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BarGrouping {
    /// `val`.
    pub val: Option<BarGroupingValue>,
}

/// `c:CT_BarDir`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BarDir {
    /// `val`.
    pub val: Option<BarDirValue>,
}

/// `c:CT_Shape`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Shape {
    /// `val`.
    pub val: Option<ShapeValue>,
}

/// `c:CT_BarChart`, with `c:EG_BarChartShared`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BarChart {
    /// `barDir`.
    pub bar_dir: Option<Box<BarDir>>,
    /// `grouping`.
    pub grouping: Option<Box<BarGrouping>>,
    /// `varyColors`.
    pub vary_colors: Option<Box<Boolean>>,
    /// `ser`.
    pub ser: Vec<BarSer>,
    /// `dLbls`.
    pub d_lbls: Option<Box<DLbls>>,
    /// `gapWidth`.
    pub gap_width: Option<Box<GapAmount>>,
    /// `overlap`.
    pub overlap: Option<Box<Overlap>>,
    /// `serLines`.
    pub ser_lines: Vec<ChartLines>,
    /// `axId`.
    pub ax_id: Vec<AxisId>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_Bar3DChart`, with `c:EG_BarChartShared`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Bar3DChart {
    /// `barDir`.
    pub bar_dir: Option<Box<BarDir>>,
    /// `grouping`.
    pub grouping: Option<Box<BarGrouping>>,
    /// `varyColors`.
    pub vary_colors: Option<Box<Boolean>>,
    /// `ser`.
    pub ser: Vec<BarSer>,
    /// `dLbls`.
    pub d_lbls: Option<Box<DLbls>>,
    /// `gapWidth`.
    pub gap_width: Option<Box<GapAmount>>,
    /// `gapDepth`.
    pub gap_depth: Option<Box<GapAmount>>,
    /// `shape`.
    pub shape: Option<Box<Shape>>,
    /// `axId`.
    pub ax_id: Vec<AxisId>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_AreaChart`, with `c:EG_AreaChartShared`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AreaChart {
    /// `grouping`.
    pub grouping: Option<Box<Grouping>>,
    /// `varyColors`.
    pub vary_colors: Option<Box<Boolean>>,
    /// `ser`.
    pub ser: Vec<AreaSer>,
    /// `dLbls`.
    pub d_lbls: Option<Box<DLbls>>,
    /// `dropLines`.
    pub drop_lines: Option<Box<ChartLines>>,
    /// `axId`.
    pub ax_id: Vec<AxisId>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_Area3DChart`, with `c:EG_AreaChartShared`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Area3DChart {
    /// `grouping`.
    pub grouping: Option<Box<Grouping>>,
    /// `varyColors`.
    pub vary_colors: Option<Box<Boolean>>,
    /// `ser`.
    pub ser: Vec<AreaSer>,
    /// `dLbls`.
    pub d_lbls: Option<Box<DLbls>>,
    /// `dropLines`.
    pub drop_lines: Option<Box<ChartLines>>,
    /// `gapDepth`.
    pub gap_depth: Option<Box<GapAmount>>,
    /// `axId`.
    pub ax_id: Vec<AxisId>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_PieChart`, with `c:EG_PieChartShared`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PieChart {
    /// `varyColors`.
    pub vary_colors: Option<Box<Boolean>>,
    /// `ser`.
    pub ser: Vec<PieSer>,
    /// `dLbls`.
    pub d_lbls: Option<Box<DLbls>>,
    /// `firstSliceAng`.
    pub first_slice_ang: Option<Box<FirstSliceAng>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_Pie3DChart`, with `c:EG_PieChartShared`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pie3DChart {
    /// `varyColors`.
    pub vary_colors: Option<Box<Boolean>>,
    /// `ser`.
    pub ser: Vec<PieSer>,
    /// `dLbls`.
    pub d_lbls: Option<Box<DLbls>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_DoughnutChart`, with `c:EG_PieChartShared`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DoughnutChart {
    /// `varyColors`.
    pub vary_colors: Option<Box<Boolean>>,
    /// `ser`.
    pub ser: Vec<PieSer>,
    /// `dLbls`.
    pub d_lbls: Option<Box<DLbls>>,
    /// `firstSliceAng`.
    pub first_slice_ang: Option<Box<FirstSliceAng>>,
    /// `holeSize`.
    pub hole_size: Option<Box<HoleSize>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_OfPieType`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OfPieType {
    /// `val`.
    pub val: Option<OfPieTypeValue>,
}

/// `c:CT_OfPieChart`, with `c:EG_PieChartShared`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OfPieChart {
    /// `ofPieType`.
    pub of_pie_type: Option<Box<OfPieType>>,
    /// `varyColors`.
    pub vary_colors: Option<Box<Boolean>>,
    /// `ser`.
    pub ser: Vec<PieSer>,
    /// `dLbls`.
    pub d_lbls: Option<Box<DLbls>>,
    /// `gapWidth`.
    pub gap_width: Option<Box<GapAmount>>,
    /// `splitType`.
    pub split_type: Option<Box<SplitType>>,
    /// `splitPos`.
    pub split_pos: Option<Box<Double>>,
    /// `custSplit`.
    pub cust_split: Option<Box<CustSplit>>,
    /// `secondPieSize`.
    pub second_pie_size: Option<Box<SecondPieSize>>,
    /// `serLines`.
    pub ser_lines: Vec<ChartLines>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_BubbleChart`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BubbleChart {
    /// `varyColors`.
    pub vary_colors: Option<Box<Boolean>>,
    /// `ser`.
    pub ser: Vec<BubbleSer>,
    /// `dLbls`.
    pub d_lbls: Option<Box<DLbls>>,
    /// `bubble3D`.
    pub bubble3_d: Option<Box<Boolean>>,
    /// `bubbleScale`.
    pub bubble_scale: Option<Box<BubbleScale>>,
    /// `showNegBubbles`.
    pub show_neg_bubbles: Option<Box<Boolean>>,
    /// `sizeRepresents`.
    pub size_represents: Option<Box<SizeRepresents>>,
    /// `axId`.
    pub ax_id: Vec<AxisId>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_BandFmt`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BandFmt {
    /// `idx`.
    pub idx: Option<Box<UnsignedInt>>,
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
}

/// `c:CT_BandFmts`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BandFmts {
    /// `bandFmt`.
    pub band_fmt: Vec<BandFmt>,
}

/// `c:CT_SurfaceChart`, with `c:EG_SurfaceChartShared`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SurfaceChart {
    /// `wireframe`.
    pub wireframe: Option<Box<Boolean>>,
    /// `ser`.
    pub ser: Vec<SurfaceSer>,
    /// `bandFmts`.
    pub band_fmts: Option<Box<BandFmts>>,
    /// `axId`.
    pub ax_id: Vec<AxisId>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_Surface3DChart`, with `c:EG_SurfaceChartShared`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Surface3DChart {
    /// `wireframe`.
    pub wireframe: Option<Box<Boolean>>,
    /// `ser`.
    pub ser: Vec<SurfaceSer>,
    /// `bandFmts`.
    pub band_fmts: Option<Box<BandFmts>>,
    /// `axId`.
    pub ax_id: Vec<AxisId>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_AxPos`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AxPos {
    /// `val`.
    pub val: Option<AxPosValue>,
}

/// `c:CT_Crosses`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Crosses {
    /// `val`.
    pub val: Option<CrossesValue>,
}

/// `c:CT_CrossBetween`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CrossBetween {
    /// `val`.
    pub val: Option<CrossBetweenValue>,
}

/// `c:CT_TickMark`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TickMark {
    /// `val`.
    pub val: Option<TickMarkValue>,
}

/// `c:CT_TickLblPos`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TickLblPos {
    /// `val`.
    pub val: Option<TickLblPosValue>,
}

/// `c:CT_Skip`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Skip {
    /// `val`.
    pub val: Option<u32>,
}

/// `c:CT_TimeUnit`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TimeUnit {
    /// `val`.
    pub val: Option<TimeUnitValue>,
}

/// `c:CT_AxisUnit`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AxisUnit {
    /// `val`.
    pub val: Option<Float64>,
}

/// `c:CT_BuiltInUnit`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BuiltInUnit {
    /// `val`.
    pub val: Option<BuiltInUnitValue>,
}

/// `c:CT_PictureFormat`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PictureFormat {
    /// `val`.
    pub val: Option<PictureFormatValue>,
}

/// `c:CT_PictureStackUnit`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PictureStackUnit {
    /// `val`.
    pub val: Option<Float64>,
}

/// `c:CT_PictureOptions`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PictureOptions {
    /// `applyToFront`.
    pub apply_to_front: Option<Box<Boolean>>,
    /// `applyToSides`.
    pub apply_to_sides: Option<Box<Boolean>>,
    /// `applyToEnd`.
    pub apply_to_end: Option<Box<Boolean>>,
    /// `pictureFormat`.
    pub picture_format: Option<Box<PictureFormat>>,
    /// `pictureStackUnit`.
    pub picture_stack_unit: Option<Box<PictureStackUnit>>,
}

/// `c:CT_DispUnitsLbl`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DispUnitsLbl {
    /// `layout`.
    pub layout: Option<Box<Layout>>,
    /// `tx`.
    pub tx: Option<Box<Tx>>,
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
    /// `txPr`.
    pub tx_pr: Option<Box<TextBody>>,
}

/// `c:CT_DispUnits`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DispUnits {
    /// `custUnit`.
    pub cust_unit: Option<Box<Double>>,
    /// `builtInUnit`.
    pub built_in_unit: Option<Box<BuiltInUnit>>,
    /// `dispUnitsLbl`.
    pub disp_units_lbl: Option<Box<DispUnitsLbl>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_Orientation`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Orientation {
    /// `val`.
    pub val: Option<OrientationValue>,
}

/// `c:CT_LogBase`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LogBase {
    /// `val`.
    pub val: Option<Float64>,
}

/// `c:CT_Scaling`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Scaling {
    /// `logBase`.
    pub log_base: Option<Box<LogBase>>,
    /// `orientation`.
    pub orientation: Option<Box<Orientation>>,
    /// `max`.
    pub max: Option<Box<Double>>,
    /// `min`.
    pub min: Option<Box<Double>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_LblOffset`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LblOffset {
    /// `val`.
    pub val: Option<String>,
}

/// `c:CT_CatAx`, with `c:EG_AxShared`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CatAx {
    /// `axId`.
    pub ax_id: Option<AxisId>,
    /// `scaling`.
    pub scaling: Option<Box<Scaling>>,
    /// `delete`.
    pub delete: Option<Box<Boolean>>,
    /// `axPos`.
    pub ax_pos: Option<Box<AxPos>>,
    /// `majorGridlines`.
    pub major_gridlines: Option<Box<ChartLines>>,
    /// `minorGridlines`.
    pub minor_gridlines: Option<Box<ChartLines>>,
    /// `title`.
    pub title: Option<Box<Title>>,
    /// `numFmt`.
    pub num_fmt: Option<Box<NumFmt>>,
    /// `majorTickMark`.
    pub major_tick_mark: Option<Box<TickMark>>,
    /// `minorTickMark`.
    pub minor_tick_mark: Option<Box<TickMark>>,
    /// `tickLblPos`.
    pub tick_lbl_pos: Option<Box<TickLblPos>>,
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
    /// `txPr`.
    pub tx_pr: Option<Box<TextBody>>,
    /// `crossAx`.
    pub cross_ax: Option<AxisId>,
    /// `crosses`.
    pub crosses: Option<Box<Crosses>>,
    /// `crossesAt`.
    pub crosses_at: Option<Box<Double>>,
    /// `auto`.
    pub auto: Option<Box<Boolean>>,
    /// `lblAlgn`.
    pub lbl_algn: Option<Box<LblAlgn>>,
    /// `lblOffset`.
    pub lbl_offset: Option<Box<LblOffset>>,
    /// `tickLblSkip`.
    pub tick_lbl_skip: Option<Box<Skip>>,
    /// `tickMarkSkip`.
    pub tick_mark_skip: Option<Box<Skip>>,
    /// `noMultiLvlLbl`.
    pub no_multi_lvl_lbl: Option<Box<Boolean>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_DateAx`, with `c:EG_AxShared`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DateAx {
    /// `axId`.
    pub ax_id: Option<AxisId>,
    /// `scaling`.
    pub scaling: Option<Box<Scaling>>,
    /// `delete`.
    pub delete: Option<Box<Boolean>>,
    /// `axPos`.
    pub ax_pos: Option<Box<AxPos>>,
    /// `majorGridlines`.
    pub major_gridlines: Option<Box<ChartLines>>,
    /// `minorGridlines`.
    pub minor_gridlines: Option<Box<ChartLines>>,
    /// `title`.
    pub title: Option<Box<Title>>,
    /// `numFmt`.
    pub num_fmt: Option<Box<NumFmt>>,
    /// `majorTickMark`.
    pub major_tick_mark: Option<Box<TickMark>>,
    /// `minorTickMark`.
    pub minor_tick_mark: Option<Box<TickMark>>,
    /// `tickLblPos`.
    pub tick_lbl_pos: Option<Box<TickLblPos>>,
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
    /// `txPr`.
    pub tx_pr: Option<Box<TextBody>>,
    /// `crossAx`.
    pub cross_ax: Option<AxisId>,
    /// `crosses`.
    pub crosses: Option<Box<Crosses>>,
    /// `crossesAt`.
    pub crosses_at: Option<Box<Double>>,
    /// `auto`.
    pub auto: Option<Box<Boolean>>,
    /// `lblOffset`.
    pub lbl_offset: Option<Box<LblOffset>>,
    /// `baseTimeUnit`.
    pub base_time_unit: Option<Box<TimeUnit>>,
    /// `majorUnit`.
    pub major_unit: Option<Box<AxisUnit>>,
    /// `majorTimeUnit`.
    pub major_time_unit: Option<Box<TimeUnit>>,
    /// `minorUnit`.
    pub minor_unit: Option<Box<AxisUnit>>,
    /// `minorTimeUnit`.
    pub minor_time_unit: Option<Box<TimeUnit>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_SerAx`, with `c:EG_AxShared`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SerAx {
    /// `axId`.
    pub ax_id: Option<AxisId>,
    /// `scaling`.
    pub scaling: Option<Box<Scaling>>,
    /// `delete`.
    pub delete: Option<Box<Boolean>>,
    /// `axPos`.
    pub ax_pos: Option<Box<AxPos>>,
    /// `majorGridlines`.
    pub major_gridlines: Option<Box<ChartLines>>,
    /// `minorGridlines`.
    pub minor_gridlines: Option<Box<ChartLines>>,
    /// `title`.
    pub title: Option<Box<Title>>,
    /// `numFmt`.
    pub num_fmt: Option<Box<NumFmt>>,
    /// `majorTickMark`.
    pub major_tick_mark: Option<Box<TickMark>>,
    /// `minorTickMark`.
    pub minor_tick_mark: Option<Box<TickMark>>,
    /// `tickLblPos`.
    pub tick_lbl_pos: Option<Box<TickLblPos>>,
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
    /// `txPr`.
    pub tx_pr: Option<Box<TextBody>>,
    /// `crossAx`.
    pub cross_ax: Option<AxisId>,
    /// `crosses`.
    pub crosses: Option<Box<Crosses>>,
    /// `crossesAt`.
    pub crosses_at: Option<Box<Double>>,
    /// `tickLblSkip`.
    pub tick_lbl_skip: Option<Box<Skip>>,
    /// `tickMarkSkip`.
    pub tick_mark_skip: Option<Box<Skip>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_ValAx`, with `c:EG_AxShared`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ValAx {
    /// `axId`.
    pub ax_id: Option<AxisId>,
    /// `scaling`.
    pub scaling: Option<Box<Scaling>>,
    /// `delete`.
    pub delete: Option<Box<Boolean>>,
    /// `axPos`.
    pub ax_pos: Option<Box<AxPos>>,
    /// `majorGridlines`.
    pub major_gridlines: Option<Box<ChartLines>>,
    /// `minorGridlines`.
    pub minor_gridlines: Option<Box<ChartLines>>,
    /// `title`.
    pub title: Option<Box<Title>>,
    /// `numFmt`.
    pub num_fmt: Option<Box<NumFmt>>,
    /// `majorTickMark`.
    pub major_tick_mark: Option<Box<TickMark>>,
    /// `minorTickMark`.
    pub minor_tick_mark: Option<Box<TickMark>>,
    /// `tickLblPos`.
    pub tick_lbl_pos: Option<Box<TickLblPos>>,
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
    /// `txPr`.
    pub tx_pr: Option<Box<TextBody>>,
    /// `crossAx`.
    pub cross_ax: Option<AxisId>,
    /// `crosses`.
    pub crosses: Option<Box<Crosses>>,
    /// `crossesAt`.
    pub crosses_at: Option<Box<Double>>,
    /// `crossBetween`.
    pub cross_between: Option<Box<CrossBetween>>,
    /// `majorUnit`.
    pub major_unit: Option<Box<AxisUnit>>,
    /// `minorUnit`.
    pub minor_unit: Option<Box<AxisUnit>>,
    /// `dispUnits`.
    pub disp_units: Option<Box<DispUnits>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_PlotArea`: one of its repeated choice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlotAreaCharts {
    /// `areaChart`.
    AreaChart(Box<AreaChart>),
    /// `area3DChart`.
    Area3DChart(Box<Area3DChart>),
    /// `lineChart`.
    LineChart(Box<LineChart>),
    /// `line3DChart`.
    Line3DChart(Box<Line3DChart>),
    /// `stockChart`.
    StockChart(Box<StockChart>),
    /// `radarChart`.
    RadarChart(Box<RadarChart>),
    /// `scatterChart`.
    ScatterChart(Box<ScatterChart>),
    /// `pieChart`.
    PieChart(Box<PieChart>),
    /// `pie3DChart`.
    Pie3DChart(Box<Pie3DChart>),
    /// `doughnutChart`.
    DoughnutChart(Box<DoughnutChart>),
    /// `barChart`.
    BarChart(Box<BarChart>),
    /// `bar3DChart`.
    Bar3DChart(Box<Bar3DChart>),
    /// `ofPieChart`.
    OfPieChart(Box<OfPieChart>),
    /// `surfaceChart`.
    SurfaceChart(Box<SurfaceChart>),
    /// `surface3DChart`.
    Surface3DChart(Box<Surface3DChart>),
    /// `bubbleChart`.
    BubbleChart(Box<BubbleChart>),
}

/// `c:CT_PlotArea`: one of its repeated choice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlotAreaAxes {
    /// `valAx`.
    ValAx(Box<ValAx>),
    /// `catAx`.
    CatAx(Box<CatAx>),
    /// `dateAx`.
    DateAx(Box<DateAx>),
    /// `serAx`.
    SerAx(Box<SerAx>),
}

/// `c:CT_PlotArea`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlotArea {
    /// `layout`.
    pub layout: Option<Box<Layout>>,
    /// the repeated choice, in the order the file has it.
    pub charts: Vec<PlotAreaCharts>,
    /// the repeated choice, in the order the file has it.
    pub axes: Vec<PlotAreaAxes>,
    /// `dTable`.
    pub d_table: Option<Box<DTable>>,
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_PivotFmt`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PivotFmt {
    /// `idx`.
    pub idx: Option<Box<UnsignedInt>>,
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
    /// `txPr`.
    pub tx_pr: Option<Box<TextBody>>,
    /// `marker`.
    pub marker: Option<Box<Marker>>,
    /// `dLbl`.
    pub d_lbl: Option<Box<DLbl>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_PivotFmts`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PivotFmts {
    /// `pivotFmt`.
    pub pivot_fmt: Vec<PivotFmt>,
}

/// `c:CT_LegendPos`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LegendPos {
    /// `val`.
    pub val: Option<LegendPosValue>,
}

/// `c:CT_LegendEntry`, with `c:EG_LegendEntryData`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LegendEntry {
    /// `idx`.
    pub idx: Option<Box<UnsignedInt>>,
    /// `delete`.
    pub delete: Option<Box<Boolean>>,
    /// `txPr`.
    pub tx_pr: Option<Box<TextBody>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_Legend`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Legend {
    /// `legendPos`.
    pub legend_pos: Option<Box<LegendPos>>,
    /// `legendEntry`.
    pub legend_entry: Vec<LegendEntry>,
    /// `layout`.
    pub layout: Option<Box<Layout>>,
    /// `overlay`.
    pub overlay: Option<Box<Boolean>>,
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
    /// `txPr`.
    pub tx_pr: Option<Box<TextBody>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_DispBlanksAs`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DispBlanksAs {
    /// `val`.
    pub val: Option<DispBlanksAsValue>,
}

/// `c:CT_Chart`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Chart {
    /// `title`.
    pub title: Option<Box<Title>>,
    /// `autoTitleDeleted`.
    pub auto_title_deleted: Option<Box<Boolean>>,
    /// `pivotFmts`.
    pub pivot_fmts: Option<Box<PivotFmts>>,
    /// `view3D`.
    pub view3_d: Option<Box<View3D>>,
    /// `floor`.
    pub floor: Option<Box<Surface>>,
    /// `sideWall`.
    pub side_wall: Option<Box<Surface>>,
    /// `backWall`.
    pub back_wall: Option<Box<Surface>>,
    /// `plotArea`.
    pub plot_area: Option<Box<PlotArea>>,
    /// `legend`.
    pub legend: Option<Box<Legend>>,
    /// `plotVisOnly`.
    pub plot_vis_only: Option<Box<Boolean>>,
    /// `dispBlanksAs`.
    pub disp_blanks_as: Option<Box<DispBlanksAs>>,
    /// `showDLblsOverMax`.
    pub show_d_lbls_over_max: Option<Box<Boolean>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
}

/// `c:CT_Style`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Style {
    /// `val`.
    pub val: Option<u8>,
}

/// `c:CT_PivotSource`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PivotSource {
    /// `name`.
    pub name: Option<String>,
    /// `fmtId`.
    pub fmt_id: Option<Box<UnsignedInt>>,
    /// `extLst`.
    pub ext_lst: Vec<ExtensionList>,
}

/// `c:CT_Protection`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Protection {
    /// `chartObject`.
    pub chart_object: Option<Box<Boolean>>,
    /// `data`.
    pub data: Option<Box<Boolean>>,
    /// `formatting`.
    pub formatting: Option<Box<Boolean>>,
    /// `selection`.
    pub selection: Option<Box<Boolean>>,
    /// `userInterface`.
    pub user_interface: Option<Box<Boolean>>,
}

/// `c:CT_HeaderFooter`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HeaderFooter {
    /// `alignWithMargins`.
    pub align_with_margins: Option<bool>,
    /// `differentOddEven`.
    pub different_odd_even: Option<bool>,
    /// `differentFirst`.
    pub different_first: Option<bool>,
    /// `oddHeader`.
    pub odd_header: Option<String>,
    /// `oddFooter`.
    pub odd_footer: Option<String>,
    /// `evenHeader`.
    pub even_header: Option<String>,
    /// `evenFooter`.
    pub even_footer: Option<String>,
    /// `firstHeader`.
    pub first_header: Option<String>,
    /// `firstFooter`.
    pub first_footer: Option<String>,
}

/// `c:CT_PageMargins`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageMargins {
    /// `l`.
    pub l: Option<Float64>,
    /// `r`.
    pub r: Option<Float64>,
    /// `t`.
    pub t: Option<Float64>,
    /// `b`.
    pub b: Option<Float64>,
    /// `header`.
    pub header: Option<Float64>,
    /// `footer`.
    pub footer: Option<Float64>,
}

/// `c:CT_ExternalData`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExternalData {
    /// `id`.
    pub id: Option<String>,
    /// `autoUpdate`.
    pub auto_update: Option<Box<Boolean>>,
}

/// `c:CT_PageSetup`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageSetup {
    /// `paperSize`.
    pub paper_size: Option<u32>,
    /// `paperHeight`.
    pub paper_height: Option<String>,
    /// `paperWidth`.
    pub paper_width: Option<String>,
    /// `firstPageNumber`.
    pub first_page_number: Option<u32>,
    /// `orientation`.
    pub orientation: Option<PageSetupOrientationValue>,
    /// `blackAndWhite`.
    pub black_and_white: Option<bool>,
    /// `draft`.
    pub draft: Option<bool>,
    /// `useFirstPageNumber`.
    pub use_first_page_number: Option<bool>,
    /// `horizontalDpi`.
    pub horizontal_dpi: Option<i32>,
    /// `verticalDpi`.
    pub vertical_dpi: Option<i32>,
    /// `copies`.
    pub copies: Option<u32>,
}

/// `c:CT_PrintSettings`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PrintSettings {
    /// `headerFooter`.
    pub header_footer: Option<Box<HeaderFooter>>,
    /// `pageMargins`.
    pub page_margins: Option<Box<PageMargins>>,
    /// `pageSetup`.
    pub page_setup: Option<Box<PageSetup>>,
    /// `legacyDrawingHF`.
    pub legacy_drawing_hf: Option<Box<RelId>>,
}

/// `c:CT_ChartSpace`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChartSpace {
    /// `date1904`.
    pub date1904: Option<Box<Boolean>>,
    /// `lang`.
    pub lang: Option<Box<TextLanguageID>>,
    /// `roundedCorners`.
    pub rounded_corners: Option<Box<Boolean>>,
    /// `style`.
    pub style: Option<Box<Style>>,
    /// `clrMapOvr`.
    pub clr_map_ovr: Option<Retained>,
    /// `pivotSource`.
    pub pivot_source: Option<Box<PivotSource>>,
    /// `protection`.
    pub protection: Option<Box<Protection>>,
    /// `chart`.
    pub chart: Option<Box<Chart>>,
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProperties>>,
    /// `txPr`.
    pub tx_pr: Option<Box<TextBody>>,
    /// `externalData`.
    pub external_data: Option<Box<ExternalData>>,
    /// `printSettings`.
    pub print_settings: Option<Box<PrintSettings>>,
    /// `userShapes`.
    pub user_shapes: Option<Box<RelId>>,
    /// `extLst`.
    pub ext_lst: Option<Box<ExtensionList>>,
    /// `mc:AlternateContent` holding `c14:style`, with `c:style` as its fallback, as PowerPoint writes it.
    pub alternate_style: Option<super::AlternateStyle>,
}

