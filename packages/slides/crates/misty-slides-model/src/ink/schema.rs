// Generated once from the schema by a tool that is not in this repository. Edit by hand, with care.
//! `ink`: every type of its schema, as plain typed values.

use crate::diagram::XmlList;
use crate::properties::token_enum;

token_enum!(
    /// `msink:ST_KnownCtxNodeType`.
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
    /// `msink:ST_Dir`.
    MsinkDir {
        To = "to",
        From = "from",
        With = "with",
    }
);

token_enum!(
    /// `msink:ST_KnownSemanticType`.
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
    /// `iact:ST_DataNameReserved`.
    ActionDataNameReserved {
        Stroke = "stroke",
        Path = "path",
        Target = "target",
    }
);

token_enum!(
    /// `iact:ST_PropertyNameReserved`.
    ActionPropertyNameReserved {
        DataType = "dataType",
        Style = "style",
    }
);

token_enum!(
    /// `iact:ST_PropertyValueReserved`.
    ActionPropertyValueReserved {
        Ink = "ink",
        PointEraser = "pointEraser",
        StrokeEraser = "strokeEraser",
        Instant = "instant",
    }
);

token_enum!(
    /// `iact:ST_ActionTypeReserved`.
    ActionActionTypeReserved {
        Add = "add",
        Remove = "remove",
        Transform = "transform",
    }
);

token_enum!(
    /// `inkeffects:ST_ExtendedBrushPropertyName`.
    Ink2016ExtendedBrushPropertyName {
        InkEffects = "inkEffects",
        AnchorX = "anchorX",
        AnchorY = "anchorY",
        ScaleFactor = "scaleFactor",
    }
);

token_enum!(
    /// `inkeffects:ST_InkEffectsType`.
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

/// `inkml:CT_Ink`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ink {
    /// `@documentID`.
    pub document_id: Option<String>,
    /// The repeating choice, in file order.
    pub items: Vec<InkItem>,
}

/// One child of `inkml:CT_Ink`'s repeating choice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InkItem {
    /// `annotation`.
    Annotation(Box<Annotation>),
    /// `annotationXML`.
    AnnotationXML(Box<AnnotationXML>),
    /// `definitions`.
    Definitions(Box<Definitions>),
    /// `context`.
    Context(Box<Context>),
    /// `trace`.
    Trace(Box<Trace>),
    /// `traceGroup`.
    TraceGroup(Box<TraceGroup>),
    /// `traceView`.
    TraceView(Box<TraceView>),
}

/// `inkml:CT_Definitions`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Definitions {
    /// The repeating choice, in file order.
    pub items: Vec<DefinitionsItem>,
}

/// One child of `inkml:CT_Definitions`'s repeating choice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DefinitionsItem {
    /// `brush`.
    Brush(Box<Brush>),
    /// `canvas`.
    Canvas(Box<Canvas>),
    /// `canvasTransform`.
    CanvasTransform(Box<CanvasTransform>),
    /// `context`.
    Context(Box<Context>),
    /// `inkSource`.
    InkSource(Box<InkSource>),
    /// `mapping`.
    Mapping(Box<Mapping>),
    /// `timestamp`.
    Timestamp(Box<Timestamp>),
    /// `trace`.
    Trace(Box<Trace>),
    /// `traceFormat`.
    TraceFormat(Box<TraceFormat>),
    /// `traceGroup`.
    TraceGroup(Box<TraceGroup>),
    /// `traceView`.
    TraceView(Box<TraceView>),
}

/// `inkml:CT_Context`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Context {
    /// `@id`.
    pub id: Option<String>,
    /// `@contextRef`.
    pub context_ref: Option<String>,
    /// `@canvasRef`.
    pub canvas_ref: Option<String>,
    /// `@canvasTransformRef`.
    pub canvas_transform_ref: Option<String>,
    /// `@traceFormatRef`.
    pub trace_format_ref: Option<String>,
    /// `@inkSourceRef`.
    pub ink_source_ref: Option<String>,
    /// `@brushRef`.
    pub brush_ref: Option<String>,
    /// `@timestampRef`.
    pub timestamp_ref: Option<String>,
    /// The repeating choice, in file order.
    pub items: Vec<ContextItem>,
}

/// One child of `inkml:CT_Context`'s repeating choice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContextItem {
    /// `brush`.
    Brush(Box<Brush>),
    /// `canvas`.
    Canvas(Box<Canvas>),
    /// `canvasTransform`.
    CanvasTransform(Box<CanvasTransform>),
    /// `inkSource`.
    InkSource(Box<InkSource>),
    /// `timestamp`.
    Timestamp(Box<Timestamp>),
    /// `traceFormat`.
    TraceFormat(Box<TraceFormat>),
}

/// `inkml:CT_Brush`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Brush {
    /// `@id`.
    pub id: Option<String>,
    /// `@brushRef`.
    pub brush_ref: Option<String>,
    /// The repeating choice, in file order.
    pub items: Vec<BrushItem>,
}

/// One child of `inkml:CT_Brush`'s repeating choice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BrushItem {
    /// `annotation`.
    Annotation(Box<Annotation>),
    /// `annotationXML`.
    AnnotationXML(Box<AnnotationXML>),
    /// `brushProperty`.
    BrushProperty(Box<BrushProperty>),
}

/// `inkml:CT_BrushProperty`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BrushProperty {
    /// `@name`.
    pub name: Option<String>,
    /// `@value`.
    pub value: Option<String>,
    /// `@units`.
    pub units: Option<String>,
    /// The repeating choice, in file order.
    pub items: Vec<BrushPropertyItem>,
}

/// One child of `inkml:CT_BrushProperty`'s repeating choice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BrushPropertyItem {
    /// `annotation`.
    Annotation(Box<Annotation>),
    /// `annotationXML`.
    AnnotationXML(Box<AnnotationXML>),
}

/// `inkml:CT_InkSource`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InkSource {
    /// `@id`.
    pub id: Option<String>,
    /// `@manufacturer`.
    pub manufacturer: Option<String>,
    /// `@model`.
    pub model: Option<String>,
    /// `@serialNo`.
    pub serial_no: Option<String>,
    /// `@specificationRef`.
    pub specification_ref: Option<String>,
    /// `@description`.
    pub description: Option<String>,
    /// `traceFormat`.
    pub trace_format: Option<Box<TraceFormat>>,
    /// `sampleRate`.
    pub sample_rate: Option<Box<SampleRate>>,
    /// `latency`.
    pub latency: Option<Box<Latency>>,
    /// `activeArea`.
    pub active_area: Option<Box<ActiveArea>>,
    /// `srcProperty`.
    pub src_property: Vec<SrcProperty>,
    /// `channelProperties`.
    pub channel_properties: Option<Box<ChannelProperties>>,
}

/// `inkml:CT_TraceFormat`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TraceFormat {
    /// `@id`.
    pub id: Option<String>,
    /// `@href`.
    pub href: Option<String>,
    /// `channel`.
    pub channel: Vec<Channel>,
    /// `intermittentChannels`.
    pub intermittent_channels: Option<Box<IntermittentChannels>>,
}

/// `inkml:CT_IntermittentChannels`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IntermittentChannels {
    /// `channel`.
    pub channel: Vec<Channel>,
}

/// `inkml:CT_Channel`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Channel {
    /// `@id`.
    pub id: Option<String>,
    /// `@name`.
    pub name: Option<String>,
    /// `@type`.
    pub type_: Option<String>,
    /// `@default`.
    pub default: Option<String>,
    /// `@min`.
    pub min: Option<String>,
    /// `@max`.
    pub max: Option<String>,
    /// `@orientation`.
    pub orientation: Option<String>,
    /// `@respectTo`.
    pub respect_to: Option<String>,
    /// `@units`.
    pub units: Option<String>,
    /// `mapping`.
    pub mapping: Vec<Mapping>,
}

/// `inkml:CT_ChannelProperties`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChannelProperties {
    /// `channelProperty`.
    pub channel_property: Vec<ChannelProperty>,
}

/// `inkml:CT_ChannelProperty`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChannelProperty {
    /// `@channel`.
    pub channel: Option<String>,
    /// `@name`.
    pub name: Option<String>,
    /// `@value`.
    pub value: Option<String>,
    /// `@units`.
    pub units: Option<String>,
}

/// `inkml:CT_SampleRate`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SampleRate {
    /// `@uniform`.
    pub uniform: Option<String>,
    /// `@value`.
    pub value: Option<String>,
}

/// `inkml:CT_Latency`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Latency {
    /// `@value`.
    pub value: Option<String>,
}

/// `inkml:CT_ActiveArea`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ActiveArea {
    /// `@size`.
    pub size: Option<String>,
    /// `@height`.
    pub height: Option<String>,
    /// `@width`.
    pub width: Option<String>,
    /// `@units`.
    pub units: Option<String>,
}

/// `inkml:CT_SrcProperty`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SrcProperty {
    /// `@name`.
    pub name: Option<String>,
    /// `@value`.
    pub value: Option<String>,
    /// `@units`.
    pub units: Option<String>,
}

/// `inkml:CT_Timestamp`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Timestamp {
    /// `@id`.
    pub id: Option<String>,
    /// `@time`.
    pub time: Option<String>,
    /// `@timestampRef`.
    pub timestamp_ref: Option<String>,
    /// `@timeString`.
    pub time_string: Option<String>,
    /// `@timeOffset`.
    pub time_offset: Option<String>,
}

/// `inkml:CT_Mapping`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Mapping {
    /// `@id`.
    pub id: Option<String>,
    /// `@type`.
    pub type_: Option<String>,
    /// `@mappingRef`.
    pub mapping_ref: Option<String>,
}

/// `inkml:CT_Canvas`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Canvas {
    /// `@id`.
    pub id: Option<String>,
    /// `@traceFormatRef`.
    pub trace_format_ref: Option<String>,
    /// `traceFormat`.
    pub trace_format: Option<Box<TraceFormat>>,
}

/// `inkml:CT_CanvasTransform`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CanvasTransform {
    /// `@id`.
    pub id: Option<String>,
    /// `@invertible`.
    pub invertible: Option<String>,
    /// `mapping`.
    pub mapping: Vec<Mapping>,
}

/// `inkml:CT_Trace`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Trace {
    /// `@id`.
    pub id: Option<String>,
    /// `@type`.
    pub type_: Option<String>,
    /// `@continuation`.
    pub continuation: Option<String>,
    /// `@priorRef`.
    pub prior_ref: Option<String>,
    /// `@contextRef`.
    pub context_ref: Option<String>,
    /// `@brushRef`.
    pub brush_ref: Option<String>,
    /// `@duration`.
    pub duration: Option<String>,
    /// `@timeOffset`.
    pub time_offset: Option<String>,
    /// The element's text.
    pub text: Option<String>,
}

/// `inkml:CT_TraceGroup`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TraceGroup {
    /// `@id`.
    pub id: Option<String>,
    /// `@contextRef`.
    pub context_ref: Option<String>,
    /// `@brushRef`.
    pub brush_ref: Option<String>,
    /// The repeating choice, in file order.
    pub items: Vec<TraceGroupItem>,
}

/// One child of `inkml:CT_TraceGroup`'s repeating choice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TraceGroupItem {
    /// `annotation`.
    Annotation(Box<Annotation>),
    /// `annotationXML`.
    AnnotationXML(Box<AnnotationXML>),
    /// `trace`.
    Trace(Box<Trace>),
    /// `traceGroup`.
    TraceGroup(Box<TraceGroup>),
}

/// `inkml:CT_TraceView`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TraceView {
    /// `@id`.
    pub id: Option<String>,
    /// `@contextRef`.
    pub context_ref: Option<String>,
    /// `@traceDataRef`.
    pub trace_data_ref: Option<String>,
    /// `@from`.
    pub from: Option<String>,
    /// `@to`.
    pub to: Option<String>,
    /// The repeating choice, in file order.
    pub items: Vec<TraceViewItem>,
}

/// One child of `inkml:CT_TraceView`'s repeating choice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TraceViewItem {
    /// `annotation`.
    Annotation(Box<Annotation>),
    /// `annotationXML`.
    AnnotationXML(Box<AnnotationXML>),
    /// `traceView`.
    TraceView(Box<TraceView>),
}

/// `inkml:CT_Annotation`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Annotation {
    /// `@type`.
    pub type_: Option<String>,
    /// `@encoding`.
    pub encoding: Option<String>,
    /// The element's text.
    pub text: Option<String>,
}

/// `inkml:CT_AnnotationXML`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AnnotationXML {
    /// `@type`.
    pub type_: Option<String>,
    /// `@encoding`.
    pub encoding: Option<String>,
    /// `@href`.
    pub href: Option<String>,
    /// `context`.
    pub context: Vec<MsinkCtxNode>,
}

/// `inkml:CT_Matrix`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Matrix {
    /// `@id`.
    pub id: Option<String>,
    /// The element's text.
    pub text: Option<String>,
}

/// `msink:CT_Property`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MsinkProperty {
    /// `@type`.
    pub type_: Option<String>,
    /// The element's text.
    pub text: Option<String>,
}

/// `msink:CT_CtxLink`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MsinkCtxLink {
    /// `@direction`.
    pub direction: Option<MsinkDir>,
    /// `@ref`.
    pub ref_: Option<String>,
}

/// `msink:CT_CtxNode`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MsinkCtxNode {
    /// `@id`.
    pub id: Option<String>,
    /// `@type`.
    pub type_: Option<String>,
    /// `@rotatedBoundingBox`.
    pub rotated_bounding_box: Option<XmlList<String>>,
    /// `@alignmentLevel`.
    pub alignment_level: Option<i32>,
    /// `@contentType`.
    pub content_type: Option<i32>,
    /// `@ascender`.
    pub ascender: Option<XmlList<String>>,
    /// `@descender`.
    pub descender: Option<XmlList<String>>,
    /// `@baseline`.
    pub baseline: Option<XmlList<String>>,
    /// `@midline`.
    pub midline: Option<XmlList<String>>,
    /// `@customRecognizerId`.
    pub custom_recognizer_id: Option<String>,
    /// `@mathML`.
    pub math_ml: Option<String>,
    /// `@mathStruct`.
    pub math_struct: Option<String>,
    /// `@mathSymbol`.
    pub math_symbol: Option<String>,
    /// `@beginModifierType`.
    pub begin_modifier_type: Option<String>,
    /// `@endModifierType`.
    pub end_modifier_type: Option<String>,
    /// `@rotationAngle`.
    pub rotation_angle: Option<i32>,
    /// `@hotPoints`.
    pub hot_points: Option<XmlList<String>>,
    /// `@centroid`.
    pub centroid: Option<String>,
    /// `@semanticType`.
    pub semantic_type: Option<String>,
    /// `@shapeName`.
    pub shape_name: Option<String>,
    /// `@shapeGeometry`.
    pub shape_geometry: Option<XmlList<String>>,
    /// `property`.
    pub property: Vec<MsinkProperty>,
    /// `sourceLink`.
    pub source_link: Vec<MsinkCtxLink>,
    /// `destinationLink`.
    pub destination_link: Vec<MsinkCtxLink>,
}

/// `iact:CT_ActionData`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ActionActionData {
    /// `@id`.
    pub id: Option<String>,
    /// `@name`.
    pub name: Option<String>,
    /// `@ref`.
    pub ref_: Option<String>,
    /// `transform`.
    pub transform: Option<Box<Matrix>>,
    /// The repeating choice, in file order.
    pub items: Vec<ActionActionDataItem>,
}

/// One child of `iact:CT_ActionData`'s repeating choice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActionActionDataItem {
    /// `trace`.
    Trace(Box<Trace>),
    /// `traceView`.
    TraceView(Box<TraceView>),
}

/// `iact:CT_ActionDataGroup`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ActionActionDataGroup {
    /// `@id`.
    pub id: Option<String>,
    /// `@name`.
    pub name: Option<String>,
    /// `actionData`.
    pub action_data: Vec<ActionActionData>,
}

/// `iact:CT_ActionProperty`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ActionActionProperty {
    /// `@name`.
    pub name: Option<String>,
    /// `@value`.
    pub value: Option<String>,
}

/// `iact:CT_Action`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ActionAction {
    /// `@id`.
    pub id: Option<String>,
    /// `@type`.
    pub type_: Option<String>,
    /// `@startTime`.
    pub start_time: Option<String>,
    /// `property`.
    pub property: Vec<ActionActionProperty>,
    /// The repeating choice, in file order.
    pub items: Vec<ActionActionItem>,
}

/// One child of `iact:CT_Action`'s repeating choice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActionActionItem {
    /// `actionData`.
    ActionData(Box<ActionActionData>),
    /// `actionDataGroup`.
    ActionDataGroup(Box<ActionActionDataGroup>),
}

/// `iact:CT_ActionGroup`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ActionActionGroup {
    /// `@id`.
    pub id: Option<String>,
    /// `@type`.
    pub type_: Option<String>,
    /// `@startTime`.
    pub start_time: Option<String>,
    /// `action`.
    pub action: Vec<ActionAction>,
}

/// `iact:CT_Actions`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ActionActions {
    /// `@id`.
    pub id: Option<String>,
    /// `@lengthUnit`.
    pub length_unit: Option<String>,
    /// `@timeUnit`.
    pub time_unit: Option<String>,
    /// `definitions`.
    pub definitions: Option<Box<Definitions>>,
    /// The repeating choice, in file order.
    pub items: Vec<ActionActionsItem>,
}

/// One child of `iact:CT_Actions`'s repeating choice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActionActionsItem {
    /// `actionGroup`.
    ActionGroup(Box<ActionActionGroup>),
    /// `action`.
    Action(Box<ActionAction>),
}

/// A part or element of `ink` that can stand alone, by its root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Root {
    /// `inkml:ink`.
    Ink(Box<Ink>),
    /// `inkml:definitions`.
    Definitions(Box<Definitions>),
    /// `inkml:trace`.
    Trace(Box<Trace>),
    /// `inkml:traceView`.
    TraceView(Box<TraceView>),
    /// `msink:context`.
    MsinkContext(Box<MsinkCtxNode>),
    /// `iact:actions`.
    ActionActions(Box<ActionActions>),
}
