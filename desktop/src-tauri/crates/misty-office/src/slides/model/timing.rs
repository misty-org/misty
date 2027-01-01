use crate::slides::model::color::{Angle, Color};
use crate::slides::model::presentation::Percentage;
use crate::slides::model::properties::{Float32, Lexical, token_enum, trim_xml};
use crate::slides::model::shape::{ObjectId, ShapeNode};
use crate::slides::model::slide::SlidePart;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alternates<T> {
    pub branches: Vec<AlternateBranch<T>>,
    pub selected: Option<usize>,
}

impl<T> Alternates<T> {
    pub fn resolved(&self) -> Option<&T> {
        self.branches.get(self.selected?).map(|b| &b.value)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlternateBranch<T> {
    pub requires: Option<String>,
    pub is_choice: bool,
    pub value: T,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Slot<T> {
    Plain(Box<T>),
    Alternate(Alternates<Option<Box<T>>>),
    Unread,
}

impl<T> Slot<T> {
    pub fn resolved(&self) -> Option<&T> {
        match self {
            Self::Plain(value) => Some(value),
            Self::Alternate(alternates) => alternates.resolved()?.as_deref(),
            Self::Unread => None,
        }
    }
}

token_enum!(
    TimeIndefinite { Indefinite = "indefinite" }
);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TimeValue {
    Milliseconds(u32),
    Indefinite,
}

impl Lexical for TimeValue {
    fn parse_lexical(s: &str) -> Option<Self> {
        if let Some(TimeIndefinite::Indefinite) = TimeIndefinite::parse_lexical(s) {
            return Some(Self::Indefinite);
        }
        u32::parse_lexical(s).map(Self::Milliseconds)
    }
    fn to_lexical(&self) -> String {
        match self {
            Self::Milliseconds(value) => value.to_string(),
            Self::Indefinite => TimeIndefinite::Indefinite.to_lexical(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AnimateValueTime {
    At(Percentage),
    Indefinite,
}

impl Lexical for AnimateValueTime {
    fn parse_lexical(s: &str) -> Option<Self> {
        if let Some(TimeIndefinite::Indefinite) = TimeIndefinite::parse_lexical(s) {
            return Some(Self::Indefinite);
        }
        Percentage::parse_lexical(s).map(Self::At)
    }
    fn to_lexical(&self) -> String {
        match self {
            Self::At(value) => value.to_lexical(),
            Self::Indefinite => TimeIndefinite::Indefinite.to_lexical(),
        }
    }
}

token_enum!(
    IterateType { Element = "el", Word = "wd", Letter = "lt" }
);
token_enum!(
    ChartSubelementType {
        GridLegend = "gridLegend",
        Series = "series",
        Category = "category",
        PointInSeries = "ptInSeries",
        PointInCategory = "ptInCategory",
    }
);
token_enum!(
    TriggerRuntimeNode { First = "first", Last = "last", All = "all" }
);
token_enum!(
    TriggerEvent {
        OnBegin = "onBegin",
        OnEnd = "onEnd",
        Begin = "begin",
        End = "end",
        OnClick = "onClick",
        OnDoubleClick = "onDblClick",
        OnMouseOver = "onMouseOver",
        OnMouseOut = "onMouseOut",
        OnNext = "onNext",
        OnPrevious = "onPrev",
        OnStopAudio = "onStopAudio",
    }
);
token_enum!(
    TimeNodePresetClass {
        Entrance = "entr",
        Exit = "exit",
        Emphasis = "emph",
        Path = "path",
        Verb = "verb",
        MediaCall = "mediacall",
    }
);
token_enum!(
    TimeNodeRestart {
        Always = "always",
        WhenNotActive = "whenNotActive",
        Never = "never",
    }
);
token_enum!(
    TimeNodeFill {
        Remove = "remove",
        Freeze = "freeze",
        Hold = "hold",
        Transition = "transition",
    }
);
token_enum!(
    TimeNodeSync { CanSlip = "canSlip", Locked = "locked" }
);
token_enum!(
    TimeNodeMasterRelation {
        SameClick = "sameClick",
        LastClick = "lastClick",
        NextClick = "nextClick",
    }
);
token_enum!(
    TimeNodeType {
        ClickEffect = "clickEffect",
        WithEffect = "withEffect",
        AfterEffect = "afterEffect",
        MainSequence = "mainSeq",
        InteractiveSequence = "interactiveSeq",
        ClickParallel = "clickPar",
        WithGroup = "withGroup",
        AfterGroup = "afterGroup",
        Root = "tmRoot",
    }
);
token_enum!(
    NextAction { None = "none", Seek = "seek" }
);
token_enum!(
    PreviousAction { None = "none", SkipTimed = "skipTimed" }
);
token_enum!(
    BehaviorAdditive {
        Base = "base",
        Sum = "sum",
        Replace = "repl",
        Multiply = "mult",
        None = "none",
    }
);
token_enum!(
    BehaviorAccumulate { None = "none", Always = "always" }
);
token_enum!(
    BehaviorTransform { Point = "pt", Image = "img" }
);
token_enum!(
    BehaviorOverride { Normal = "normal", ChildStyle = "childStyle" }
);
token_enum!(
    AnimateCalcMode { Discrete = "discrete", Linear = "lin", Formula = "fmla" }
);
token_enum!(
    AnimateValueType { String = "str", Number = "num", Color = "clr" }
);
token_enum!(
    AnimateColorSpace { Rgb = "rgb", Hsl = "hsl" }
);
token_enum!(
    AnimateColorDirection { Clockwise = "cw", CounterClockwise = "ccw" }
);
token_enum!(
    AnimateEffectTransition { In = "in", Out = "out", None = "none" }
);
token_enum!(
    AnimateMotionOrigin { Parent = "parent", Layout = "layout" }
);
token_enum!(
    AnimateMotionPathEditMode { Relative = "relative", Fixed = "fixed" }
);
token_enum!(
    CommandType { Event = "evt", Call = "call", Verb = "verb" }
);
token_enum!(
    ParagraphBuildType {
        AllAtOnce = "allAtOnce",
        Paragraph = "p",
        Custom = "cust",
        Whole = "whole",
    }
);
token_enum!(
    DiagramBuildType {
        Whole = "whole",
        DepthByNode = "depthByNode",
        DepthByBranch = "depthByBranch",
        BreadthByNode = "breadthByNode",
        BreadthByLevel = "breadthByLvl",
        Clockwise = "cw",
        ClockwiseIn = "cwIn",
        ClockwiseOut = "cwOut",
        CounterClockwise = "ccw",
        CounterClockwiseIn = "ccwIn",
        CounterClockwiseOut = "ccwOut",
        InByRing = "inByRing",
        OutByRing = "outByRing",
        Up = "up",
        Down = "down",
        AllAtOnce = "allAtOnce",
        Custom = "cust",
    }
);
token_enum!(
    OleChartBuildType {
        AllAtOnce = "allAtOnce",
        Series = "series",
        Category = "category",
        SeriesElement = "seriesEl",
        CategoryElement = "categoryEl",
    }
);
token_enum!(
    ChartBuildStep {
        Category = "category",
        PointInCategory = "ptInCategory",
        Series = "series",
        PointInSeries = "ptInSeries",
        AllPoints = "allPts",
        GridLegend = "gridLegend",
    }
);
token_enum!(
    DiagramBuildStep { Shape = "sp", Background = "bg" }
);
token_enum!(
    AnimationBuildType { AllAtOnce = "allAtOnce" }
);
token_enum!(
    AnimationDiagramOnlyBuildType {
        One = "one",
        LevelOne = "lvlOne",
        LevelAtOnce = "lvlAtOnce",
    }
);
token_enum!(
    AnimationChartOnlyBuildType {
        Series = "series",
        Category = "category",
        SeriesElement = "seriesEl",
        CategoryElement = "categoryEl",
    }
);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AnimationDiagramBuild {
    Common(AnimationBuildType),
    Diagram(AnimationDiagramOnlyBuildType),
}

impl Lexical for AnimationDiagramBuild {
    fn parse_lexical(s: &str) -> Option<Self> {
        AnimationBuildType::parse_lexical(s)
            .map(Self::Common)
            .or_else(|| AnimationDiagramOnlyBuildType::parse_lexical(s).map(Self::Diagram))
    }
    fn to_lexical(&self) -> String {
        match self {
            Self::Common(value) => value.to_lexical(),
            Self::Diagram(value) => value.to_lexical(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AnimationChartBuild {
    Common(AnimationBuildType),
    Chart(AnimationChartOnlyBuildType),
}

impl Lexical for AnimationChartBuild {
    fn parse_lexical(s: &str) -> Option<Self> {
        AnimationBuildType::parse_lexical(s)
            .map(Self::Common)
            .or_else(|| AnimationChartOnlyBuildType::parse_lexical(s).map(Self::Chart))
    }
    fn to_lexical(&self) -> String {
        match self {
            Self::Common(value) => value.to_lexical(),
            Self::Chart(value) => value.to_lexical(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EmbeddedSound {
    pub rel_id: Option<String>,
    pub name: Option<String>,
    pub built_in: Option<bool>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IndexRange {
    pub start: Option<u32>,
    pub end: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextTarget {
    Whole,
    Characters(IndexRange),
    Paragraphs(IndexRange),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AnimationDiagramElement {
    pub id: Option<String>,
    pub build_step: Option<DiagramBuildStep>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AnimationChartElement {
    pub series_idx: Option<i32>,
    pub category_idx: Option<i32>,
    pub build_step: Option<ChartBuildStep>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnimationElementChoice {
    Empty,
    Diagram(AnimationDiagramElement),
    Chart(AnimationChartElement),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OleChartTarget {
    pub element_type: Option<ChartSubelementType>,
    pub lvl: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShapeSubTarget {
    Background,
    SubShape(Option<String>),
    OleChart(OleChartTarget),
    Text(TextTarget),
    Graphic(AnimationElementChoice),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShapeTarget {
    pub spid: Option<u32>,
    pub sub: Option<ShapeSubTarget>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimeTarget {
    Empty,
    Slide,
    Sound(EmbeddedSound),
    Shape(ShapeTarget),
    Ink(Option<String>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConditionTrigger {
    Target(TimeTarget),
    Node(Option<u32>),
    Runtime(Option<TriggerRuntimeNode>),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TimeCondition {
    pub evt: Option<TriggerEvent>,
    pub delay: Option<TimeValue>,
    pub trigger: Option<ConditionTrigger>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IterateInterval {
    Time(Option<TimeValue>),
    Percent(Option<Percentage>),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IterateData {
    pub iterate_type: Option<IterateType>,
    pub backwards: Option<bool>,
    pub interval: Option<IterateInterval>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommonTimeNode {
    pub node_id: Option<u32>,
    pub preset_id: Option<i32>,
    pub preset_class: Option<TimeNodePresetClass>,
    pub preset_subtype: Option<i32>,
    pub dur: Option<TimeValue>,
    pub repeat_count: Option<TimeValue>,
    pub repeat_dur: Option<TimeValue>,
    pub spd: Option<Percentage>,
    pub accel: Option<Percentage>,
    pub decel: Option<Percentage>,
    pub auto_rev: Option<bool>,
    pub restart: Option<TimeNodeRestart>,
    pub fill: Option<TimeNodeFill>,
    pub sync_behavior: Option<TimeNodeSync>,
    pub tm_filter: Option<String>,
    pub evt_filter: Option<String>,
    pub display: Option<bool>,
    pub master_rel: Option<TimeNodeMasterRelation>,
    pub bld_lvl: Option<i32>,
    pub grp_id: Option<u32>,
    pub after_effect: Option<bool>,
    pub node_type: Option<TimeNodeType>,
    pub node_ph: Option<bool>,
    pub st_cond_lst: Option<Vec<TimeCondition>>,
    pub end_cond_lst: Option<Vec<TimeCondition>>,
    pub end_sync: Option<TimeCondition>,
    pub iterate: Option<IterateData>,
    pub child_tn_lst: Option<Vec<TimeNode>>,
    pub sub_tn_lst: Option<Vec<TimeNode>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ContainerTimeNode {
    pub common: Option<CommonTimeNode>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SequenceTimeNode {
    pub concurrent: Option<bool>,
    pub prev_ac: Option<PreviousAction>,
    pub next_ac: Option<NextAction>,
    pub common: Option<CommonTimeNode>,
    pub prev_cond_lst: Option<Vec<TimeCondition>>,
    pub next_cond_lst: Option<Vec<TimeCondition>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommonBehavior {
    pub additive: Option<BehaviorAdditive>,
    pub accumulate: Option<BehaviorAccumulate>,
    pub xfrm_type: Option<BehaviorTransform>,
    pub from: Option<String>,
    pub to: Option<String>,
    pub by: Option<String>,
    pub rctx: Option<String>,
    pub override_style: Option<BehaviorOverride>,
    pub common: Option<CommonTimeNode>,
    pub target: Option<TimeTarget>,
    pub attr_name_lst: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnimVariant {
    Empty,
    Bool(Option<bool>),
    Int(Option<i32>),
    Float(Option<Float32>),
    Str(Option<String>),
    Color(Option<Color>),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TimeAnimateValue {
    pub tm: Option<AnimateValueTime>,
    pub fmla: Option<String>,
    pub val: Option<AnimVariant>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AnimateBehavior {
    pub by: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
    pub calcmode: Option<AnimateCalcMode>,
    pub value_type: Option<AnimateValueType>,
    pub behavior: Option<CommonBehavior>,
    pub tav_lst: Option<Vec<TimeAnimateValue>>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ByRgb {
    pub red: Option<Percentage>,
    pub green: Option<Percentage>,
    pub blue: Option<Percentage>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ByHsl {
    pub hue: Option<Angle>,
    pub saturation: Option<Percentage>,
    pub lightness: Option<Percentage>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ByAnimateColor {
    Empty,
    Rgb(ByRgb),
    Hsl(ByHsl),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AnimateColorBehavior {
    pub clr_spc: Option<AnimateColorSpace>,
    pub dir: Option<AnimateColorDirection>,
    pub behavior: Option<CommonBehavior>,
    pub by: Option<ByAnimateColor>,
    pub from: Option<Option<Color>>,
    pub to: Option<Option<Color>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AnimateEffectBehavior {
    pub transition: Option<AnimateEffectTransition>,
    pub filter: Option<String>,
    pub pr_lst: Option<String>,
    pub behavior: Option<CommonBehavior>,
    pub progress: Option<AnimVariant>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TimePoint {
    pub x: Option<Percentage>,
    pub y: Option<Percentage>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AnimateMotionBehavior {
    pub origin: Option<AnimateMotionOrigin>,
    pub path: Option<String>,
    pub path_edit_mode: Option<AnimateMotionPathEditMode>,
    pub r_ang: Option<Angle>,
    pub pts_types: Option<String>,
    pub behavior: Option<CommonBehavior>,
    pub by: Option<TimePoint>,
    pub from: Option<TimePoint>,
    pub to: Option<TimePoint>,
    pub r_ctr: Option<TimePoint>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AnimateRotationBehavior {
    pub by: Option<Angle>,
    pub from: Option<Angle>,
    pub to: Option<Angle>,
    pub behavior: Option<CommonBehavior>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AnimateScaleBehavior {
    pub zoom_contents: Option<bool>,
    pub behavior: Option<CommonBehavior>,
    pub by: Option<TimePoint>,
    pub from: Option<TimePoint>,
    pub to: Option<TimePoint>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommandBehavior {
    pub command_type: Option<CommandType>,
    pub cmd: Option<String>,
    pub behavior: Option<CommonBehavior>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SetBehavior {
    pub behavior: Option<CommonBehavior>,
    pub to: Option<AnimVariant>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommonMediaNode {
    pub vol: Option<Percentage>,
    pub mute: Option<bool>,
    pub num_sld: Option<u32>,
    pub show_when_stopped: Option<bool>,
    pub common: Option<CommonTimeNode>,
    pub target: Option<TimeTarget>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AudioNode {
    pub is_narration: Option<bool>,
    pub media: Option<CommonMediaNode>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VideoNode {
    pub full_scrn: Option<bool>,
    pub media: Option<CommonMediaNode>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimeNode {
    Par(ContainerTimeNode),
    Seq(SequenceTimeNode),
    Excl(ContainerTimeNode),
    Anim(AnimateBehavior),
    AnimClr(AnimateColorBehavior),
    AnimEffect(AnimateEffectBehavior),
    AnimMotion(AnimateMotionBehavior),
    AnimRot(AnimateRotationBehavior),
    AnimScale(AnimateScaleBehavior),
    Cmd(CommandBehavior),
    Set(SetBehavior),
    Audio(AudioNode),
    Video(VideoNode),
    Alternate(Alternates<Vec<TimeNode>>),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BuildTarget {
    pub spid: Option<u32>,
    pub grp_id: Option<u32>,
    pub ui_expand: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BuildTemplate {
    pub lvl: Option<u32>,
    pub tn_lst: Option<Vec<TimeNode>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BuildParagraph {
    pub target: BuildTarget,
    pub build: Option<ParagraphBuildType>,
    pub bld_lvl: Option<u32>,
    pub anim_bg: Option<bool>,
    pub auto_update_anim_bg: Option<bool>,
    pub rev: Option<bool>,
    pub adv_auto: Option<TimeValue>,
    pub tmpl_lst: Option<Vec<BuildTemplate>>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BuildDiagram {
    pub target: BuildTarget,
    pub bld: Option<DiagramBuildType>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BuildOleChart {
    pub target: BuildTarget,
    pub bld: Option<OleChartBuildType>,
    pub anim_bg: Option<bool>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DiagramBuildProperties {
    pub bld: Option<AnimationDiagramBuild>,
    pub rev: Option<bool>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ChartBuildProperties {
    pub bld: Option<AnimationChartBuild>,
    pub anim_bg: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphicalObjectBuildProperties {
    Empty,
    Diagram(DiagramBuildProperties),
    Chart(ChartBuildProperties),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphicBuildChoice {
    AsOne,
    Sub(GraphicalObjectBuildProperties),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BuildGraphic {
    pub target: BuildTarget,
    pub choice: Option<GraphicBuildChoice>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuildEntry {
    Paragraph(BuildParagraph),
    Diagram(BuildDiagram),
    OleChart(BuildOleChart),
    Graphic(BuildGraphic),
}

impl BuildEntry {
    pub fn target(&self) -> &BuildTarget {
        match self {
            Self::Paragraph(entry) => &entry.target,
            Self::Diagram(entry) => &entry.target,
            Self::OleChart(entry) => &entry.target,
            Self::Graphic(entry) => &entry.target,
        }
    }

    fn target_mut(&mut self) -> &mut BuildTarget {
        match self {
            Self::Paragraph(entry) => &mut entry.target,
            Self::Diagram(entry) => &mut entry.target,
            Self::OleChart(entry) => &mut entry.target,
            Self::Graphic(entry) => &mut entry.target,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SlideTiming {
    pub tn_lst: Option<Vec<TimeNode>>,
    pub bld_lst: Option<Vec<BuildEntry>>,
}

pub trait TargetVisitor {
    fn shape(&mut self, element: &'static str, spid: &mut u32);
    fn common(&mut self, _node: &mut CommonTimeNode) {}
    fn node_reference(&mut self, _val: u32) {}
}

fn visit_target(target: &mut TimeTarget, visitor: &mut dyn TargetVisitor) {
    if let TimeTarget::Shape(shape) = target
        && let Some(spid) = &mut shape.spid
    {
        visitor.shape("spTgt", spid);
    }
}

fn visit_conditions(list: &mut Option<Vec<TimeCondition>>, visitor: &mut dyn TargetVisitor) {
    for condition in list.iter_mut().flatten() {
        visit_condition(condition, visitor);
    }
}

fn visit_condition(condition: &mut TimeCondition, visitor: &mut dyn TargetVisitor) {
    match &mut condition.trigger {
        Some(ConditionTrigger::Target(target)) => visit_target(target, visitor),
        Some(ConditionTrigger::Node(Some(val))) => visitor.node_reference(*val),
        _ => {}
    }
}

fn visit_common(common: &mut Option<CommonTimeNode>, visitor: &mut dyn TargetVisitor) {
    let Some(common) = common else { return };
    visitor.common(common);
    visit_conditions(&mut common.st_cond_lst, visitor);
    visit_conditions(&mut common.end_cond_lst, visitor);
    if let Some(condition) = &mut common.end_sync {
        visit_condition(condition, visitor);
    }
    for node in common.child_tn_lst.iter_mut().flatten() {
        node.visit(visitor);
    }
    for node in common.sub_tn_lst.iter_mut().flatten() {
        node.visit(visitor);
    }
}

fn visit_behavior(behavior: &mut Option<CommonBehavior>, visitor: &mut dyn TargetVisitor) {
    let Some(behavior) = behavior else { return };
    visit_common(&mut behavior.common, visitor);
    if let Some(target) = &mut behavior.target {
        visit_target(target, visitor);
    }
}

fn visit_media(media: &mut Option<CommonMediaNode>, visitor: &mut dyn TargetVisitor) {
    let Some(media) = media else { return };
    visit_common(&mut media.common, visitor);
    if let Some(target) = &mut media.target {
        visit_target(target, visitor);
    }
}

impl TimeNode {
    pub fn visit(&mut self, visitor: &mut dyn TargetVisitor) {
        match self {
            Self::Par(node) | Self::Excl(node) => visit_common(&mut node.common, visitor),
            Self::Seq(node) => {
                visit_common(&mut node.common, visitor);
                visit_conditions(&mut node.prev_cond_lst, visitor);
                visit_conditions(&mut node.next_cond_lst, visitor);
            }
            Self::Anim(node) => visit_behavior(&mut node.behavior, visitor),
            Self::AnimClr(node) => visit_behavior(&mut node.behavior, visitor),
            Self::AnimEffect(node) => visit_behavior(&mut node.behavior, visitor),
            Self::AnimMotion(node) => visit_behavior(&mut node.behavior, visitor),
            Self::AnimRot(node) => visit_behavior(&mut node.behavior, visitor),
            Self::AnimScale(node) => visit_behavior(&mut node.behavior, visitor),
            Self::Cmd(node) => visit_behavior(&mut node.behavior, visitor),
            Self::Set(node) => visit_behavior(&mut node.behavior, visitor),
            Self::Audio(node) => visit_media(&mut node.media, visitor),
            Self::Video(node) => visit_media(&mut node.media, visitor),
            Self::Alternate(alternates) => {
                for branch in &mut alternates.branches {
                    for node in &mut branch.value {
                        node.visit(visitor);
                    }
                }
            }
        }
    }

    pub fn depth_within(&self, limit: usize) -> bool {
        let Some(below) = limit.checked_sub(1) else {
            return false;
        };
        let lists = |common: &Option<CommonTimeNode>| {
            common.as_ref().is_none_or(|c| {
                [&c.child_tn_lst, &c.sub_tn_lst]
                    .into_iter()
                    .all(|list| list.iter().flatten().all(|node| node.depth_within(below)))
            })
        };
        let behavior = |b: &Option<CommonBehavior>| b.as_ref().is_none_or(|b| lists(&b.common));
        let media = |m: &Option<CommonMediaNode>| m.as_ref().is_none_or(|m| lists(&m.common));
        match self {
            Self::Par(node) | Self::Excl(node) => lists(&node.common),
            Self::Seq(node) => lists(&node.common),
            Self::Anim(node) => behavior(&node.behavior),
            Self::AnimClr(node) => behavior(&node.behavior),
            Self::AnimEffect(node) => behavior(&node.behavior),
            Self::AnimMotion(node) => behavior(&node.behavior),
            Self::AnimRot(node) => behavior(&node.behavior),
            Self::AnimScale(node) => behavior(&node.behavior),
            Self::Cmd(node) => behavior(&node.behavior),
            Self::Set(node) => behavior(&node.behavior),
            Self::Audio(node) => media(&node.media),
            Self::Video(node) => media(&node.media),
            Self::Alternate(alternates) => alternates
                .branches
                .iter()
                .all(|b| b.value.iter().all(|node| node.depth_within(below))),
        }
    }
}

impl SlideTiming {
    pub fn visit(&mut self, visitor: &mut dyn TargetVisitor) {
        for node in self.tn_lst.iter_mut().flatten() {
            node.visit(visitor);
        }
        for entry in self.bld_lst.iter_mut().flatten() {
            if let BuildEntry::Paragraph(paragraph) = entry {
                for template in paragraph.tmpl_lst.iter_mut().flatten() {
                    for node in template.tn_lst.iter_mut().flatten() {
                        node.visit(visitor);
                    }
                }
            }
            let name = match entry {
                BuildEntry::Paragraph(_) => "bldP",
                BuildEntry::Diagram(_) => "bldDgm",
                BuildEntry::OleChart(_) => "bldOleChart",
                BuildEntry::Graphic(_) => "bldGraphic",
            };
            if let Some(spid) = &mut entry.target_mut().spid {
                visitor.shape(name, spid);
            }
        }
    }

    pub fn depth_within(&self, limit: usize) -> bool {
        let list = |nodes: &Option<Vec<TimeNode>>| {
            nodes.iter().flatten().all(|node| node.depth_within(limit))
        };
        list(&self.tn_lst)
            && self.bld_lst.iter().flatten().all(|entry| match entry {
                BuildEntry::Paragraph(p) => p.tmpl_lst.iter().flatten().all(|t| list(&t.tn_lst)),
                _ => true,
            })
    }
}

impl<T> Slot<T> {
    pub fn values_mut(&mut self) -> Vec<&mut T> {
        match self {
            Self::Plain(value) => vec![&mut **value],
            Self::Alternate(alternates) => alternates
                .branches
                .iter_mut()
                .filter_map(|b| b.value.as_deref_mut())
                .collect(),
            Self::Unread => Vec::new(),
        }
    }
}

struct Spids<'a>(&'a mut Vec<u32>);

impl TargetVisitor for Spids<'_> {
    fn shape(&mut self, _element: &'static str, spid: &mut u32) {
        self.0.push(*spid);
    }
}

impl SlidePart {
    pub fn animated_spids(&self) -> Vec<u32> {
        let mut timing = self.timing.clone();
        let mut out = Vec::new();
        for value in timing.iter_mut().flat_map(Slot::values_mut) {
            value.visit(&mut Spids(&mut out));
        }
        out
    }

    pub fn animated_node(&self, spid: u32) -> Option<ObjectId> {
        self.shape_tree()?
            .descendants()
            .find(|node: &&ShapeNode| node.non_visual.as_ref().and_then(|v| v.spid) == Some(spid))
            .map(|node| node.id)
    }
}

pub fn requires_tokens(requires: &str) -> impl Iterator<Item = &str> {
    trim_xml(requires).split_ascii_whitespace()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_is_milliseconds_or_indefinite_and_nothing_else() {
        assert_eq!(
            TimeValue::parse_lexical(" 500 "),
            Some(TimeValue::Milliseconds(500))
        );
        assert_eq!(
            TimeValue::parse_lexical("indefinite"),
            Some(TimeValue::Indefinite)
        );
        assert_eq!(TimeValue::Indefinite.to_lexical(), "indefinite");
        assert_eq!(TimeValue::Milliseconds(7).to_lexical(), "7");
        for bad in ["", "-1", "5000000000", "INDEFINITE", "1.5"] {
            assert_eq!(TimeValue::parse_lexical(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_tree_deeper_than_a_limit_is_said_to_be() {
        let mut node = TimeNode::Par(ContainerTimeNode::default());
        for _ in 0..4 {
            node = TimeNode::Par(ContainerTimeNode {
                common: Some(CommonTimeNode {
                    child_tn_lst: Some(vec![node]),
                    ..CommonTimeNode::default()
                }),
            });
        }
        assert!(node.depth_within(5));
        assert!(!node.depth_within(4));
        assert!(!node.depth_within(0));
    }

    #[test]
    fn the_unions_read_either_side() {
        assert_eq!(
            AnimationDiagramBuild::parse_lexical("lvlOne"),
            Some(AnimationDiagramBuild::Diagram(
                AnimationDiagramOnlyBuildType::LevelOne
            ))
        );
        assert_eq!(
            AnimationChartBuild::parse_lexical("allAtOnce"),
            Some(AnimationChartBuild::Common(AnimationBuildType::AllAtOnce))
        );
        assert_eq!(AnimationChartBuild::parse_lexical("one"), None);
        assert_eq!(
            AnimateValueTime::parse_lexical("50000"),
            Some(AnimateValueTime::At(Percentage(50000)))
        );
    }
}
