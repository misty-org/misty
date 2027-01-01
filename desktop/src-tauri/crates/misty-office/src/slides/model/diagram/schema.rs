// Generated once from the schema by a tool that is not in this repository. Edit by hand, with care.
//! `diagram`: every type of its schema, as plain typed values.

use crate::slides::model::color::Color;
use crate::slides::model::d3::{Scene3D, Shape3D};
use crate::slides::model::diagram::{
    DrawingIdentity, Extensions, Formatting, NvGroupProps, NvShapeProps, ShapeProps, XmlList,
};
use crate::slides::model::properties::Float64;
use crate::slides::model::properties::token_enum;
use crate::slides::model::shape::Transform;
use crate::slides::model::text::{Text3D, TextBody, TextListStyle};
use crate::slides::model::theme::ShapeStyle;

token_enum!(
    ClrAppMethod {
        Span = "span",
        Cycle = "cycle",
        Repeat = "repeat",
    }
);

token_enum!(
    HueDir {
        Cw = "cw",
        Ccw = "ccw",
    }
);

token_enum!(
    PtType {
        Node = "node",
        Asst = "asst",
        Doc = "doc",
        Pres = "pres",
        ParTrans = "parTrans",
        SibTrans = "sibTrans",
    }
);

token_enum!(
    CxnType {
        ParOf = "parOf",
        PresOf = "presOf",
        PresParOf = "presParOf",
        UnknownRelationship = "unknownRelationship",
    }
);

token_enum!(
    DirectionKind {
        Norm = "norm",
        Rev = "rev",
    }
);

token_enum!(
    HierBranchStyleKind {
        L = "l",
        R = "r",
        Hang = "hang",
        Std = "std",
        Init = "init",
    }
);

token_enum!(
    AnimOneStr {
        None = "none",
        One = "one",
        Branch = "branch",
    }
);

token_enum!(
    AnimLvlStr {
        None = "none",
        Lvl = "lvl",
        Ctr = "ctr",
    }
);

token_enum!(
    ResizeHandlesStr {
        Exact = "exact",
        Rel = "rel",
    }
);

token_enum!(
    AlgorithmType {
        Composite = "composite",
        Conn = "conn",
        Cycle = "cycle",
        HierChild = "hierChild",
        HierRoot = "hierRoot",
        Pyra = "pyra",
        Lin = "lin",
        Sp = "sp",
        Tx = "tx",
        Snake = "snake",
    }
);

token_enum!(
    AxisType {
        SelfValue = "self",
        Ch = "ch",
        Des = "des",
        DesOrSelf = "desOrSelf",
        Par = "par",
        Ancst = "ancst",
        AncstOrSelf = "ancstOrSelf",
        FollowSib = "followSib",
        PrecedSib = "precedSib",
        Follow = "follow",
        Preced = "preced",
        Root = "root",
        None = "none",
    }
);

token_enum!(
    BoolOperator {
        None = "none",
        Equ = "equ",
        Gte = "gte",
        Lte = "lte",
    }
);

token_enum!(
    ChildOrderType {
        B = "b",
        T = "t",
    }
);

token_enum!(
    ConstraintType {
        None = "none",
        AlignOff = "alignOff",
        BegMarg = "begMarg",
        BendDist = "bendDist",
        BegPad = "begPad",
        B = "b",
        BMarg = "bMarg",
        BOff = "bOff",
        CtrX = "ctrX",
        CtrXOff = "ctrXOff",
        CtrY = "ctrY",
        CtrYOff = "ctrYOff",
        ConnDist = "connDist",
        Diam = "diam",
        EndMarg = "endMarg",
        EndPad = "endPad",
        H = "h",
        HArH = "hArH",
        HOff = "hOff",
        L = "l",
        LMarg = "lMarg",
        LOff = "lOff",
        R = "r",
        RMarg = "rMarg",
        ROff = "rOff",
        PrimFontSz = "primFontSz",
        PyraAcctRatio = "pyraAcctRatio",
        SecFontSz = "secFontSz",
        SibSp = "sibSp",
        SecSibSp = "secSibSp",
        Sp = "sp",
        StemThick = "stemThick",
        T = "t",
        TMarg = "tMarg",
        TOff = "tOff",
        UserA = "userA",
        UserB = "userB",
        UserC = "userC",
        UserD = "userD",
        UserE = "userE",
        UserF = "userF",
        UserG = "userG",
        UserH = "userH",
        UserI = "userI",
        UserJ = "userJ",
        UserK = "userK",
        UserL = "userL",
        UserM = "userM",
        UserN = "userN",
        UserO = "userO",
        UserP = "userP",
        UserQ = "userQ",
        UserR = "userR",
        UserS = "userS",
        UserT = "userT",
        UserU = "userU",
        UserV = "userV",
        UserW = "userW",
        UserX = "userX",
        UserY = "userY",
        UserZ = "userZ",
        W = "w",
        WArH = "wArH",
        WOff = "wOff",
    }
);

token_enum!(
    ConstraintRelationship {
        SelfValue = "self",
        Ch = "ch",
        Des = "des",
    }
);

token_enum!(
    ElementType {
        All = "all",
        Doc = "doc",
        Node = "node",
        Norm = "norm",
        NonNorm = "nonNorm",
        Asst = "asst",
        NonAsst = "nonAsst",
        ParTrans = "parTrans",
        Pres = "pres",
        SibTrans = "sibTrans",
    }
);

token_enum!(
    ParameterId {
        HorzAlign = "horzAlign",
        VertAlign = "vertAlign",
        ChDir = "chDir",
        ChAlign = "chAlign",
        SecChAlign = "secChAlign",
        LinDir = "linDir",
        SecLinDir = "secLinDir",
        StElem = "stElem",
        BendPt = "bendPt",
        ConnRout = "connRout",
        BegSty = "begSty",
        EndSty = "endSty",
        Dim = "dim",
        RotPath = "rotPath",
        CtrShpMap = "ctrShpMap",
        NodeHorzAlign = "nodeHorzAlign",
        NodeVertAlign = "nodeVertAlign",
        Fallback = "fallback",
        TxDir = "txDir",
        PyraAcctPos = "pyraAcctPos",
        PyraAcctTxMar = "pyraAcctTxMar",
        TxBlDir = "txBlDir",
        TxAnchorHorz = "txAnchorHorz",
        TxAnchorVert = "txAnchorVert",
        TxAnchorHorzCh = "txAnchorHorzCh",
        TxAnchorVertCh = "txAnchorVertCh",
        ParTxLTRAlign = "parTxLTRAlign",
        ParTxRTLAlign = "parTxRTLAlign",
        ShpTxLTRAlignCh = "shpTxLTRAlignCh",
        ShpTxRTLAlignCh = "shpTxRTLAlignCh",
        AutoTxRot = "autoTxRot",
        GrDir = "grDir",
        FlowDir = "flowDir",
        ContDir = "contDir",
        Bkpt = "bkpt",
        Off = "off",
        HierAlign = "hierAlign",
        BkPtFixedVal = "bkPtFixedVal",
        StBulletLvl = "stBulletLvl",
        StAng = "stAng",
        SpanAng = "spanAng",
        Ar = "ar",
        LnSpPar = "lnSpPar",
        LnSpAfParP = "lnSpAfParP",
        LnSpCh = "lnSpCh",
        LnSpAfChP = "lnSpAfChP",
        RtShortDist = "rtShortDist",
        AlignTx = "alignTx",
        PyraLvlNode = "pyraLvlNode",
        PyraAcctBkgdNode = "pyraAcctBkgdNode",
        PyraAcctTxNode = "pyraAcctTxNode",
        SrcNode = "srcNode",
        DstNode = "dstNode",
        BegPts = "begPts",
        EndPts = "endPts",
    }
);

token_enum!(
    FunctionType {
        Cnt = "cnt",
        Pos = "pos",
        RevPos = "revPos",
        PosEven = "posEven",
        PosOdd = "posOdd",
        Var = "var",
        Depth = "depth",
        MaxDepth = "maxDepth",
    }
);

token_enum!(
    FunctionOperator {
        Equ = "equ",
        Neq = "neq",
        Gt = "gt",
        Lt = "lt",
        Gte = "gte",
        Lte = "lte",
    }
);

token_enum!(
    DiagramHorizontalAlignment {
        L = "l",
        Ctr = "ctr",
        R = "r",
        None = "none",
    }
);

token_enum!(
    VerticalAlignment {
        T = "t",
        Mid = "mid",
        B = "b",
        None = "none",
    }
);

token_enum!(
    ChildDirection {
        Horz = "horz",
        Vert = "vert",
    }
);

token_enum!(
    ChildAlignment {
        T = "t",
        B = "b",
        L = "l",
        R = "r",
    }
);

token_enum!(
    SecondaryChildAlignment {
        None = "none",
        T = "t",
        B = "b",
        L = "l",
        R = "r",
    }
);

token_enum!(
    LinearDirection {
        FromL = "fromL",
        FromR = "fromR",
        FromT = "fromT",
        FromB = "fromB",
    }
);

token_enum!(
    SecondaryLinearDirection {
        None = "none",
        FromL = "fromL",
        FromR = "fromR",
        FromT = "fromT",
        FromB = "fromB",
    }
);

token_enum!(
    StartingElement {
        Node = "node",
        Trans = "trans",
    }
);

token_enum!(
    RotationPath {
        None = "none",
        AlongPath = "alongPath",
    }
);

token_enum!(
    CenterShapeMapping {
        None = "none",
        FNode = "fNode",
    }
);

token_enum!(
    BendPoint {
        Beg = "beg",
        Def = "def",
        End = "end",
    }
);

token_enum!(
    ConnectorRouting {
        Stra = "stra",
        Bend = "bend",
        Curve = "curve",
        LongCurve = "longCurve",
    }
);

token_enum!(
    ArrowheadStyle {
        Auto = "auto",
        Arr = "arr",
        NoArr = "noArr",
    }
);

token_enum!(
    ConnectorDimension {
        V1D = "1D",
        V2D = "2D",
        Cust = "cust",
    }
);

token_enum!(
    ConnectorPoint {
        Auto = "auto",
        BCtr = "bCtr",
        Ctr = "ctr",
        MidL = "midL",
        MidR = "midR",
        TCtr = "tCtr",
        BL = "bL",
        BR = "bR",
        TL = "tL",
        TR = "tR",
        Radial = "radial",
    }
);

token_enum!(
    NodeHorizontalAlignment {
        L = "l",
        Ctr = "ctr",
        R = "r",
    }
);

token_enum!(
    NodeVerticalAlignment {
        T = "t",
        Mid = "mid",
        B = "b",
    }
);

token_enum!(
    FallbackDimension {
        V1D = "1D",
        V2D = "2D",
    }
);

token_enum!(
    TextDirection {
        FromT = "fromT",
        FromB = "fromB",
    }
);

token_enum!(
    PyramidAccentPosition {
        Bef = "bef",
        Aft = "aft",
    }
);

token_enum!(
    PyramidAccentTextMargin {
        Step = "step",
        Stack = "stack",
    }
);

token_enum!(
    TextBlockDirection {
        Horz = "horz",
        Vert = "vert",
    }
);

token_enum!(
    TextAnchorHorizontal {
        None = "none",
        Ctr = "ctr",
    }
);

token_enum!(
    TextAnchorVertical {
        T = "t",
        Mid = "mid",
        B = "b",
    }
);

token_enum!(
    DiagramTextAlignment {
        L = "l",
        Ctr = "ctr",
        R = "r",
    }
);

token_enum!(
    AutoTextRotation {
        None = "none",
        Upr = "upr",
        Grav = "grav",
    }
);

token_enum!(
    GrowDirection {
        TL = "tL",
        TR = "tR",
        BL = "bL",
        BR = "bR",
    }
);

token_enum!(
    FlowDirection {
        Row = "row",
        Col = "col",
    }
);

token_enum!(
    ContinueDirection {
        RevDir = "revDir",
        SameDir = "sameDir",
    }
);

token_enum!(
    Breakpoint {
        EndCnv = "endCnv",
        Bal = "bal",
        Fixed = "fixed",
    }
);

token_enum!(
    Offset {
        Ctr = "ctr",
        Off = "off",
    }
);

token_enum!(
    HierarchyAlignment {
        TL = "tL",
        TR = "tR",
        TCtrCh = "tCtrCh",
        TCtrDes = "tCtrDes",
        BL = "bL",
        BR = "bR",
        BCtrCh = "bCtrCh",
        BCtrDes = "bCtrDes",
        LT = "lT",
        LB = "lB",
        LCtrCh = "lCtrCh",
        LCtrDes = "lCtrDes",
        RT = "rT",
        RB = "rB",
        RCtrCh = "rCtrCh",
        RCtrDes = "rCtrDes",
    }
);

token_enum!(
    VariableType {
        None = "none",
        OrgChart = "orgChart",
        ChMax = "chMax",
        ChPref = "chPref",
        BulEnabled = "bulEnabled",
        Dir = "dir",
        HierBranch = "hierBranch",
        AnimOne = "animOne",
        AnimLvl = "animLvl",
        ResizeHandles = "resizeHandles",
    }
);

token_enum!(
    OutputShapeType {
        None = "none",
        Conn = "conn",
    }
);

token_enum!(
    Dgm1611STorageType {
        SibTrans = "sibTrans",
        ParTrans = "parTrans",
    }
);

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CTName {
    pub lang: Option<String>,
    pub val: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CTDescription {
    pub lang: Option<String>,
    pub val: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CTCategory {
    pub type_: Option<String>,
    pub pri: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CTCategories {
    pub items: Vec<CTCategoriesItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CTCategoriesItem {
    Cat(Box<CTCategory>),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Colors {
    pub meth: Option<ClrAppMethod>,
    pub hue_dir: Option<HueDir>,
    pub colors: Vec<Color>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CTStyleLabel {
    pub name: Option<String>,
    pub fill_clr_lst: Option<Box<Colors>>,
    pub lin_clr_lst: Option<Box<Colors>>,
    pub effect_clr_lst: Option<Box<Colors>>,
    pub tx_lin_clr_lst: Option<Box<Colors>>,
    pub tx_fill_clr_lst: Option<Box<Colors>>,
    pub tx_effect_clr_lst: Option<Box<Colors>>,
    pub ext_lst: Option<Box<Extensions>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ColorTransform {
    pub unique_id: Option<String>,
    pub min_ver: Option<String>,
    pub title: Vec<CTName>,
    pub desc: Vec<CTDescription>,
    pub cat_lst: Option<Box<CTCategories>>,
    pub style_lbl: Vec<CTStyleLabel>,
    pub ext_lst: Option<Box<Extensions>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ColorTransformHeader {
    pub unique_id: Option<String>,
    pub min_ver: Option<String>,
    pub res_id: Option<i32>,
    pub title: Vec<CTName>,
    pub desc: Vec<CTDescription>,
    pub cat_lst: Option<Box<CTCategories>>,
    pub ext_lst: Option<Box<Extensions>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ColorTransformHeaderLst {
    pub colors_def_hdr: Vec<ColorTransformHeader>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pt {
    pub model_id: Option<String>,
    pub type_: Option<PtType>,
    pub cxn_id: Option<String>,
    pub pr_set: Option<Box<ElemPropSet>>,
    pub sp_pr: Option<Box<ShapeProps>>,
    pub t: Option<Box<TextBody>>,
    pub ext_lst: Option<Box<Extensions>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PtList {
    pub pt: Vec<Pt>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cxn {
    pub model_id: Option<String>,
    pub type_: Option<CxnType>,
    pub src_id: Option<String>,
    pub dest_id: Option<String>,
    pub src_ord: Option<u32>,
    pub dest_ord: Option<u32>,
    pub par_trans_id: Option<String>,
    pub sib_trans_id: Option<String>,
    pub pres_id: Option<String>,
    pub ext_lst: Option<Box<Extensions>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CxnList {
    pub cxn: Vec<Cxn>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DataModel {
    pub pt_lst: Option<Box<PtList>>,
    pub cxn_lst: Option<Box<CxnList>>,
    pub bg: Option<Box<Formatting>>,
    pub whole: Option<Box<Formatting>>,
    pub ext_lst: Option<Box<Extensions>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Constraint {
    pub type_: Option<ConstraintType>,
    pub for_: Option<ConstraintRelationship>,
    pub for_name: Option<String>,
    pub pt_type: Option<ElementType>,
    pub ref_type: Option<ConstraintType>,
    pub ref_for: Option<ConstraintRelationship>,
    pub ref_for_name: Option<String>,
    pub ref_pt_type: Option<ElementType>,
    pub op: Option<BoolOperator>,
    pub val: Option<Float64>,
    pub fact: Option<Float64>,
    pub ext_lst: Option<Box<Extensions>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Constraints {
    pub constr: Vec<Constraint>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NumericRule {
    pub type_: Option<ConstraintType>,
    pub for_: Option<ConstraintRelationship>,
    pub for_name: Option<String>,
    pub pt_type: Option<ElementType>,
    pub val: Option<Float64>,
    pub fact: Option<Float64>,
    pub max: Option<Float64>,
    pub ext_lst: Option<Box<Extensions>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rules {
    pub rule: Vec<NumericRule>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PresentationOf {
    pub axis: Option<XmlList<AxisType>>,
    pub pt_type: Option<XmlList<ElementType>>,
    pub hide_last_trans: Option<XmlList<bool>>,
    pub st: Option<XmlList<i32>>,
    pub cnt: Option<XmlList<u32>>,
    pub step: Option<XmlList<i32>>,
    pub ext_lst: Option<Box<Extensions>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Adj {
    pub idx: Option<u32>,
    pub val: Option<Float64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AdjLst {
    pub adj: Vec<Adj>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Shape {
    pub rot: Option<Float64>,
    pub type_: Option<String>,
    pub blip: Option<String>,
    pub z_order_off: Option<i32>,
    pub hide_geom: Option<bool>,
    pub lk_tx_entry: Option<bool>,
    pub blip_phldr: Option<bool>,
    pub adj_lst: Option<Box<AdjLst>>,
    pub ext_lst: Option<Box<Extensions>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Parameter {
    pub type_: Option<ParameterId>,
    pub val: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Algorithm {
    pub type_: Option<AlgorithmType>,
    pub rev: Option<u32>,
    pub param: Vec<Parameter>,
    pub ext_lst: Option<Box<Extensions>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LayoutNode {
    pub name: Option<String>,
    pub style_lbl: Option<String>,
    pub ch_order: Option<ChildOrderType>,
    pub move_with: Option<String>,
    pub items: Vec<LayoutNodeItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LayoutNodeItem {
    Alg(Box<Algorithm>),
    Shape(Box<Shape>),
    PresOf(Box<PresentationOf>),
    ConstrLst(Box<Constraints>),
    RuleLst(Box<Rules>),
    VarLst(Box<LayoutVariablePropertySet>),
    ForEach(Box<ForEach>),
    LayoutNode(Box<LayoutNode>),
    Choose(Box<Choose>),
    ExtLst(Box<Extensions>),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ForEach {
    pub name: Option<String>,
    pub ref_: Option<String>,
    pub axis: Option<XmlList<AxisType>>,
    pub pt_type: Option<XmlList<ElementType>>,
    pub hide_last_trans: Option<XmlList<bool>>,
    pub st: Option<XmlList<i32>>,
    pub cnt: Option<XmlList<u32>>,
    pub step: Option<XmlList<i32>>,
    pub items: Vec<ForEachItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ForEachItem {
    Alg(Box<Algorithm>),
    Shape(Box<Shape>),
    PresOf(Box<PresentationOf>),
    ConstrLst(Box<Constraints>),
    RuleLst(Box<Rules>),
    ForEach(Box<ForEach>),
    LayoutNode(Box<LayoutNode>),
    Choose(Box<Choose>),
    ExtLst(Box<Extensions>),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct When {
    pub name: Option<String>,
    pub axis: Option<XmlList<AxisType>>,
    pub pt_type: Option<XmlList<ElementType>>,
    pub hide_last_trans: Option<XmlList<bool>>,
    pub st: Option<XmlList<i32>>,
    pub cnt: Option<XmlList<u32>>,
    pub step: Option<XmlList<i32>>,
    pub func: Option<FunctionType>,
    pub arg: Option<String>,
    pub op: Option<FunctionOperator>,
    pub val: Option<String>,
    pub items: Vec<WhenItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WhenItem {
    Alg(Box<Algorithm>),
    Shape(Box<Shape>),
    PresOf(Box<PresentationOf>),
    ConstrLst(Box<Constraints>),
    RuleLst(Box<Rules>),
    ForEach(Box<ForEach>),
    LayoutNode(Box<LayoutNode>),
    Choose(Box<Choose>),
    ExtLst(Box<Extensions>),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Otherwise {
    pub name: Option<String>,
    pub items: Vec<OtherwiseItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OtherwiseItem {
    Alg(Box<Algorithm>),
    Shape(Box<Shape>),
    PresOf(Box<PresentationOf>),
    ConstrLst(Box<Constraints>),
    RuleLst(Box<Rules>),
    ForEach(Box<ForEach>),
    LayoutNode(Box<LayoutNode>),
    Choose(Box<Choose>),
    ExtLst(Box<Extensions>),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Choose {
    pub name: Option<String>,
    pub if_: Vec<When>,
    pub else_: Option<Box<Otherwise>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SampleData {
    pub use_def: Option<bool>,
    pub data_model: Option<Box<DataModel>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Category {
    pub type_: Option<String>,
    pub pri: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Categories {
    pub cat: Vec<Category>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Name {
    pub lang: Option<String>,
    pub val: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Description {
    pub lang: Option<String>,
    pub val: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DiagramDefinition {
    pub unique_id: Option<String>,
    pub min_ver: Option<String>,
    pub def_style: Option<String>,
    pub title: Vec<Name>,
    pub desc: Vec<Description>,
    pub cat_lst: Option<Box<Categories>>,
    pub samp_data: Option<Box<SampleData>>,
    pub style_data: Option<Box<SampleData>>,
    pub clr_data: Option<Box<SampleData>>,
    pub layout_node: Option<Box<LayoutNode>>,
    pub ext_lst: Option<Box<Extensions>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DiagramDefinitionHeader {
    pub unique_id: Option<String>,
    pub min_ver: Option<String>,
    pub def_style: Option<String>,
    pub res_id: Option<i32>,
    pub title: Vec<Name>,
    pub desc: Vec<Description>,
    pub cat_lst: Option<Box<Categories>>,
    pub ext_lst: Option<Box<Extensions>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DiagramDefinitionHeaderLst {
    pub layout_def_hdr: Vec<DiagramDefinitionHeader>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RelIds {
    pub dm: Option<String>,
    pub lo: Option<String>,
    pub qs: Option<String>,
    pub cs: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ElemPropSet {
    pub pres_assoc_id: Option<String>,
    pub pres_name: Option<String>,
    pub pres_style_lbl: Option<String>,
    pub pres_style_idx: Option<i32>,
    pub pres_style_cnt: Option<i32>,
    pub lo_type_id: Option<String>,
    pub lo_cat_id: Option<String>,
    pub qs_type_id: Option<String>,
    pub qs_cat_id: Option<String>,
    pub cs_type_id: Option<String>,
    pub cs_cat_id: Option<String>,
    pub coherent3_d_off: Option<bool>,
    pub phldr_t: Option<String>,
    pub phldr: Option<bool>,
    pub cust_ang: Option<i32>,
    pub cust_flip_vert: Option<bool>,
    pub cust_flip_hor: Option<bool>,
    pub cust_sz_x: Option<i32>,
    pub cust_sz_y: Option<i32>,
    pub cust_scale_x: Option<String>,
    pub cust_scale_y: Option<String>,
    pub cust_t: Option<bool>,
    pub cust_lin_fact_x: Option<String>,
    pub cust_lin_fact_y: Option<String>,
    pub cust_lin_fact_neighbor_x: Option<String>,
    pub cust_lin_fact_neighbor_y: Option<String>,
    pub cust_rad_scale_rad: Option<String>,
    pub cust_rad_scale_inc: Option<String>,
    pub pres_layout_vars: Option<Box<LayoutVariablePropertySet>>,
    pub style: Option<Box<ShapeStyle>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OrgChart {
    pub val: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChildMax {
    pub val: Option<i32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChildPref {
    pub val: Option<i32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BulletEnabled {
    pub val: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Direction {
    pub val: Option<DirectionKind>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HierBranchStyle {
    pub val: Option<HierBranchStyleKind>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AnimOne {
    pub val: Option<AnimOneStr>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AnimLvl {
    pub val: Option<AnimLvlStr>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResizeHandles {
    pub val: Option<ResizeHandlesStr>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LayoutVariablePropertySet {
    pub org_chart: Option<Box<OrgChart>>,
    pub ch_max: Option<Box<ChildMax>>,
    pub ch_pref: Option<Box<ChildPref>>,
    pub bullet_enabled: Option<Box<BulletEnabled>>,
    pub dir: Option<Box<Direction>>,
    pub hier_branch: Option<Box<HierBranchStyle>>,
    pub anim_one: Option<Box<AnimOne>>,
    pub anim_lvl: Option<Box<AnimLvl>>,
    pub resize_handles: Option<Box<ResizeHandles>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SDName {
    pub lang: Option<String>,
    pub val: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SDDescription {
    pub lang: Option<String>,
    pub val: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SDCategory {
    pub type_: Option<String>,
    pub pri: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SDCategories {
    pub items: Vec<SDCategoriesItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SDCategoriesItem {
    Cat(Box<SDCategory>),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextProps {
    pub text3d: Option<Text3D>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StyleLabel {
    pub name: Option<String>,
    pub scene3d: Option<Box<Scene3D>>,
    pub sp3d: Option<Box<Shape3D>>,
    pub tx_pr: Option<Box<TextProps>>,
    pub style: Option<Box<ShapeStyle>>,
    pub ext_lst: Option<Box<Extensions>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StyleDefinition {
    pub unique_id: Option<String>,
    pub min_ver: Option<String>,
    pub title: Vec<SDName>,
    pub desc: Vec<SDDescription>,
    pub cat_lst: Option<Box<SDCategories>>,
    pub scene3d: Option<Box<Scene3D>>,
    pub style_lbl: Vec<StyleLabel>,
    pub ext_lst: Option<Box<Extensions>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StyleDefinitionHeader {
    pub unique_id: Option<String>,
    pub min_ver: Option<String>,
    pub res_id: Option<i32>,
    pub title: Vec<SDName>,
    pub desc: Vec<SDDescription>,
    pub cat_lst: Option<Box<SDCategories>>,
    pub ext_lst: Option<Box<Extensions>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StyleDefinitionHeaderLst {
    pub style_def_hdr: Vec<StyleDefinitionHeader>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DspShapeNonVisual {
    pub c_nv_pr: Option<Box<DrawingIdentity>>,
    pub c_nv_sp_pr: Option<Box<NvShapeProps>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DspShape {
    pub model_id: Option<String>,
    pub nv_sp_pr: Option<Box<DspShapeNonVisual>>,
    pub sp_pr: Option<Box<ShapeProps>>,
    pub style: Option<Box<ShapeStyle>>,
    pub tx_body: Option<Box<TextBody>>,
    pub tx_xfrm: Option<Box<Transform>>,
    pub ext_lst: Option<Box<Extensions>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DspGroupShapeNonVisual {
    pub c_nv_pr: Option<Box<DrawingIdentity>>,
    pub c_nv_grp_sp_pr: Option<Box<NvGroupProps>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DspGroupShape {
    pub nv_grp_sp_pr: Option<Box<DspGroupShapeNonVisual>>,
    pub grp_sp_pr: Option<Box<ShapeProps>>,
    pub ext_lst: Option<Box<Extensions>>,
    pub items: Vec<DspGroupShapeItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DspGroupShapeItem {
    Sp(Box<DspShape>),
    GrpSp(Box<DspGroupShape>),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DspDrawing {
    pub sp_tree: Option<Box<DspGroupShape>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DspDataModelExtBlock {
    pub rel_id: Option<String>,
    pub min_ver: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Dgm14Boolean {
    pub val: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Dgm1611DiagramAutoBullet {
    pub prefix: Option<String>,
    pub lead_zeros: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Dgm1611NumberDiagramInfo {
    pub lvl: Option<u32>,
    pub pt_type: Option<Dgm1611STorageType>,
    pub bu_pr: Option<Box<Dgm1611DiagramAutoBullet>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Dgm1611NumberDiagramInfoList {
    pub auto_bu_node_info: Vec<Dgm1611NumberDiagramInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Root {
    ColorsDef(Box<ColorTransform>),
    ColorsDefHdr(Box<ColorTransformHeader>),
    ColorsDefHdrLst(Box<ColorTransformHeaderLst>),
    DataModel(Box<DataModel>),
    LayoutDef(Box<DiagramDefinition>),
    LayoutDefHdr(Box<DiagramDefinitionHeader>),
    LayoutDefHdrLst(Box<DiagramDefinitionHeaderLst>),
    RelIds(Box<RelIds>),
    StyleDef(Box<StyleDefinition>),
    StyleDefHdr(Box<StyleDefinitionHeader>),
    StyleDefHdrLst(Box<StyleDefinitionHeaderLst>),
    DspDrawing(Box<DspDrawing>),
    DspDataModelExt(Box<DspDataModelExtBlock>),
    Dgm14CNvPr(Box<DrawingIdentity>),
    Dgm14RecolorImg(Box<Dgm14Boolean>),
    Dgm1611AutoBuNodeInfoLst(Box<Dgm1611NumberDiagramInfoList>),
    Dgm1612SpPr(Box<ShapeProps>),
    Dgm1612LstStyle(Box<TextListStyle>),
}
