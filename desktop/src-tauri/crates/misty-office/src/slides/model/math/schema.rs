// Generated once from the schema by a tool that is not in this repository. Edit by hand, with care.
//! `math`: every type of its schema, as plain typed values.

use crate::slides::model::properties::token_enum;
use crate::slides::model::text::CharacterProperties;

token_enum!(
    ShpKind {
        Centered = "centered",
        Match = "match",
    }
);

token_enum!(
    FTypeKind {
        Bar = "bar",
        Skw = "skw",
        Lin = "lin",
        NoBar = "noBar",
    }
);

token_enum!(
    LimLocKind {
        UndOvr = "undOvr",
        SubSup = "subSup",
    }
);

token_enum!(
    TopBotKind {
        Top = "top",
        Bot = "bot",
    }
);

token_enum!(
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
    StyleKind {
        P = "p",
        B = "b",
        I = "i",
        Bi = "bi",
    }
);

token_enum!(
    Jc {
        Left = "left",
        Right = "right",
        Center = "center",
        CenterGroup = "centerGroup",
    }
);

token_enum!(
    BreakBinKind {
        Before = "before",
        After = "after",
        Repeat = "repeat",
    }
);

token_enum!(
    BreakBinSubKind {
        Empty = "--",
        Empty2 = "-+",
        Empty3 = "+-",
    }
);

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Integer255 {
    pub val: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Integer2 {
    pub val: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SpacingRule {
    pub val: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UnSignedInteger {
    pub val: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Char {
    pub val: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OnOff {
    pub val: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct XAlign {
    pub val: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct YAlign {
    pub val: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Shp {
    pub val: Option<ShpKind>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FType {
    pub val: Option<FTypeKind>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LimLoc {
    pub val: Option<LimLocKind>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TopBot {
    pub val: Option<TopBotKind>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Script {
    pub val: Option<ScriptKind>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Style {
    pub val: Option<StyleKind>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ManualBreak {
    pub aln_at: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RPR {
    pub lit: Option<Box<OnOff>>,
    pub nor: Option<Box<OnOff>>,
    pub scr: Option<Box<Script>>,
    pub sty: Option<Box<Style>>,
    pub brk: Option<Box<ManualBreak>>,
    pub aln: Option<Box<OnOff>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Text {
    pub space: Option<String>,
    pub text: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct R {
    pub r_pr: Option<Box<RPR>>,
    pub a_r_pr: Option<Box<CharacterProperties>>,
    pub items: Vec<RItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RItem {
    T(Box<Text>),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CtrlPr {
    pub a_r_pr: Option<Box<CharacterProperties>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AccPr {
    pub chr: Option<Box<Char>>,
    pub ctrl_pr: Option<Box<CtrlPr>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Acc {
    pub acc_pr: Option<Box<AccPr>>,
    pub e: Option<Box<OMathArg>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BarPr {
    pub pos: Option<Box<TopBot>>,
    pub ctrl_pr: Option<Box<CtrlPr>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Bar {
    pub bar_pr: Option<Box<BarPr>>,
    pub e: Option<Box<OMathArg>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BoxPr {
    pub op_emu: Option<Box<OnOff>>,
    pub no_break: Option<Box<OnOff>>,
    pub diff: Option<Box<OnOff>>,
    pub brk: Option<Box<ManualBreak>>,
    pub aln: Option<Box<OnOff>>,
    pub ctrl_pr: Option<Box<CtrlPr>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BoxType {
    pub box_pr: Option<Box<BoxPr>>,
    pub e: Option<Box<OMathArg>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BorderBoxPr {
    pub hide_top: Option<Box<OnOff>>,
    pub hide_bot: Option<Box<OnOff>>,
    pub hide_left: Option<Box<OnOff>>,
    pub hide_right: Option<Box<OnOff>>,
    pub strike_h: Option<Box<OnOff>>,
    pub strike_v: Option<Box<OnOff>>,
    pub strike_bltr: Option<Box<OnOff>>,
    pub strike_tlbr: Option<Box<OnOff>>,
    pub ctrl_pr: Option<Box<CtrlPr>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BorderBox {
    pub border_box_pr: Option<Box<BorderBoxPr>>,
    pub e: Option<Box<OMathArg>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DPr {
    pub beg_chr: Option<Box<Char>>,
    pub sep_chr: Option<Box<Char>>,
    pub end_chr: Option<Box<Char>>,
    pub grow: Option<Box<OnOff>>,
    pub shp: Option<Box<Shp>>,
    pub ctrl_pr: Option<Box<CtrlPr>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct D {
    pub d_pr: Option<Box<DPr>>,
    pub e: Vec<OMathArg>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EqArrPr {
    pub base_jc: Option<Box<YAlign>>,
    pub max_dist: Option<Box<OnOff>>,
    pub obj_dist: Option<Box<OnOff>>,
    pub r_sp_rule: Option<Box<SpacingRule>>,
    pub r_sp: Option<Box<UnSignedInteger>>,
    pub ctrl_pr: Option<Box<CtrlPr>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EqArr {
    pub eq_arr_pr: Option<Box<EqArrPr>>,
    pub e: Vec<OMathArg>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FPr {
    pub type_: Option<Box<FType>>,
    pub ctrl_pr: Option<Box<CtrlPr>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct F {
    pub f_pr: Option<Box<FPr>>,
    pub num: Option<Box<OMathArg>>,
    pub den: Option<Box<OMathArg>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FuncPr {
    pub ctrl_pr: Option<Box<CtrlPr>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Func {
    pub func_pr: Option<Box<FuncPr>>,
    pub f_name: Option<Box<OMathArg>>,
    pub e: Option<Box<OMathArg>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GroupChrPr {
    pub chr: Option<Box<Char>>,
    pub pos: Option<Box<TopBot>>,
    pub vert_jc: Option<Box<TopBot>>,
    pub ctrl_pr: Option<Box<CtrlPr>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GroupChr {
    pub group_chr_pr: Option<Box<GroupChrPr>>,
    pub e: Option<Box<OMathArg>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LimLowPr {
    pub ctrl_pr: Option<Box<CtrlPr>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LimLow {
    pub lim_low_pr: Option<Box<LimLowPr>>,
    pub e: Option<Box<OMathArg>>,
    pub lim: Option<Box<OMathArg>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LimUppPr {
    pub ctrl_pr: Option<Box<CtrlPr>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LimUpp {
    pub lim_upp_pr: Option<Box<LimUppPr>>,
    pub e: Option<Box<OMathArg>>,
    pub lim: Option<Box<OMathArg>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MCPr {
    pub count: Option<Box<Integer255>>,
    pub mc_jc: Option<Box<XAlign>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MC {
    pub mc_pr: Option<Box<MCPr>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MCS {
    pub mc: Vec<MC>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MPr {
    pub base_jc: Option<Box<YAlign>>,
    pub plc_hide: Option<Box<OnOff>>,
    pub r_sp_rule: Option<Box<SpacingRule>>,
    pub c_gp_rule: Option<Box<SpacingRule>>,
    pub r_sp: Option<Box<UnSignedInteger>>,
    pub c_sp: Option<Box<UnSignedInteger>>,
    pub c_gp: Option<Box<UnSignedInteger>>,
    pub mcs: Option<Box<MCS>>,
    pub ctrl_pr: Option<Box<CtrlPr>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MR {
    pub e: Vec<OMathArg>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct M {
    pub m_pr: Option<Box<MPr>>,
    pub mr: Vec<MR>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NaryPr {
    pub chr: Option<Box<Char>>,
    pub lim_loc: Option<Box<LimLoc>>,
    pub grow: Option<Box<OnOff>>,
    pub sub_hide: Option<Box<OnOff>>,
    pub sup_hide: Option<Box<OnOff>>,
    pub ctrl_pr: Option<Box<CtrlPr>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Nary {
    pub nary_pr: Option<Box<NaryPr>>,
    pub sub: Option<Box<OMathArg>>,
    pub sup: Option<Box<OMathArg>>,
    pub e: Option<Box<OMathArg>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PhantPr {
    pub show: Option<Box<OnOff>>,
    pub zero_wid: Option<Box<OnOff>>,
    pub zero_asc: Option<Box<OnOff>>,
    pub zero_desc: Option<Box<OnOff>>,
    pub transp: Option<Box<OnOff>>,
    pub ctrl_pr: Option<Box<CtrlPr>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Phant {
    pub phant_pr: Option<Box<PhantPr>>,
    pub e: Option<Box<OMathArg>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RadPr {
    pub deg_hide: Option<Box<OnOff>>,
    pub ctrl_pr: Option<Box<CtrlPr>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rad {
    pub rad_pr: Option<Box<RadPr>>,
    pub deg: Option<Box<OMathArg>>,
    pub e: Option<Box<OMathArg>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SPrePr {
    pub ctrl_pr: Option<Box<CtrlPr>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SPre {
    pub s_pre_pr: Option<Box<SPrePr>>,
    pub sub: Option<Box<OMathArg>>,
    pub sup: Option<Box<OMathArg>>,
    pub e: Option<Box<OMathArg>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SSubPr {
    pub ctrl_pr: Option<Box<CtrlPr>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SSub {
    pub s_sub_pr: Option<Box<SSubPr>>,
    pub e: Option<Box<OMathArg>>,
    pub sub: Option<Box<OMathArg>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SSubSupPr {
    pub aln_scr: Option<Box<OnOff>>,
    pub ctrl_pr: Option<Box<CtrlPr>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SSubSup {
    pub s_sub_sup_pr: Option<Box<SSubSupPr>>,
    pub e: Option<Box<OMathArg>>,
    pub sub: Option<Box<OMathArg>>,
    pub sup: Option<Box<OMathArg>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SSupPr {
    pub ctrl_pr: Option<Box<CtrlPr>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SSup {
    pub s_sup_pr: Option<Box<SSupPr>>,
    pub e: Option<Box<OMathArg>>,
    pub sup: Option<Box<OMathArg>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OMathArgPr {
    pub arg_sz: Option<Box<Integer2>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OMathArg {
    pub arg_pr: Option<Box<OMathArgPr>>,
    pub ctrl_pr: Option<Box<CtrlPr>>,
    pub items: Vec<OMathArgItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OMathArgItem {
    Acc(Box<Acc>),
    Bar(Box<Bar>),
    Box(Box<BoxType>),
    BorderBox(Box<BorderBox>),
    D(Box<D>),
    EqArr(Box<EqArr>),
    F(Box<F>),
    Func(Box<Func>),
    GroupChr(Box<GroupChr>),
    LimLow(Box<LimLow>),
    LimUpp(Box<LimUpp>),
    M(Box<M>),
    Nary(Box<Nary>),
    Phant(Box<Phant>),
    Rad(Box<Rad>),
    SPre(Box<SPre>),
    SSub(Box<SSub>),
    SSubSup(Box<SSubSup>),
    SSup(Box<SSup>),
    R(Box<R>),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OMathJc {
    pub val: Option<Jc>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OMathParaPr {
    pub jc: Option<Box<OMathJc>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OMathPara {
    pub o_math_para_pr: Option<Box<OMathParaPr>>,
    pub o_math: Vec<OMath>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OMath {
    pub items: Vec<OMathItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OMathItem {
    Acc(Box<Acc>),
    Bar(Box<Bar>),
    Box(Box<BoxType>),
    BorderBox(Box<BorderBox>),
    D(Box<D>),
    EqArr(Box<EqArr>),
    F(Box<F>),
    Func(Box<Func>),
    GroupChr(Box<GroupChr>),
    LimLow(Box<LimLow>),
    LimUpp(Box<LimUpp>),
    M(Box<M>),
    Nary(Box<Nary>),
    Phant(Box<Phant>),
    Rad(Box<Rad>),
    SPre(Box<SPre>),
    SSub(Box<SSub>),
    SSubSup(Box<SSubSup>),
    SSup(Box<SSup>),
    R(Box<R>),
}
