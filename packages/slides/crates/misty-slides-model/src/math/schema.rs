// Generated once from the schema by a tool that is not in this repository. Edit by hand, with care.
//! `math`: every type of its schema, as plain typed values.

use crate::properties::token_enum;
use crate::text::CharacterProperties;

token_enum!(
    /// `m:ST_Shp`.
    ShpKind {
        Centered = "centered",
        Match = "match",
    }
);

token_enum!(
    /// `m:ST_FType`.
    FTypeKind {
        Bar = "bar",
        Skw = "skw",
        Lin = "lin",
        NoBar = "noBar",
    }
);

token_enum!(
    /// `m:ST_LimLoc`.
    LimLocKind {
        UndOvr = "undOvr",
        SubSup = "subSup",
    }
);

token_enum!(
    /// `m:ST_TopBot`.
    TopBotKind {
        Top = "top",
        Bot = "bot",
    }
);

token_enum!(
    /// `m:ST_Script`.
    ScriptKind {
        Roman = "roman",
        Script = "script",
        Fraktur = "fraktur",
        DoubleStruck = "double-struck",
        SansSerif = "sans-serif",
        Monospace = "monospace",
    }
);

token_enum!(
    /// `m:ST_Style`.
    StyleKind {
        P = "p",
        B = "b",
        I = "i",
        Bi = "bi",
    }
);

token_enum!(
    /// `m:ST_Jc`.
    Jc {
        Left = "left",
        Right = "right",
        Center = "center",
        CenterGroup = "centerGroup",
    }
);

token_enum!(
    /// `m:ST_BreakBin`.
    BreakBinKind {
        Before = "before",
        After = "after",
        Repeat = "repeat",
    }
);

token_enum!(
    /// `m:ST_BreakBinSub`.
    BreakBinSubKind {
        Empty = "--",
        Empty2 = "-+",
        Empty3 = "+-",
    }
);

/// `m:CT_Integer255`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Integer255 {
    /// `@val`.
    pub val: Option<i64>,
}

/// `m:CT_Integer2`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Integer2 {
    /// `@val`.
    pub val: Option<i64>,
}

/// `m:CT_SpacingRule`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SpacingRule {
    /// `@val`.
    pub val: Option<i64>,
}

/// `m:CT_UnSignedInteger`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UnSignedInteger {
    /// `@val`.
    pub val: Option<u32>,
}

/// `m:CT_Char`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Char {
    /// `@val`.
    pub val: Option<String>,
}

/// `m:CT_OnOff`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OnOff {
    /// `@val`.
    pub val: Option<String>,
}

/// `m:CT_XAlign`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct XAlign {
    /// `@val`.
    pub val: Option<String>,
}

/// `m:CT_YAlign`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct YAlign {
    /// `@val`.
    pub val: Option<String>,
}

/// `m:CT_Shp`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Shp {
    /// `@val`.
    pub val: Option<ShpKind>,
}

/// `m:CT_FType`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FType {
    /// `@val`.
    pub val: Option<FTypeKind>,
}

/// `m:CT_LimLoc`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LimLoc {
    /// `@val`.
    pub val: Option<LimLocKind>,
}

/// `m:CT_TopBot`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TopBot {
    /// `@val`.
    pub val: Option<TopBotKind>,
}

/// `m:CT_Script`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Script {
    /// `@val`.
    pub val: Option<ScriptKind>,
}

/// `m:CT_Style`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Style {
    /// `@val`.
    pub val: Option<StyleKind>,
}

/// `m:CT_ManualBreak`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ManualBreak {
    /// `@alnAt`.
    pub aln_at: Option<i64>,
}

/// `m:CT_RPR`. Includes `EG_ScriptStyle`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RPR {
    /// `lit`.
    pub lit: Option<Box<OnOff>>,
    /// `nor`.
    pub nor: Option<Box<OnOff>>,
    /// `scr`.
    pub scr: Option<Box<Script>>,
    /// `sty`.
    pub sty: Option<Box<Style>>,
    /// `brk`.
    pub brk: Option<Box<ManualBreak>>,
    /// `aln`.
    pub aln: Option<Box<OnOff>>,
}

/// `m:CT_Text`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Text {
    /// `@space`.
    pub space: Option<String>,
    /// The element's text.
    pub text: Option<String>,
}

/// `m:CT_R`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct R {
    /// `rPr`.
    pub r_pr: Option<Box<RPR>>,
    /// `a:rPr`, which Office writes here for DrawingML text.
    pub a_r_pr: Option<Box<CharacterProperties>>,
    /// The repeating choice, in file order.
    pub items: Vec<RItem>,
}

/// One child of `m:CT_R`'s repeating choice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RItem {
    /// `t`.
    T(Box<Text>),
}

/// `m:CT_CtrlPr`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CtrlPr {
    /// `a:rPr`, which Office writes here for DrawingML text.
    pub a_r_pr: Option<Box<CharacterProperties>>,
}

/// `m:CT_AccPr`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AccPr {
    /// `chr`.
    pub chr: Option<Box<Char>>,
    /// `ctrlPr`.
    pub ctrl_pr: Option<Box<CtrlPr>>,
}

/// `m:CT_Acc`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Acc {
    /// `accPr`.
    pub acc_pr: Option<Box<AccPr>>,
    /// `e`.
    pub e: Option<Box<OMathArg>>,
}

/// `m:CT_BarPr`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BarPr {
    /// `pos`.
    pub pos: Option<Box<TopBot>>,
    /// `ctrlPr`.
    pub ctrl_pr: Option<Box<CtrlPr>>,
}

/// `m:CT_Bar`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Bar {
    /// `barPr`.
    pub bar_pr: Option<Box<BarPr>>,
    /// `e`.
    pub e: Option<Box<OMathArg>>,
}

/// `m:CT_BoxPr`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BoxPr {
    /// `opEmu`.
    pub op_emu: Option<Box<OnOff>>,
    /// `noBreak`.
    pub no_break: Option<Box<OnOff>>,
    /// `diff`.
    pub diff: Option<Box<OnOff>>,
    /// `brk`.
    pub brk: Option<Box<ManualBreak>>,
    /// `aln`.
    pub aln: Option<Box<OnOff>>,
    /// `ctrlPr`.
    pub ctrl_pr: Option<Box<CtrlPr>>,
}

/// `m:CT_Box`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BoxType {
    /// `boxPr`.
    pub box_pr: Option<Box<BoxPr>>,
    /// `e`.
    pub e: Option<Box<OMathArg>>,
}

/// `m:CT_BorderBoxPr`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BorderBoxPr {
    /// `hideTop`.
    pub hide_top: Option<Box<OnOff>>,
    /// `hideBot`.
    pub hide_bot: Option<Box<OnOff>>,
    /// `hideLeft`.
    pub hide_left: Option<Box<OnOff>>,
    /// `hideRight`.
    pub hide_right: Option<Box<OnOff>>,
    /// `strikeH`.
    pub strike_h: Option<Box<OnOff>>,
    /// `strikeV`.
    pub strike_v: Option<Box<OnOff>>,
    /// `strikeBLTR`.
    pub strike_bltr: Option<Box<OnOff>>,
    /// `strikeTLBR`.
    pub strike_tlbr: Option<Box<OnOff>>,
    /// `ctrlPr`.
    pub ctrl_pr: Option<Box<CtrlPr>>,
}

/// `m:CT_BorderBox`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BorderBox {
    /// `borderBoxPr`.
    pub border_box_pr: Option<Box<BorderBoxPr>>,
    /// `e`.
    pub e: Option<Box<OMathArg>>,
}

/// `m:CT_DPr`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DPr {
    /// `begChr`.
    pub beg_chr: Option<Box<Char>>,
    /// `sepChr`.
    pub sep_chr: Option<Box<Char>>,
    /// `endChr`.
    pub end_chr: Option<Box<Char>>,
    /// `grow`.
    pub grow: Option<Box<OnOff>>,
    /// `shp`.
    pub shp: Option<Box<Shp>>,
    /// `ctrlPr`.
    pub ctrl_pr: Option<Box<CtrlPr>>,
}

/// `m:CT_D`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct D {
    /// `dPr`.
    pub d_pr: Option<Box<DPr>>,
    /// `e`.
    pub e: Vec<OMathArg>,
}

/// `m:CT_EqArrPr`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EqArrPr {
    /// `baseJc`.
    pub base_jc: Option<Box<YAlign>>,
    /// `maxDist`.
    pub max_dist: Option<Box<OnOff>>,
    /// `objDist`.
    pub obj_dist: Option<Box<OnOff>>,
    /// `rSpRule`.
    pub r_sp_rule: Option<Box<SpacingRule>>,
    /// `rSp`.
    pub r_sp: Option<Box<UnSignedInteger>>,
    /// `ctrlPr`.
    pub ctrl_pr: Option<Box<CtrlPr>>,
}

/// `m:CT_EqArr`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EqArr {
    /// `eqArrPr`.
    pub eq_arr_pr: Option<Box<EqArrPr>>,
    /// `e`.
    pub e: Vec<OMathArg>,
}

/// `m:CT_FPr`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FPr {
    /// `type`.
    pub type_: Option<Box<FType>>,
    /// `ctrlPr`.
    pub ctrl_pr: Option<Box<CtrlPr>>,
}

/// `m:CT_F`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct F {
    /// `fPr`.
    pub f_pr: Option<Box<FPr>>,
    /// `num`.
    pub num: Option<Box<OMathArg>>,
    /// `den`.
    pub den: Option<Box<OMathArg>>,
}

/// `m:CT_FuncPr`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FuncPr {
    /// `ctrlPr`.
    pub ctrl_pr: Option<Box<CtrlPr>>,
}

/// `m:CT_Func`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Func {
    /// `funcPr`.
    pub func_pr: Option<Box<FuncPr>>,
    /// `fName`.
    pub f_name: Option<Box<OMathArg>>,
    /// `e`.
    pub e: Option<Box<OMathArg>>,
}

/// `m:CT_GroupChrPr`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GroupChrPr {
    /// `chr`.
    pub chr: Option<Box<Char>>,
    /// `pos`.
    pub pos: Option<Box<TopBot>>,
    /// `vertJc`.
    pub vert_jc: Option<Box<TopBot>>,
    /// `ctrlPr`.
    pub ctrl_pr: Option<Box<CtrlPr>>,
}

/// `m:CT_GroupChr`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GroupChr {
    /// `groupChrPr`.
    pub group_chr_pr: Option<Box<GroupChrPr>>,
    /// `e`.
    pub e: Option<Box<OMathArg>>,
}

/// `m:CT_LimLowPr`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LimLowPr {
    /// `ctrlPr`.
    pub ctrl_pr: Option<Box<CtrlPr>>,
}

/// `m:CT_LimLow`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LimLow {
    /// `limLowPr`.
    pub lim_low_pr: Option<Box<LimLowPr>>,
    /// `e`.
    pub e: Option<Box<OMathArg>>,
    /// `lim`.
    pub lim: Option<Box<OMathArg>>,
}

/// `m:CT_LimUppPr`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LimUppPr {
    /// `ctrlPr`.
    pub ctrl_pr: Option<Box<CtrlPr>>,
}

/// `m:CT_LimUpp`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LimUpp {
    /// `limUppPr`.
    pub lim_upp_pr: Option<Box<LimUppPr>>,
    /// `e`.
    pub e: Option<Box<OMathArg>>,
    /// `lim`.
    pub lim: Option<Box<OMathArg>>,
}

/// `m:CT_MCPr`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MCPr {
    /// `count`.
    pub count: Option<Box<Integer255>>,
    /// `mcJc`.
    pub mc_jc: Option<Box<XAlign>>,
}

/// `m:CT_MC`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MC {
    /// `mcPr`.
    pub mc_pr: Option<Box<MCPr>>,
}

/// `m:CT_MCS`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MCS {
    /// `mc`.
    pub mc: Vec<MC>,
}

/// `m:CT_MPr`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MPr {
    /// `baseJc`.
    pub base_jc: Option<Box<YAlign>>,
    /// `plcHide`.
    pub plc_hide: Option<Box<OnOff>>,
    /// `rSpRule`.
    pub r_sp_rule: Option<Box<SpacingRule>>,
    /// `cGpRule`.
    pub c_gp_rule: Option<Box<SpacingRule>>,
    /// `rSp`.
    pub r_sp: Option<Box<UnSignedInteger>>,
    /// `cSp`.
    pub c_sp: Option<Box<UnSignedInteger>>,
    /// `cGp`.
    pub c_gp: Option<Box<UnSignedInteger>>,
    /// `mcs`.
    pub mcs: Option<Box<MCS>>,
    /// `ctrlPr`.
    pub ctrl_pr: Option<Box<CtrlPr>>,
}

/// `m:CT_MR`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MR {
    /// `e`.
    pub e: Vec<OMathArg>,
}

/// `m:CT_M`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct M {
    /// `mPr`.
    pub m_pr: Option<Box<MPr>>,
    /// `mr`.
    pub mr: Vec<MR>,
}

/// `m:CT_NaryPr`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NaryPr {
    /// `chr`.
    pub chr: Option<Box<Char>>,
    /// `limLoc`.
    pub lim_loc: Option<Box<LimLoc>>,
    /// `grow`.
    pub grow: Option<Box<OnOff>>,
    /// `subHide`.
    pub sub_hide: Option<Box<OnOff>>,
    /// `supHide`.
    pub sup_hide: Option<Box<OnOff>>,
    /// `ctrlPr`.
    pub ctrl_pr: Option<Box<CtrlPr>>,
}

/// `m:CT_Nary`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Nary {
    /// `naryPr`.
    pub nary_pr: Option<Box<NaryPr>>,
    /// `sub`.
    pub sub: Option<Box<OMathArg>>,
    /// `sup`.
    pub sup: Option<Box<OMathArg>>,
    /// `e`.
    pub e: Option<Box<OMathArg>>,
}

/// `m:CT_PhantPr`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PhantPr {
    /// `show`.
    pub show: Option<Box<OnOff>>,
    /// `zeroWid`.
    pub zero_wid: Option<Box<OnOff>>,
    /// `zeroAsc`.
    pub zero_asc: Option<Box<OnOff>>,
    /// `zeroDesc`.
    pub zero_desc: Option<Box<OnOff>>,
    /// `transp`.
    pub transp: Option<Box<OnOff>>,
    /// `ctrlPr`.
    pub ctrl_pr: Option<Box<CtrlPr>>,
}

/// `m:CT_Phant`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Phant {
    /// `phantPr`.
    pub phant_pr: Option<Box<PhantPr>>,
    /// `e`.
    pub e: Option<Box<OMathArg>>,
}

/// `m:CT_RadPr`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RadPr {
    /// `degHide`.
    pub deg_hide: Option<Box<OnOff>>,
    /// `ctrlPr`.
    pub ctrl_pr: Option<Box<CtrlPr>>,
}

/// `m:CT_Rad`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rad {
    /// `radPr`.
    pub rad_pr: Option<Box<RadPr>>,
    /// `deg`.
    pub deg: Option<Box<OMathArg>>,
    /// `e`.
    pub e: Option<Box<OMathArg>>,
}

/// `m:CT_SPrePr`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SPrePr {
    /// `ctrlPr`.
    pub ctrl_pr: Option<Box<CtrlPr>>,
}

/// `m:CT_SPre`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SPre {
    /// `sPrePr`.
    pub s_pre_pr: Option<Box<SPrePr>>,
    /// `sub`.
    pub sub: Option<Box<OMathArg>>,
    /// `sup`.
    pub sup: Option<Box<OMathArg>>,
    /// `e`.
    pub e: Option<Box<OMathArg>>,
}

/// `m:CT_SSubPr`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SSubPr {
    /// `ctrlPr`.
    pub ctrl_pr: Option<Box<CtrlPr>>,
}

/// `m:CT_SSub`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SSub {
    /// `sSubPr`.
    pub s_sub_pr: Option<Box<SSubPr>>,
    /// `e`.
    pub e: Option<Box<OMathArg>>,
    /// `sub`.
    pub sub: Option<Box<OMathArg>>,
}

/// `m:CT_SSubSupPr`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SSubSupPr {
    /// `alnScr`.
    pub aln_scr: Option<Box<OnOff>>,
    /// `ctrlPr`.
    pub ctrl_pr: Option<Box<CtrlPr>>,
}

/// `m:CT_SSubSup`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SSubSup {
    /// `sSubSupPr`.
    pub s_sub_sup_pr: Option<Box<SSubSupPr>>,
    /// `e`.
    pub e: Option<Box<OMathArg>>,
    /// `sub`.
    pub sub: Option<Box<OMathArg>>,
    /// `sup`.
    pub sup: Option<Box<OMathArg>>,
}

/// `m:CT_SSupPr`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SSupPr {
    /// `ctrlPr`.
    pub ctrl_pr: Option<Box<CtrlPr>>,
}

/// `m:CT_SSup`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SSup {
    /// `sSupPr`.
    pub s_sup_pr: Option<Box<SSupPr>>,
    /// `e`.
    pub e: Option<Box<OMathArg>>,
    /// `sup`.
    pub sup: Option<Box<OMathArg>>,
}

/// `m:CT_OMathArgPr`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OMathArgPr {
    /// `argSz`.
    pub arg_sz: Option<Box<Integer2>>,
}

/// `m:CT_OMathArg`. Includes `EG_OMathElements`. Includes `EG_OMathMathElements`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OMathArg {
    /// `argPr`.
    pub arg_pr: Option<Box<OMathArgPr>>,
    /// `ctrlPr`.
    pub ctrl_pr: Option<Box<CtrlPr>>,
    /// The repeating choice, in file order.
    pub items: Vec<OMathArgItem>,
}

/// One child of `m:CT_OMathArg`'s repeating choice. Includes `EG_OMathElements`. Includes `EG_OMathMathElements`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OMathArgItem {
    /// `acc`.
    Acc(Box<Acc>),
    /// `bar`.
    Bar(Box<Bar>),
    /// `box`.
    Box(Box<BoxType>),
    /// `borderBox`.
    BorderBox(Box<BorderBox>),
    /// `d`.
    D(Box<D>),
    /// `eqArr`.
    EqArr(Box<EqArr>),
    /// `f`.
    F(Box<F>),
    /// `func`.
    Func(Box<Func>),
    /// `groupChr`.
    GroupChr(Box<GroupChr>),
    /// `limLow`.
    LimLow(Box<LimLow>),
    /// `limUpp`.
    LimUpp(Box<LimUpp>),
    /// `m`.
    M(Box<M>),
    /// `nary`.
    Nary(Box<Nary>),
    /// `phant`.
    Phant(Box<Phant>),
    /// `rad`.
    Rad(Box<Rad>),
    /// `sPre`.
    SPre(Box<SPre>),
    /// `sSub`.
    SSub(Box<SSub>),
    /// `sSubSup`.
    SSubSup(Box<SSubSup>),
    /// `sSup`.
    SSup(Box<SSup>),
    /// `r`.
    R(Box<R>),
}

/// `m:CT_OMathJc`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OMathJc {
    /// `@val`.
    pub val: Option<Jc>,
}

/// `m:CT_OMathParaPr`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OMathParaPr {
    /// `jc`.
    pub jc: Option<Box<OMathJc>>,
}

/// `m:CT_OMathPara`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OMathPara {
    /// `oMathParaPr`.
    pub o_math_para_pr: Option<Box<OMathParaPr>>,
    /// `oMath`.
    pub o_math: Vec<OMath>,
}

/// `m:CT_OMath`. Includes `EG_OMathElements`. Includes `EG_OMathMathElements`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OMath {
    /// The repeating choice, in file order.
    pub items: Vec<OMathItem>,
}

/// One child of `m:CT_OMath`'s repeating choice. Includes `EG_OMathElements`. Includes `EG_OMathMathElements`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OMathItem {
    /// `acc`.
    Acc(Box<Acc>),
    /// `bar`.
    Bar(Box<Bar>),
    /// `box`.
    Box(Box<BoxType>),
    /// `borderBox`.
    BorderBox(Box<BorderBox>),
    /// `d`.
    D(Box<D>),
    /// `eqArr`.
    EqArr(Box<EqArr>),
    /// `f`.
    F(Box<F>),
    /// `func`.
    Func(Box<Func>),
    /// `groupChr`.
    GroupChr(Box<GroupChr>),
    /// `limLow`.
    LimLow(Box<LimLow>),
    /// `limUpp`.
    LimUpp(Box<LimUpp>),
    /// `m`.
    M(Box<M>),
    /// `nary`.
    Nary(Box<Nary>),
    /// `phant`.
    Phant(Box<Phant>),
    /// `rad`.
    Rad(Box<Rad>),
    /// `sPre`.
    SPre(Box<SPre>),
    /// `sSub`.
    SSub(Box<SSub>),
    /// `sSubSup`.
    SSubSup(Box<SSubSup>),
    /// `sSup`.
    SSup(Box<SSup>),
    /// `r`.
    R(Box<R>),
}
