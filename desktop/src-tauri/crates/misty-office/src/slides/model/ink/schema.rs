// Generated once from the schema by a tool that is not in this repository. Edit by hand, with care.
//! `ink`: every type of its schema, as plain typed values.

use crate::slides::model::diagram::XmlList;
use crate::slides::model::properties::token_enum;

token_enum!(
    MsinkKnownCtxNodeType {
        Root = "root",
        UnclassifiedInk = "unclassifiedInk",
        WritingRegion = "writingRegion",
        AnalysisHint = "analysisHint",
        Object = "object",
        InkDrawing = "inkDrawing",
        Image = "image",
        Paragraph = "paragraph",
        Line = "line",
        InkBullet = "inkBullet",
        InkWord = "inkWord",
        TextWord = "textWord",
        CustomRecognizer = "customRecognizer",
        MathRegion = "mathRegion",
        MathEquation = "mathEquation",
        MathStruct = "mathStruct",
        MathSymbol = "mathSymbol",
        MathIdentifier = "mathIdentifier",
        MathOperator = "mathOperator",
        MathNumber = "mathNumber",
        NonInkDrawing = "nonInkDrawing",
        GroupNode = "groupNode",
        MixedDrawing = "mixedDrawing",
    }
);

token_enum!(
    MsinkDir {
        To = "to",
        From = "from",
        With = "with",
    }
);

token_enum!(
    MsinkKnownSemanticType {
        None = "none",
        Underline = "underline",
        Strikethrough = "strikethrough",
        Highlight = "highlight",
        ScratchOut = "scratchOut",
        VerticalRange = "verticalRange",
        Callout = "callout",
        Enclosure = "enclosure",
        Comment = "comment",
        Container = "container",
        Connector = "connector",
    }
);

token_enum!(
    ActionDataNameReserved {
        Stroke = "stroke",
        Path = "path",
        Target = "target",
    }
);

token_enum!(
    ActionPropertyNameReserved {
        DataType = "dataType",
        Style = "style",
    }
);

token_enum!(
    ActionPropertyValueReserved {
        Ink = "ink",
        PointEraser = "pointEraser",
        StrokeEraser = "strokeEraser",
        Instant = "instant",
    }
);

token_enum!(
    ActionActionTypeReserved {
        Add = "add",
        Remove = "remove",
        Transform = "transform",
    }
);

token_enum!(
    Ink2016ExtendedBrushPropertyName {
        InkEffects = "inkEffects",
        AnchorX = "anchorX",
        AnchorY = "anchorY",
        ScaleFactor = "scaleFactor",
    }
);

token_enum!(
    Ink2016InkEffectsType {
        None = "none",
        Pencil = "pencil",
        Rainbow = "rainbow",
        Galaxy = "galaxy",
        Gold = "gold",
        Silver = "silver",
        Lava = "lava",
        Ocean = "ocean",
        Rosegold = "rosegold",
        Bronze = "bronze",
    }
);

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ink {
    pub document_id: Option<String>,
    pub items: Vec<InkItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InkItem {
    Annotation(Box<Annotation>),
    AnnotationXML(Box<AnnotationXML>),
    Definitions(Box<Definitions>),
    Context(Box<Context>),
    Trace(Box<Trace>),
    TraceGroup(Box<TraceGroup>),
    TraceView(Box<TraceView>),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Definitions {
    pub items: Vec<DefinitionsItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DefinitionsItem {
    Brush(Box<Brush>),
    Canvas(Box<Canvas>),
    CanvasTransform(Box<CanvasTransform>),
    Context(Box<Context>),
    InkSource(Box<InkSource>),
    Mapping(Box<Mapping>),
    Timestamp(Box<Timestamp>),
    Trace(Box<Trace>),
    TraceFormat(Box<TraceFormat>),
    TraceGroup(Box<TraceGroup>),
    TraceView(Box<TraceView>),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Context {
    pub id: Option<String>,
    pub context_ref: Option<String>,
    pub canvas_ref: Option<String>,
    pub canvas_transform_ref: Option<String>,
    pub trace_format_ref: Option<String>,
    pub ink_source_ref: Option<String>,
    pub brush_ref: Option<String>,
    pub timestamp_ref: Option<String>,
    pub items: Vec<ContextItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContextItem {
    Brush(Box<Brush>),
    Canvas(Box<Canvas>),
    CanvasTransform(Box<CanvasTransform>),
    InkSource(Box<InkSource>),
    Timestamp(Box<Timestamp>),
    TraceFormat(Box<TraceFormat>),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Brush {
    pub id: Option<String>,
    pub brush_ref: Option<String>,
    pub items: Vec<BrushItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BrushItem {
    Annotation(Box<Annotation>),
    AnnotationXML(Box<AnnotationXML>),
    BrushProperty(Box<BrushProperty>),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BrushProperty {
    pub name: Option<String>,
    pub value: Option<String>,
    pub units: Option<String>,
    pub items: Vec<BrushPropertyItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BrushPropertyItem {
    Annotation(Box<Annotation>),
    AnnotationXML(Box<AnnotationXML>),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InkSource {
    pub id: Option<String>,
    pub manufacturer: Option<String>,
    pub model: Option<String>,
    pub serial_no: Option<String>,
    pub specification_ref: Option<String>,
    pub description: Option<String>,
    pub trace_format: Option<Box<TraceFormat>>,
    pub sample_rate: Option<Box<SampleRate>>,
    pub latency: Option<Box<Latency>>,
    pub active_area: Option<Box<ActiveArea>>,
    pub src_property: Vec<SrcProperty>,
    pub channel_properties: Option<Box<ChannelProperties>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TraceFormat {
    pub id: Option<String>,
    pub href: Option<String>,
    pub channel: Vec<Channel>,
    pub intermittent_channels: Option<Box<IntermittentChannels>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IntermittentChannels {
    pub channel: Vec<Channel>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Channel {
    pub id: Option<String>,
    pub name: Option<String>,
    pub type_: Option<String>,
    pub default: Option<String>,
    pub min: Option<String>,
    pub max: Option<String>,
    pub orientation: Option<String>,
    pub respect_to: Option<String>,
    pub units: Option<String>,
    pub mapping: Vec<Mapping>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChannelProperties {
    pub channel_property: Vec<ChannelProperty>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChannelProperty {
    pub channel: Option<String>,
    pub name: Option<String>,
    pub value: Option<String>,
    pub units: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SampleRate {
    pub uniform: Option<String>,
    pub value: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Latency {
    pub value: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ActiveArea {
    pub size: Option<String>,
    pub height: Option<String>,
    pub width: Option<String>,
    pub units: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SrcProperty {
    pub name: Option<String>,
    pub value: Option<String>,
    pub units: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Timestamp {
    pub id: Option<String>,
    pub time: Option<String>,
    pub timestamp_ref: Option<String>,
    pub time_string: Option<String>,
    pub time_offset: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Mapping {
    pub id: Option<String>,
    pub type_: Option<String>,
    pub mapping_ref: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Canvas {
    pub id: Option<String>,
    pub trace_format_ref: Option<String>,
    pub trace_format: Option<Box<TraceFormat>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CanvasTransform {
    pub id: Option<String>,
    pub invertible: Option<String>,
    pub mapping: Vec<Mapping>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Trace {
    pub id: Option<String>,
    pub type_: Option<String>,
    pub continuation: Option<String>,
    pub prior_ref: Option<String>,
    pub context_ref: Option<String>,
    pub brush_ref: Option<String>,
    pub duration: Option<String>,
    pub time_offset: Option<String>,
    pub text: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TraceGroup {
    pub id: Option<String>,
    pub context_ref: Option<String>,
    pub brush_ref: Option<String>,
    pub items: Vec<TraceGroupItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TraceGroupItem {
    Annotation(Box<Annotation>),
    AnnotationXML(Box<AnnotationXML>),
    Trace(Box<Trace>),
    TraceGroup(Box<TraceGroup>),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TraceView {
    pub id: Option<String>,
    pub context_ref: Option<String>,
    pub trace_data_ref: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
    pub items: Vec<TraceViewItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TraceViewItem {
    Annotation(Box<Annotation>),
    AnnotationXML(Box<AnnotationXML>),
    TraceView(Box<TraceView>),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Annotation {
    pub type_: Option<String>,
    pub encoding: Option<String>,
    pub text: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AnnotationXML {
    pub type_: Option<String>,
    pub encoding: Option<String>,
    pub href: Option<String>,
    pub context: Vec<MsinkCtxNode>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Matrix {
    pub id: Option<String>,
    pub text: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MsinkProperty {
    pub type_: Option<String>,
    pub text: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MsinkCtxLink {
    pub direction: Option<MsinkDir>,
    pub ref_: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MsinkCtxNode {
    pub id: Option<String>,
    pub type_: Option<String>,
    pub rotated_bounding_box: Option<XmlList<String>>,
    pub alignment_level: Option<i32>,
    pub content_type: Option<i32>,
    pub ascender: Option<XmlList<String>>,
    pub descender: Option<XmlList<String>>,
    pub baseline: Option<XmlList<String>>,
    pub midline: Option<XmlList<String>>,
    pub custom_recognizer_id: Option<String>,
    pub math_ml: Option<String>,
    pub math_struct: Option<String>,
    pub math_symbol: Option<String>,
    pub begin_modifier_type: Option<String>,
    pub end_modifier_type: Option<String>,
    pub rotation_angle: Option<i32>,
    pub hot_points: Option<XmlList<String>>,
    pub centroid: Option<String>,
    pub semantic_type: Option<String>,
    pub shape_name: Option<String>,
    pub shape_geometry: Option<XmlList<String>>,
    pub property: Vec<MsinkProperty>,
    pub source_link: Vec<MsinkCtxLink>,
    pub destination_link: Vec<MsinkCtxLink>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ActionActionData {
    pub id: Option<String>,
    pub name: Option<String>,
    pub ref_: Option<String>,
    pub transform: Option<Box<Matrix>>,
    pub items: Vec<ActionActionDataItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActionActionDataItem {
    Trace(Box<Trace>),
    TraceView(Box<TraceView>),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ActionActionDataGroup {
    pub id: Option<String>,
    pub name: Option<String>,
    pub action_data: Vec<ActionActionData>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ActionActionProperty {
    pub name: Option<String>,
    pub value: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ActionAction {
    pub id: Option<String>,
    pub type_: Option<String>,
    pub start_time: Option<String>,
    pub property: Vec<ActionActionProperty>,
    pub items: Vec<ActionActionItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActionActionItem {
    ActionData(Box<ActionActionData>),
    ActionDataGroup(Box<ActionActionDataGroup>),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ActionActionGroup {
    pub id: Option<String>,
    pub type_: Option<String>,
    pub start_time: Option<String>,
    pub action: Vec<ActionAction>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ActionActions {
    pub id: Option<String>,
    pub length_unit: Option<String>,
    pub time_unit: Option<String>,
    pub definitions: Option<Box<Definitions>>,
    pub items: Vec<ActionActionsItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActionActionsItem {
    ActionGroup(Box<ActionActionGroup>),
    Action(Box<ActionAction>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Root {
    Ink(Box<Ink>),
    Definitions(Box<Definitions>),
    Trace(Box<Trace>),
    TraceView(Box<TraceView>),
    MsinkContext(Box<MsinkCtxNode>),
    ActionActions(Box<ActionActions>),
}
