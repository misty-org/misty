// Generated once from the schema by a tool that is not in this repository. Edit by hand, with care.
//! `diagram`: every type of its schema, as plain typed values.

use crate::color::Color;
use crate::d3::{Scene3D, Shape3D};
use crate::diagram::{
    DrawingIdentity, Extensions, Formatting, NvGroupProps, NvShapeProps, ShapeProps, XmlList,
};
use crate::properties::Float64;
use crate::properties::token_enum;
use crate::shape::Transform;
use crate::text::{Text3D, TextBody, TextListStyle};
use crate::theme::ShapeStyle;

token_enum!(
    /// `dgm:ST_ClrAppMethod`.
    ClrAppMethod {
        Span = "span",
        Cycle = "cycle",
        Repeat = "repeat",
    }
);

token_enum!(
    /// `dgm:ST_HueDir`.
    HueDir {
        Cw = "cw",
        Ccw = "ccw",
    }
);

token_enum!(
    /// `dgm:ST_PtType`.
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
    /// `dgm:ST_CxnType`.
    CxnType {
        ParOf = "parOf",
        PresOf = "presOf",
        PresParOf = "presParOf",
        UnknownRelationship = "unknownRelationship",
    }
);

token_enum!(
    /// `dgm:ST_Direction`.
    DirectionKind {
        Norm = "norm",
        Rev = "rev",
    }
);

token_enum!(
    /// `dgm:ST_HierBranchStyle`.
    HierBranchStyleKind {
        L = "l",
        R = "r",
        Hang = "hang",
        Std = "std",
        Init = "init",
    }
);

token_enum!(
    /// `dgm:ST_AnimOneStr`.
    AnimOneStr {
        None = "none",
        One = "one",
        Branch = "branch",
    }
);

token_enum!(
    /// `dgm:ST_AnimLvlStr`.
    AnimLvlStr {
        None = "none",
        Lvl = "lvl",
        Ctr = "ctr",
    }
);

token_enum!(
    /// `dgm:ST_ResizeHandlesStr`.
    ResizeHandlesStr {
        Exact = "exact",
        Rel = "rel",
    }
);

token_enum!(
    /// `dgm:ST_AlgorithmType`.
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
    /// `dgm:ST_AxisType`.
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
    /// `dgm:ST_BoolOperator`.
    BoolOperator {
        None = "none",
        Equ = "equ",
        Gte = "gte",
        Lte = "lte",
    }
);

token_enum!(
    /// `dgm:ST_ChildOrderType`.
    ChildOrderType {
        B = "b",
        T = "t",
    }
);

token_enum!(
    /// `dgm:ST_ConstraintType`.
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
    /// `dgm:ST_ConstraintRelationship`.
    ConstraintRelationship {
        SelfValue = "self",
        Ch = "ch",
        Des = "des",
    }
);

token_enum!(
    /// `dgm:ST_ElementType`.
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
    /// `dgm:ST_ParameterId`.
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
    /// `dgm:ST_FunctionType`.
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
    /// `dgm:ST_FunctionOperator`.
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
    /// `dgm:ST_DiagramHorizontalAlignment`.
    DiagramHorizontalAlignment {
        L = "l",
        Ctr = "ctr",
        R = "r",
        None = "none",
    }
);

token_enum!(
    /// `dgm:ST_VerticalAlignment`.
    VerticalAlignment {
        T = "t",
        Mid = "mid",
        B = "b",
        None = "none",
    }
);

token_enum!(
    /// `dgm:ST_ChildDirection`.
    ChildDirection {
        Horz = "horz",
        Vert = "vert",
    }
);

token_enum!(
    /// `dgm:ST_ChildAlignment`.
    ChildAlignment {
        T = "t",
        B = "b",
        L = "l",
        R = "r",
    }
);

token_enum!(
    /// `dgm:ST_SecondaryChildAlignment`.
    SecondaryChildAlignment {
        None = "none",
        T = "t",
        B = "b",
        L = "l",
        R = "r",
    }
);

token_enum!(
    /// `dgm:ST_LinearDirection`.
    LinearDirection {
        FromL = "fromL",
        FromR = "fromR",
        FromT = "fromT",
        FromB = "fromB",
    }
);

token_enum!(
    /// `dgm:ST_SecondaryLinearDirection`.
    SecondaryLinearDirection {
        None = "none",
        FromL = "fromL",
        FromR = "fromR",
        FromT = "fromT",
        FromB = "fromB",
    }
);

token_enum!(
    /// `dgm:ST_StartingElement`.
    StartingElement {
        Node = "node",
        Trans = "trans",
    }
);

token_enum!(
    /// `dgm:ST_RotationPath`.
    RotationPath {
        None = "none",
        AlongPath = "alongPath",
    }
);

token_enum!(
    /// `dgm:ST_CenterShapeMapping`.
    CenterShapeMapping {
        None = "none",
        FNode = "fNode",
    }
);

token_enum!(
    /// `dgm:ST_BendPoint`.
    BendPoint {
        Beg = "beg",
        Def = "def",
        End = "end",
    }
);

token_enum!(
    /// `dgm:ST_ConnectorRouting`.
    ConnectorRouting {
        Stra = "stra",
        Bend = "bend",
        Curve = "curve",
        LongCurve = "longCurve",
    }
);

token_enum!(
    /// `dgm:ST_ArrowheadStyle`.
    ArrowheadStyle {
        Auto = "auto",
        Arr = "arr",
        NoArr = "noArr",
    }
);

token_enum!(
    /// `dgm:ST_ConnectorDimension`.
    ConnectorDimension {
        V1D = "1D",
        V2D = "2D",
        Cust = "cust",
    }
);

token_enum!(
    /// `dgm:ST_ConnectorPoint`.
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
    /// `dgm:ST_NodeHorizontalAlignment`.
    NodeHorizontalAlignment {
        L = "l",
        Ctr = "ctr",
        R = "r",
    }
);

token_enum!(
    /// `dgm:ST_NodeVerticalAlignment`.
    NodeVerticalAlignment {
        T = "t",
        Mid = "mid",
        B = "b",
    }
);

token_enum!(
    /// `dgm:ST_FallbackDimension`.
    FallbackDimension {
        V1D = "1D",
        V2D = "2D",
    }
);

token_enum!(
    /// `dgm:ST_TextDirection`.
    TextDirection {
        FromT = "fromT",
        FromB = "fromB",
    }
);

token_enum!(
    /// `dgm:ST_PyramidAccentPosition`.
    PyramidAccentPosition {
        Bef = "bef",
        Aft = "aft",
    }
);

token_enum!(
    /// `dgm:ST_PyramidAccentTextMargin`.
    PyramidAccentTextMargin {
        Step = "step",
        Stack = "stack",
    }
);

token_enum!(
    /// `dgm:ST_TextBlockDirection`.
    TextBlockDirection {
        Horz = "horz",
        Vert = "vert",
    }
);

token_enum!(
    /// `dgm:ST_TextAnchorHorizontal`.
    TextAnchorHorizontal {
        None = "none",
        Ctr = "ctr",
    }
);

token_enum!(
    /// `dgm:ST_TextAnchorVertical`.
    TextAnchorVertical {
        T = "t",
        Mid = "mid",
        B = "b",
    }
);

token_enum!(
    /// `dgm:ST_DiagramTextAlignment`.
    DiagramTextAlignment {
        L = "l",
        Ctr = "ctr",
        R = "r",
    }
);

token_enum!(
    /// `dgm:ST_AutoTextRotation`.
    AutoTextRotation {
        None = "none",
        Upr = "upr",
        Grav = "grav",
    }
);

token_enum!(
    /// `dgm:ST_GrowDirection`.
    GrowDirection {
        TL = "tL",
        TR = "tR",
        BL = "bL",
        BR = "bR",
    }
);

token_enum!(
    /// `dgm:ST_FlowDirection`.
    FlowDirection {
        Row = "row",
        Col = "col",
    }
);

token_enum!(
    /// `dgm:ST_ContinueDirection`.
    ContinueDirection {
        RevDir = "revDir",
        SameDir = "sameDir",
    }
);

token_enum!(
    /// `dgm:ST_Breakpoint`.
    Breakpoint {
        EndCnv = "endCnv",
        Bal = "bal",
        Fixed = "fixed",
    }
);

token_enum!(
    /// `dgm:ST_Offset`.
    Offset {
        Ctr = "ctr",
        Off = "off",
    }
);

token_enum!(
    /// `dgm:ST_HierarchyAlignment`.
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
    /// `dgm:ST_VariableType`.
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
    /// `dgm:ST_OutputShapeType`.
    OutputShapeType {
        None = "none",
        Conn = "conn",
    }
);

token_enum!(
    /// `dgm1611:ST_STorageType`.
    Dgm1611STorageType {
        SibTrans = "sibTrans",
        ParTrans = "parTrans",
    }
);

/// `dgm:CT_CTName`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CTName {
    /// `@lang`.
    pub lang: Option<String>,
    /// `@val`.
    pub val: Option<String>,
}

/// `dgm:CT_CTDescription`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CTDescription {
    /// `@lang`.
    pub lang: Option<String>,
    /// `@val`.
    pub val: Option<String>,
}

/// `dgm:CT_CTCategory`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CTCategory {
    /// `@type`.
    pub type_: Option<String>,
    /// `@pri`.
    pub pri: Option<u32>,
}

/// `dgm:CT_CTCategories`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CTCategories {
    /// The repeating choice, in file order.
    pub items: Vec<CTCategoriesItem>,
}

/// One child of `dgm:CT_CTCategories`'s repeating choice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CTCategoriesItem {
    /// `cat`.
    Cat(Box<CTCategory>),
}

/// `dgm:CT_Colors`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Colors {
    /// `@meth`.
    pub meth: Option<ClrAppMethod>,
    /// `@hueDir`.
    pub hue_dir: Option<HueDir>,
    /// `colors`, a group of another tier.
    pub colors: Vec<Color>,
}

/// `dgm:CT_CTStyleLabel`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CTStyleLabel {
    /// `@name`.
    pub name: Option<String>,
    /// `fillClrLst`.
    pub fill_clr_lst: Option<Box<Colors>>,
    /// `linClrLst`.
    pub lin_clr_lst: Option<Box<Colors>>,
    /// `effectClrLst`.
    pub effect_clr_lst: Option<Box<Colors>>,
    /// `txLinClrLst`.
    pub tx_lin_clr_lst: Option<Box<Colors>>,
    /// `txFillClrLst`.
    pub tx_fill_clr_lst: Option<Box<Colors>>,
    /// `txEffectClrLst`.
    pub tx_effect_clr_lst: Option<Box<Colors>>,
    /// `extLst`.
    pub ext_lst: Option<Box<Extensions>>,
}

/// `dgm:CT_ColorTransform`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ColorTransform {
    /// `@uniqueId`.
    pub unique_id: Option<String>,
    /// `@minVer`.
    pub min_ver: Option<String>,
    /// `title`.
    pub title: Vec<CTName>,
    /// `desc`.
    pub desc: Vec<CTDescription>,
    /// `catLst`.
    pub cat_lst: Option<Box<CTCategories>>,
    /// `styleLbl`.
    pub style_lbl: Vec<CTStyleLabel>,
    /// `extLst`.
    pub ext_lst: Option<Box<Extensions>>,
}

/// `dgm:CT_ColorTransformHeader`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ColorTransformHeader {
    /// `@uniqueId`.
    pub unique_id: Option<String>,
    /// `@minVer`.
    pub min_ver: Option<String>,
    /// `@resId`.
    pub res_id: Option<i32>,
    /// `title`.
    pub title: Vec<CTName>,
    /// `desc`.
    pub desc: Vec<CTDescription>,
    /// `catLst`.
    pub cat_lst: Option<Box<CTCategories>>,
    /// `extLst`.
    pub ext_lst: Option<Box<Extensions>>,
}

/// `dgm:CT_ColorTransformHeaderLst`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ColorTransformHeaderLst {
    /// `colorsDefHdr`.
    pub colors_def_hdr: Vec<ColorTransformHeader>,
}

/// `dgm:CT_Pt`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pt {
    /// `@modelId`.
    pub model_id: Option<String>,
    /// `@type`.
    pub type_: Option<PtType>,
    /// `@cxnId`.
    pub cxn_id: Option<String>,
    /// `prSet`.
    pub pr_set: Option<Box<ElemPropSet>>,
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProps>>,
    /// `t`.
    pub t: Option<Box<TextBody>>,
    /// `extLst`.
    pub ext_lst: Option<Box<Extensions>>,
}

/// `dgm:CT_PtList`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PtList {
    /// `pt`.
    pub pt: Vec<Pt>,
}

/// `dgm:CT_Cxn`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cxn {
    /// `@modelId`.
    pub model_id: Option<String>,
    /// `@type`.
    pub type_: Option<CxnType>,
    /// `@srcId`.
    pub src_id: Option<String>,
    /// `@destId`.
    pub dest_id: Option<String>,
    /// `@srcOrd`.
    pub src_ord: Option<u32>,
    /// `@destOrd`.
    pub dest_ord: Option<u32>,
    /// `@parTransId`.
    pub par_trans_id: Option<String>,
    /// `@sibTransId`.
    pub sib_trans_id: Option<String>,
    /// `@presId`.
    pub pres_id: Option<String>,
    /// `extLst`.
    pub ext_lst: Option<Box<Extensions>>,
}

/// `dgm:CT_CxnList`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CxnList {
    /// `cxn`.
    pub cxn: Vec<Cxn>,
}

/// `dgm:CT_DataModel`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DataModel {
    /// `ptLst`.
    pub pt_lst: Option<Box<PtList>>,
    /// `cxnLst`.
    pub cxn_lst: Option<Box<CxnList>>,
    /// `bg`.
    pub bg: Option<Box<Formatting>>,
    /// `whole`.
    pub whole: Option<Box<Formatting>>,
    /// `extLst`.
    pub ext_lst: Option<Box<Extensions>>,
}

/// `dgm:CT_Constraint`. Includes `AG_ConstraintAttributes`. Includes `AG_ConstraintRefAttributes`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Constraint {
    /// `@type`.
    pub type_: Option<ConstraintType>,
    /// `@for`.
    pub for_: Option<ConstraintRelationship>,
    /// `@forName`.
    pub for_name: Option<String>,
    /// `@ptType`.
    pub pt_type: Option<ElementType>,
    /// `@refType`.
    pub ref_type: Option<ConstraintType>,
    /// `@refFor`.
    pub ref_for: Option<ConstraintRelationship>,
    /// `@refForName`.
    pub ref_for_name: Option<String>,
    /// `@refPtType`.
    pub ref_pt_type: Option<ElementType>,
    /// `@op`.
    pub op: Option<BoolOperator>,
    /// `@val`.
    pub val: Option<Float64>,
    /// `@fact`.
    pub fact: Option<Float64>,
    /// `extLst`.
    pub ext_lst: Option<Box<Extensions>>,
}

/// `dgm:CT_Constraints`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Constraints {
    /// `constr`.
    pub constr: Vec<Constraint>,
}

/// `dgm:CT_NumericRule`. Includes `AG_ConstraintAttributes`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NumericRule {
    /// `@type`.
    pub type_: Option<ConstraintType>,
    /// `@for`.
    pub for_: Option<ConstraintRelationship>,
    /// `@forName`.
    pub for_name: Option<String>,
    /// `@ptType`.
    pub pt_type: Option<ElementType>,
    /// `@val`.
    pub val: Option<Float64>,
    /// `@fact`.
    pub fact: Option<Float64>,
    /// `@max`.
    pub max: Option<Float64>,
    /// `extLst`.
    pub ext_lst: Option<Box<Extensions>>,
}

/// `dgm:CT_Rules`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rules {
    /// `rule`.
    pub rule: Vec<NumericRule>,
}

/// `dgm:CT_PresentationOf`. Includes `AG_IteratorAttributes`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PresentationOf {
    /// `@axis`.
    pub axis: Option<XmlList<AxisType>>,
    /// `@ptType`.
    pub pt_type: Option<XmlList<ElementType>>,
    /// `@hideLastTrans`.
    pub hide_last_trans: Option<XmlList<bool>>,
    /// `@st`.
    pub st: Option<XmlList<i32>>,
    /// `@cnt`.
    pub cnt: Option<XmlList<u32>>,
    /// `@step`.
    pub step: Option<XmlList<i32>>,
    /// `extLst`.
    pub ext_lst: Option<Box<Extensions>>,
}

/// `dgm:CT_Adj`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Adj {
    /// `@idx`.
    pub idx: Option<u32>,
    /// `@val`.
    pub val: Option<Float64>,
}

/// `dgm:CT_AdjLst`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AdjLst {
    /// `adj`.
    pub adj: Vec<Adj>,
}

/// `dgm:CT_Shape`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Shape {
    /// `@rot`.
    pub rot: Option<Float64>,
    /// `@type`.
    pub type_: Option<String>,
    /// `@blip`.
    pub blip: Option<String>,
    /// `@zOrderOff`.
    pub z_order_off: Option<i32>,
    /// `@hideGeom`.
    pub hide_geom: Option<bool>,
    /// `@lkTxEntry`.
    pub lk_tx_entry: Option<bool>,
    /// `@blipPhldr`.
    pub blip_phldr: Option<bool>,
    /// `adjLst`.
    pub adj_lst: Option<Box<AdjLst>>,
    /// `extLst`.
    pub ext_lst: Option<Box<Extensions>>,
}

/// `dgm:CT_Parameter`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Parameter {
    /// `@type`.
    pub type_: Option<ParameterId>,
    /// `@val`.
    pub val: Option<String>,
}

/// `dgm:CT_Algorithm`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Algorithm {
    /// `@type`.
    pub type_: Option<AlgorithmType>,
    /// `@rev`.
    pub rev: Option<u32>,
    /// `param`.
    pub param: Vec<Parameter>,
    /// `extLst`.
    pub ext_lst: Option<Box<Extensions>>,
}

/// `dgm:CT_LayoutNode`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LayoutNode {
    /// `@name`.
    pub name: Option<String>,
    /// `@styleLbl`.
    pub style_lbl: Option<String>,
    /// `@chOrder`.
    pub ch_order: Option<ChildOrderType>,
    /// `@moveWith`.
    pub move_with: Option<String>,
    /// The repeating choice, in file order.
    pub items: Vec<LayoutNodeItem>,
}

/// One child of `dgm:CT_LayoutNode`'s repeating choice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LayoutNodeItem {
    /// `alg`.
    Alg(Box<Algorithm>),
    /// `shape`.
    Shape(Box<Shape>),
    /// `presOf`.
    PresOf(Box<PresentationOf>),
    /// `constrLst`.
    ConstrLst(Box<Constraints>),
    /// `ruleLst`.
    RuleLst(Box<Rules>),
    /// `varLst`.
    VarLst(Box<LayoutVariablePropertySet>),
    /// `forEach`.
    ForEach(Box<ForEach>),
    /// `layoutNode`.
    LayoutNode(Box<LayoutNode>),
    /// `choose`.
    Choose(Box<Choose>),
    /// `extLst`.
    ExtLst(Box<Extensions>),
}

/// `dgm:CT_ForEach`. Includes `AG_IteratorAttributes`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ForEach {
    /// `@name`.
    pub name: Option<String>,
    /// `@ref`.
    pub ref_: Option<String>,
    /// `@axis`.
    pub axis: Option<XmlList<AxisType>>,
    /// `@ptType`.
    pub pt_type: Option<XmlList<ElementType>>,
    /// `@hideLastTrans`.
    pub hide_last_trans: Option<XmlList<bool>>,
    /// `@st`.
    pub st: Option<XmlList<i32>>,
    /// `@cnt`.
    pub cnt: Option<XmlList<u32>>,
    /// `@step`.
    pub step: Option<XmlList<i32>>,
    /// The repeating choice, in file order.
    pub items: Vec<ForEachItem>,
}

/// One child of `dgm:CT_ForEach`'s repeating choice. Includes `AG_IteratorAttributes`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ForEachItem {
    /// `alg`.
    Alg(Box<Algorithm>),
    /// `shape`.
    Shape(Box<Shape>),
    /// `presOf`.
    PresOf(Box<PresentationOf>),
    /// `constrLst`.
    ConstrLst(Box<Constraints>),
    /// `ruleLst`.
    RuleLst(Box<Rules>),
    /// `forEach`.
    ForEach(Box<ForEach>),
    /// `layoutNode`.
    LayoutNode(Box<LayoutNode>),
    /// `choose`.
    Choose(Box<Choose>),
    /// `extLst`.
    ExtLst(Box<Extensions>),
}

/// `dgm:CT_When`. Includes `AG_IteratorAttributes`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct When {
    /// `@name`.
    pub name: Option<String>,
    /// `@axis`.
    pub axis: Option<XmlList<AxisType>>,
    /// `@ptType`.
    pub pt_type: Option<XmlList<ElementType>>,
    /// `@hideLastTrans`.
    pub hide_last_trans: Option<XmlList<bool>>,
    /// `@st`.
    pub st: Option<XmlList<i32>>,
    /// `@cnt`.
    pub cnt: Option<XmlList<u32>>,
    /// `@step`.
    pub step: Option<XmlList<i32>>,
    /// `@func`.
    pub func: Option<FunctionType>,
    /// `@arg`.
    pub arg: Option<String>,
    /// `@op`.
    pub op: Option<FunctionOperator>,
    /// `@val`.
    pub val: Option<String>,
    /// The repeating choice, in file order.
    pub items: Vec<WhenItem>,
}

/// One child of `dgm:CT_When`'s repeating choice. Includes `AG_IteratorAttributes`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WhenItem {
    /// `alg`.
    Alg(Box<Algorithm>),
    /// `shape`.
    Shape(Box<Shape>),
    /// `presOf`.
    PresOf(Box<PresentationOf>),
    /// `constrLst`.
    ConstrLst(Box<Constraints>),
    /// `ruleLst`.
    RuleLst(Box<Rules>),
    /// `forEach`.
    ForEach(Box<ForEach>),
    /// `layoutNode`.
    LayoutNode(Box<LayoutNode>),
    /// `choose`.
    Choose(Box<Choose>),
    /// `extLst`.
    ExtLst(Box<Extensions>),
}

/// `dgm:CT_Otherwise`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Otherwise {
    /// `@name`.
    pub name: Option<String>,
    /// The repeating choice, in file order.
    pub items: Vec<OtherwiseItem>,
}

/// One child of `dgm:CT_Otherwise`'s repeating choice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OtherwiseItem {
    /// `alg`.
    Alg(Box<Algorithm>),
    /// `shape`.
    Shape(Box<Shape>),
    /// `presOf`.
    PresOf(Box<PresentationOf>),
    /// `constrLst`.
    ConstrLst(Box<Constraints>),
    /// `ruleLst`.
    RuleLst(Box<Rules>),
    /// `forEach`.
    ForEach(Box<ForEach>),
    /// `layoutNode`.
    LayoutNode(Box<LayoutNode>),
    /// `choose`.
    Choose(Box<Choose>),
    /// `extLst`.
    ExtLst(Box<Extensions>),
}

/// `dgm:CT_Choose`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Choose {
    /// `@name`.
    pub name: Option<String>,
    /// `if`.
    pub if_: Vec<When>,
    /// `else`.
    pub else_: Option<Box<Otherwise>>,
}

/// `dgm:CT_SampleData`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SampleData {
    /// `@useDef`.
    pub use_def: Option<bool>,
    /// `dataModel`.
    pub data_model: Option<Box<DataModel>>,
}

/// `dgm:CT_Category`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Category {
    /// `@type`.
    pub type_: Option<String>,
    /// `@pri`.
    pub pri: Option<u32>,
}

/// `dgm:CT_Categories`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Categories {
    /// `cat`.
    pub cat: Vec<Category>,
}

/// `dgm:CT_Name`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Name {
    /// `@lang`.
    pub lang: Option<String>,
    /// `@val`.
    pub val: Option<String>,
}

/// `dgm:CT_Description`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Description {
    /// `@lang`.
    pub lang: Option<String>,
    /// `@val`.
    pub val: Option<String>,
}

/// `dgm:CT_DiagramDefinition`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DiagramDefinition {
    /// `@uniqueId`.
    pub unique_id: Option<String>,
    /// `@minVer`.
    pub min_ver: Option<String>,
    /// `@defStyle`.
    pub def_style: Option<String>,
    /// `title`.
    pub title: Vec<Name>,
    /// `desc`.
    pub desc: Vec<Description>,
    /// `catLst`.
    pub cat_lst: Option<Box<Categories>>,
    /// `sampData`.
    pub samp_data: Option<Box<SampleData>>,
    /// `styleData`.
    pub style_data: Option<Box<SampleData>>,
    /// `clrData`.
    pub clr_data: Option<Box<SampleData>>,
    /// `layoutNode`.
    pub layout_node: Option<Box<LayoutNode>>,
    /// `extLst`.
    pub ext_lst: Option<Box<Extensions>>,
}

/// `dgm:CT_DiagramDefinitionHeader`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DiagramDefinitionHeader {
    /// `@uniqueId`.
    pub unique_id: Option<String>,
    /// `@minVer`.
    pub min_ver: Option<String>,
    /// `@defStyle`.
    pub def_style: Option<String>,
    /// `@resId`.
    pub res_id: Option<i32>,
    /// `title`.
    pub title: Vec<Name>,
    /// `desc`.
    pub desc: Vec<Description>,
    /// `catLst`.
    pub cat_lst: Option<Box<Categories>>,
    /// `extLst`.
    pub ext_lst: Option<Box<Extensions>>,
}

/// `dgm:CT_DiagramDefinitionHeaderLst`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DiagramDefinitionHeaderLst {
    /// `layoutDefHdr`.
    pub layout_def_hdr: Vec<DiagramDefinitionHeader>,
}

/// `dgm:CT_RelIds`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RelIds {
    /// `@dm`.
    pub dm: Option<String>,
    /// `@lo`.
    pub lo: Option<String>,
    /// `@qs`.
    pub qs: Option<String>,
    /// `@cs`.
    pub cs: Option<String>,
}

/// `dgm:CT_ElemPropSet`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ElemPropSet {
    /// `@presAssocID`.
    pub pres_assoc_id: Option<String>,
    /// `@presName`.
    pub pres_name: Option<String>,
    /// `@presStyleLbl`.
    pub pres_style_lbl: Option<String>,
    /// `@presStyleIdx`.
    pub pres_style_idx: Option<i32>,
    /// `@presStyleCnt`.
    pub pres_style_cnt: Option<i32>,
    /// `@loTypeId`.
    pub lo_type_id: Option<String>,
    /// `@loCatId`.
    pub lo_cat_id: Option<String>,
    /// `@qsTypeId`.
    pub qs_type_id: Option<String>,
    /// `@qsCatId`.
    pub qs_cat_id: Option<String>,
    /// `@csTypeId`.
    pub cs_type_id: Option<String>,
    /// `@csCatId`.
    pub cs_cat_id: Option<String>,
    /// `@coherent3DOff`.
    pub coherent3_d_off: Option<bool>,
    /// `@phldrT`.
    pub phldr_t: Option<String>,
    /// `@phldr`.
    pub phldr: Option<bool>,
    /// `@custAng`.
    pub cust_ang: Option<i32>,
    /// `@custFlipVert`.
    pub cust_flip_vert: Option<bool>,
    /// `@custFlipHor`.
    pub cust_flip_hor: Option<bool>,
    /// `@custSzX`.
    pub cust_sz_x: Option<i32>,
    /// `@custSzY`.
    pub cust_sz_y: Option<i32>,
    /// `@custScaleX`.
    pub cust_scale_x: Option<String>,
    /// `@custScaleY`.
    pub cust_scale_y: Option<String>,
    /// `@custT`.
    pub cust_t: Option<bool>,
    /// `@custLinFactX`.
    pub cust_lin_fact_x: Option<String>,
    /// `@custLinFactY`.
    pub cust_lin_fact_y: Option<String>,
    /// `@custLinFactNeighborX`.
    pub cust_lin_fact_neighbor_x: Option<String>,
    /// `@custLinFactNeighborY`.
    pub cust_lin_fact_neighbor_y: Option<String>,
    /// `@custRadScaleRad`.
    pub cust_rad_scale_rad: Option<String>,
    /// `@custRadScaleInc`.
    pub cust_rad_scale_inc: Option<String>,
    /// `presLayoutVars`.
    pub pres_layout_vars: Option<Box<LayoutVariablePropertySet>>,
    /// `style`.
    pub style: Option<Box<ShapeStyle>>,
}

/// `dgm:CT_OrgChart`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OrgChart {
    /// `@val`.
    pub val: Option<bool>,
}

/// `dgm:CT_ChildMax`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChildMax {
    /// `@val`.
    pub val: Option<i32>,
}

/// `dgm:CT_ChildPref`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChildPref {
    /// `@val`.
    pub val: Option<i32>,
}

/// `dgm:CT_BulletEnabled`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BulletEnabled {
    /// `@val`.
    pub val: Option<bool>,
}

/// `dgm:CT_Direction`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Direction {
    /// `@val`.
    pub val: Option<DirectionKind>,
}

/// `dgm:CT_HierBranchStyle`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HierBranchStyle {
    /// `@val`.
    pub val: Option<HierBranchStyleKind>,
}

/// `dgm:CT_AnimOne`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AnimOne {
    /// `@val`.
    pub val: Option<AnimOneStr>,
}

/// `dgm:CT_AnimLvl`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AnimLvl {
    /// `@val`.
    pub val: Option<AnimLvlStr>,
}

/// `dgm:CT_ResizeHandles`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResizeHandles {
    /// `@val`.
    pub val: Option<ResizeHandlesStr>,
}

/// `dgm:CT_LayoutVariablePropertySet`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LayoutVariablePropertySet {
    /// `orgChart`.
    pub org_chart: Option<Box<OrgChart>>,
    /// `chMax`.
    pub ch_max: Option<Box<ChildMax>>,
    /// `chPref`.
    pub ch_pref: Option<Box<ChildPref>>,
    /// `bulletEnabled`.
    pub bullet_enabled: Option<Box<BulletEnabled>>,
    /// `dir`.
    pub dir: Option<Box<Direction>>,
    /// `hierBranch`.
    pub hier_branch: Option<Box<HierBranchStyle>>,
    /// `animOne`.
    pub anim_one: Option<Box<AnimOne>>,
    /// `animLvl`.
    pub anim_lvl: Option<Box<AnimLvl>>,
    /// `resizeHandles`.
    pub resize_handles: Option<Box<ResizeHandles>>,
}

/// `dgm:CT_SDName`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SDName {
    /// `@lang`.
    pub lang: Option<String>,
    /// `@val`.
    pub val: Option<String>,
}

/// `dgm:CT_SDDescription`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SDDescription {
    /// `@lang`.
    pub lang: Option<String>,
    /// `@val`.
    pub val: Option<String>,
}

/// `dgm:CT_SDCategory`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SDCategory {
    /// `@type`.
    pub type_: Option<String>,
    /// `@pri`.
    pub pri: Option<u32>,
}

/// `dgm:CT_SDCategories`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SDCategories {
    /// The repeating choice, in file order.
    pub items: Vec<SDCategoriesItem>,
}

/// One child of `dgm:CT_SDCategories`'s repeating choice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SDCategoriesItem {
    /// `cat`.
    Cat(Box<SDCategory>),
}

/// `dgm:CT_TextProps`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextProps {
    /// `text3d`, a group of another tier.
    pub text3d: Option<Text3D>,
}

/// `dgm:CT_StyleLabel`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StyleLabel {
    /// `@name`.
    pub name: Option<String>,
    /// `scene3d`.
    pub scene3d: Option<Box<Scene3D>>,
    /// `sp3d`.
    pub sp3d: Option<Box<Shape3D>>,
    /// `txPr`.
    pub tx_pr: Option<Box<TextProps>>,
    /// `style`.
    pub style: Option<Box<ShapeStyle>>,
    /// `extLst`.
    pub ext_lst: Option<Box<Extensions>>,
}

/// `dgm:CT_StyleDefinition`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StyleDefinition {
    /// `@uniqueId`.
    pub unique_id: Option<String>,
    /// `@minVer`.
    pub min_ver: Option<String>,
    /// `title`.
    pub title: Vec<SDName>,
    /// `desc`.
    pub desc: Vec<SDDescription>,
    /// `catLst`.
    pub cat_lst: Option<Box<SDCategories>>,
    /// `scene3d`.
    pub scene3d: Option<Box<Scene3D>>,
    /// `styleLbl`.
    pub style_lbl: Vec<StyleLabel>,
    /// `extLst`.
    pub ext_lst: Option<Box<Extensions>>,
}

/// `dgm:CT_StyleDefinitionHeader`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StyleDefinitionHeader {
    /// `@uniqueId`.
    pub unique_id: Option<String>,
    /// `@minVer`.
    pub min_ver: Option<String>,
    /// `@resId`.
    pub res_id: Option<i32>,
    /// `title`.
    pub title: Vec<SDName>,
    /// `desc`.
    pub desc: Vec<SDDescription>,
    /// `catLst`.
    pub cat_lst: Option<Box<SDCategories>>,
    /// `extLst`.
    pub ext_lst: Option<Box<Extensions>>,
}

/// `dgm:CT_StyleDefinitionHeaderLst`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StyleDefinitionHeaderLst {
    /// `styleDefHdr`.
    pub style_def_hdr: Vec<StyleDefinitionHeader>,
}

/// `dsp:CT_ShapeNonVisual`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DspShapeNonVisual {
    /// `cNvPr`.
    pub c_nv_pr: Option<Box<DrawingIdentity>>,
    /// `cNvSpPr`.
    pub c_nv_sp_pr: Option<Box<NvShapeProps>>,
}

/// `dsp:CT_Shape`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DspShape {
    /// `@modelId`.
    pub model_id: Option<String>,
    /// `nvSpPr`.
    pub nv_sp_pr: Option<Box<DspShapeNonVisual>>,
    /// `spPr`.
    pub sp_pr: Option<Box<ShapeProps>>,
    /// `style`.
    pub style: Option<Box<ShapeStyle>>,
    /// `txBody`.
    pub tx_body: Option<Box<TextBody>>,
    /// `txXfrm`.
    pub tx_xfrm: Option<Box<Transform>>,
    /// `extLst`.
    pub ext_lst: Option<Box<Extensions>>,
}

/// `dsp:CT_GroupShapeNonVisual`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DspGroupShapeNonVisual {
    /// `cNvPr`.
    pub c_nv_pr: Option<Box<DrawingIdentity>>,
    /// `cNvGrpSpPr`.
    pub c_nv_grp_sp_pr: Option<Box<NvGroupProps>>,
}

/// `dsp:CT_GroupShape`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DspGroupShape {
    /// `nvGrpSpPr`.
    pub nv_grp_sp_pr: Option<Box<DspGroupShapeNonVisual>>,
    /// `grpSpPr`.
    pub grp_sp_pr: Option<Box<ShapeProps>>,
    /// `extLst`.
    pub ext_lst: Option<Box<Extensions>>,
    /// The repeating choice, in file order.
    pub items: Vec<DspGroupShapeItem>,
}

/// One child of `dsp:CT_GroupShape`'s repeating choice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DspGroupShapeItem {
    /// `sp`.
    Sp(Box<DspShape>),
    /// `grpSp`.
    GrpSp(Box<DspGroupShape>),
}

/// `dsp:CT_Drawing`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DspDrawing {
    /// `spTree`.
    pub sp_tree: Option<Box<DspGroupShape>>,
}

/// `dsp:CT_DataModelExtBlock`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DspDataModelExtBlock {
    /// `@relId`.
    pub rel_id: Option<String>,
    /// `@minVer`.
    pub min_ver: Option<String>,
}

/// `dgm14:CT_Boolean`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Dgm14Boolean {
    /// `@val`.
    pub val: Option<bool>,
}

/// `dgm1611:CT_DiagramAutoBullet`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Dgm1611DiagramAutoBullet {
    /// `@prefix`.
    pub prefix: Option<String>,
    /// `@leadZeros`.
    pub lead_zeros: Option<bool>,
}

/// `dgm1611:CT_NumberDiagramInfo`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Dgm1611NumberDiagramInfo {
    /// `@lvl`.
    pub lvl: Option<u32>,
    /// `@ptType`.
    pub pt_type: Option<Dgm1611STorageType>,
    /// `buPr`.
    pub bu_pr: Option<Box<Dgm1611DiagramAutoBullet>>,
}

/// `dgm1611:CT_NumberDiagramInfoList`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Dgm1611NumberDiagramInfoList {
    /// `autoBuNodeInfo`.
    pub auto_bu_node_info: Vec<Dgm1611NumberDiagramInfo>,
}

/// A part or element of `diagram` that can stand alone, by its root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Root {
    /// `dgm:colorsDef`.
    ColorsDef(Box<ColorTransform>),
    /// `dgm:colorsDefHdr`.
    ColorsDefHdr(Box<ColorTransformHeader>),
    /// `dgm:colorsDefHdrLst`.
    ColorsDefHdrLst(Box<ColorTransformHeaderLst>),
    /// `dgm:dataModel`.
    DataModel(Box<DataModel>),
    /// `dgm:layoutDef`.
    LayoutDef(Box<DiagramDefinition>),
    /// `dgm:layoutDefHdr`.
    LayoutDefHdr(Box<DiagramDefinitionHeader>),
    /// `dgm:layoutDefHdrLst`.
    LayoutDefHdrLst(Box<DiagramDefinitionHeaderLst>),
    /// `dgm:relIds`.
    RelIds(Box<RelIds>),
    /// `dgm:styleDef`.
    StyleDef(Box<StyleDefinition>),
    /// `dgm:styleDefHdr`.
    StyleDefHdr(Box<StyleDefinitionHeader>),
    /// `dgm:styleDefHdrLst`.
    StyleDefHdrLst(Box<StyleDefinitionHeaderLst>),
    /// `dsp:drawing`.
    DspDrawing(Box<DspDrawing>),
    /// `dsp:dataModelExt`.
    DspDataModelExt(Box<DspDataModelExtBlock>),
    /// `dgm14:cNvPr`.
    Dgm14CNvPr(Box<DrawingIdentity>),
    /// `dgm14:recolorImg`.
    Dgm14RecolorImg(Box<Dgm14Boolean>),
    /// `dgm1611:autoBuNodeInfoLst`.
    Dgm1611AutoBuNodeInfoLst(Box<Dgm1611NumberDiagramInfoList>),
    /// `dgm1612:spPr`.
    Dgm1612SpPr(Box<ShapeProps>),
    /// `dgm1612:lstStyle`.
    Dgm1612LstStyle(Box<TextListStyle>),
}
