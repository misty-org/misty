pub mod schema;

use std::fmt;

use crate::slides::model::color::Color;
use crate::slides::model::d3::{Scene3D, Shape3D};
use crate::slides::model::diagram::schema as m;
use crate::slides::model::diagram::{
    Diagram, DiagramRole, DrawingIdentity, Extension, Extensions, Formatting, Inconsistency,
    NvGroupProps, NvShapeProps, SetAside, ShapeProps,
};
use crate::slides::model::shape::{NodeKind, ObjectId, ShapeNode, Transform};
use crate::slides::model::slide::SlidePart;
use crate::slides::model::text::{CharacterProperties, Text3D, TextBody, TextListStyle};
use crate::slides::model::theme::ShapeStyle;
use crate::slides::ooxml::OoxmlError;
use crate::slides::ooxml::{
    PresentationPackage, Relationship, TargetMode, XmlTree, resolve_internal,
};

use crate::slides::import::color::{Findings as ColorFindings, is_color_element, read_color};
use crate::slides::import::drawing::{
    Ctx, DrawingLimits, is_fill_element, note_dag_siblings, read_effects, read_fill, read_line,
};
use crate::slides::import::presentation::read_positive_size;
use crate::slides::import::properties::{
    Elem, Findings, ImportError, ImportFindingKind as K, ImportLimits, Reader, ns,
};
use crate::slides::import::shape::read_point;
use crate::slides::import::text::{TextCounts, TextReader};
use crate::slides::import::theme::read_shape_style;

pub(crate) mod prelude {
    pub(crate) use super::{
        GraphicBound, Res, SchemaReader, is_color, is_text3d, read_character, read_color_item,
        read_ext_lst, read_formatting, read_identity, read_list_style, read_nv_group,
        read_nv_shape, read_scene3d, read_sp_pr, read_sp3d, read_style, read_text_body,
        read_text3d, read_transform,
    };
    pub(crate) use crate::slides::import::properties::{Elem, ns};
    pub(crate) use crate::slides::model::properties::Lexical;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GraphicLimits {
    pub max_depth: usize,
    pub max_elements: usize,
    pub max_points: usize,
    pub max_connections: usize,
    pub max_layout_nodes: usize,
    pub max_drawing_shapes: usize,
    pub max_traces: usize,
}

impl Default for GraphicLimits {
    fn default() -> Self {
        Self {
            max_depth: 128,
            max_elements: 4_194_304,
            max_points: 65_536,
            max_connections: 131_072,
            max_layout_nodes: 65_536,
            max_drawing_shapes: 65_536,
            max_traces: 262_144,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphicBound {
    Depth,
    Elements,
    Points,
    Connections,
    LayoutNodes,
    DrawingShapes,
    Traces,
}

impl GraphicBound {
    pub fn code(self) -> &'static str {
        match self {
            Self::Depth => "SLIDES-GFX-0001",
            Self::Elements => "SLIDES-GFX-0002",
            Self::Points => "SLIDES-GFX-0003",
            Self::Connections => "SLIDES-GFX-0004",
            Self::LayoutNodes => "SLIDES-GFX-0005",
            Self::DrawingShapes => "SLIDES-GFX-0006",
            Self::Traces => "SLIDES-GFX-0007",
        }
    }

    fn what(self) -> &'static str {
        match self {
            Self::Depth => "nesting",
            Self::Elements => "elements",
            Self::Points => "points",
            Self::Connections => "connections",
            Self::LayoutNodes => "layout nodes",
            Self::DrawingShapes => "drawing shapes",
            Self::Traces => "traces",
        }
    }

    fn limit(self, limits: &GraphicLimits) -> usize {
        match self {
            Self::Depth => limits.max_depth,
            Self::Elements => limits.max_elements,
            Self::Points => limits.max_points,
            Self::Connections => limits.max_connections,
            Self::LayoutNodes => limits.max_layout_nodes,
            Self::DrawingShapes => limits.max_drawing_shapes,
            Self::Traces => limits.max_traces,
        }
    }
}

#[derive(Debug)]
pub enum GraphicError {
    Import(ImportError),
    Bound {
        bound: GraphicBound,
        part: String,
        limit: usize,
    },
}

impl GraphicError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Import(err) => err.code(),
            Self::Bound { bound, .. } => bound.code(),
        }
    }
}

impl fmt::Display for GraphicError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Import(err) => write!(f, "{err}"),
            Self::Bound { bound, part, limit } => write!(
                f,
                "[{}] {part:?}: {} over the limit {limit}",
                bound.code(),
                bound.what()
            ),
        }
    }
}

impl std::error::Error for GraphicError {}

impl From<ImportError> for GraphicError {
    fn from(err: ImportError) -> Self {
        Self::Import(err)
    }
}

impl From<OoxmlError> for GraphicError {
    fn from(err: OoxmlError) -> Self {
        Self::Import(ImportError::from(err))
    }
}

pub(crate) type Res<T> = Result<T, GraphicError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum GraphicFinding {
    PartSetAside,
    MissingPart,
    DuplicatePoint,
    DanglingConnection,
    DanglingPresentation,
    DanglingShape,
    DefinitionMismatch,
    EquationOverLimit,
}

impl GraphicFinding {
    pub fn code(self) -> &'static str {
        match self {
            Self::PartSetAside => "SLIDES-GFF-0001",
            Self::MissingPart => "SLIDES-GFF-0002",
            Self::DuplicatePoint => "SLIDES-GFF-0003",
            Self::DanglingConnection => "SLIDES-GFF-0004",
            Self::DanglingPresentation => "SLIDES-GFF-0005",
            Self::DanglingShape => "SLIDES-GFF-0006",
            Self::DefinitionMismatch => "SLIDES-GFF-0007",
            Self::EquationOverLimit => "SLIDES-GFF-0008",
        }
    }
}

pub(crate) struct SchemaReader<'a, 'r> {
    pub r: &'a mut Reader<'r>,
    pub rels: &'a [Relationship],
    pub color: &'a mut ColorFindings,
    pub text_counts: &'a mut TextCounts,
    pub drawing: DrawingLimits,
    pub limits: GraphicLimits,
    pub depth: usize,
    pub elements: usize,
    points: usize,
    connections: usize,
    layout_nodes: usize,
    drawing_shapes: usize,
    traces: usize,
}

impl<'a, 'r> SchemaReader<'a, 'r> {
    pub(crate) fn new(
        r: &'a mut Reader<'r>,
        rels: &'a [Relationship],
        color: &'a mut ColorFindings,
        text_counts: &'a mut TextCounts,
        drawing: DrawingLimits,
        limits: GraphicLimits,
    ) -> Self {
        Self {
            r,
            rels,
            color,
            text_counts,
            drawing,
            limits,
            depth: 0,
            elements: 0,
            points: 0,
            connections: 0,
            layout_nodes: 0,
            drawing_shapes: 0,
            traces: 0,
        }
    }

    fn over(&self, bound: GraphicBound) -> GraphicError {
        GraphicError::Bound {
            bound,
            part: self.r.part.to_owned(),
            limit: bound.limit(&self.limits),
        }
    }

    pub(crate) fn enter(&mut self) -> Res<()> {
        self.depth = self.depth.saturating_add(1);
        self.elements = self.elements.saturating_add(1);
        if self.depth > self.limits.max_depth {
            return Err(self.over(GraphicBound::Depth));
        }
        if self.elements > self.limits.max_elements {
            return Err(self.over(GraphicBound::Elements));
        }
        Ok(())
    }

    pub(crate) fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    pub(crate) fn charge(&mut self, bound: GraphicBound) -> Res<()> {
        let count = match bound {
            GraphicBound::Points => &mut self.points,
            GraphicBound::Connections => &mut self.connections,
            GraphicBound::LayoutNodes => &mut self.layout_nodes,
            GraphicBound::DrawingShapes => &mut self.drawing_shapes,
            GraphicBound::Traces => &mut self.traces,
            GraphicBound::Depth | GraphicBound::Elements => return Ok(()),
        };
        *count = count.saturating_add(1);
        if *count > bound.limit(&self.limits) {
            return Err(self.over(bound));
        }
        Ok(())
    }

    pub(crate) fn attr_name(&self, el: &Elem, uris: &[&str], local: &str) -> String {
        el.name_of_ns(uris, local).unwrap_or(local).to_owned()
    }

    pub(crate) fn attr<T: Lexical>(&mut self, el: &mut Elem, name: &str) -> Res<Option<T>> {
        Ok(self.r.attr(el, name)?)
    }

    pub(crate) fn attr_required<T: Lexical>(
        &mut self,
        el: &mut Elem,
        name: &str,
    ) -> Res<Option<T>> {
        Ok(self.r.required(el, name, |_| true)?)
    }

    pub(crate) fn attr_range<T: Lexical + PartialOrd>(
        &mut self,
        el: &mut Elem,
        name: &str,
        required: bool,
        range: impl std::ops::RangeBounds<T>,
    ) -> Res<Option<T>> {
        if required {
            Ok(self.r.required(el, name, |v| range.contains(v))?)
        } else {
            Ok(self.r.attr_in(el, name, |v| range.contains(v))?)
        }
    }

    pub(crate) fn attr_member<T: Lexical>(
        &mut self,
        el: &mut Elem,
        name: &str,
        required: bool,
        member: fn(&str, &str) -> bool,
    ) -> Res<Option<T>> {
        let allowed = |value: &T| {
            let text = value.to_lexical();
            let mut tokens = text.split_ascii_whitespace().peekable();
            if tokens.peek().is_none() {
                return true;
            }
            let local = name.rsplit(':').next().unwrap_or(name);
            tokens.all(|t| member(local, t))
        };
        if required {
            Ok(self.r.required(el, name, allowed)?)
        } else {
            Ok(self.r.attr_in(el, name, allowed)?)
        }
    }

    pub(crate) fn rel_attr(&mut self, el: &mut Elem, local: &str) -> Option<String> {
        let value = el.take_ns(ns::REL, local)?;
        if !value.is_empty() && !self.rels.iter().any(|r| r.id == value) {
            self.r.note(K::DanglingRelationship, el, Some(local));
        }
        Some(value)
    }

    pub(crate) fn finish(&mut self, el: &Elem) {
        self.r.finish(el);
    }

    pub(crate) fn children(&self, el: &Elem) -> Res<Vec<Elem>> {
        Ok(self.r.children(el)?)
    }

    pub(crate) fn retained(&mut self, el: &Elem) {
        self.r.retained(el);
    }

    pub(crate) fn duplicate(&mut self, el: &Elem) {
        self.r.note(K::DuplicateElement, el, None);
    }

    pub(crate) fn text<T: Lexical>(&mut self, el: &Elem) -> Res<Option<T>> {
        Ok(self.r.typed_text(el)?)
    }

    pub(crate) fn text_reader(&mut self) -> TextReader<'_, 'r> {
        TextReader {
            r: &mut *self.r,
            rels: self.rels,
            color: &mut *self.color,
            counts: &mut *self.text_counts,
            drawing: self.drawing,
        }
    }

    fn ctx(&mut self) -> Ctx<'_, 'r> {
        Ctx::new(&mut *self.r, self.rels, self.drawing)
    }
}

use crate::slides::model::properties::Lexical;

pub(crate) fn read_sp_pr(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<ShapeProps> {
    c.enter()?;
    let mut e = el.clone();
    let mut out = ShapeProps {
        bw_mode: c.attr(&mut e, "bwMode")?,
        ..ShapeProps::default()
    };
    c.finish(&e);
    let mut slots = std::collections::HashSet::new();
    let mut seen = false;
    for child in c.children(&e)? {
        if child.is(ns::DML, "xfrm") {
            if seen {
                c.duplicate(&child);
            } else {
                seen = true;
                out.transform = Some(read_transform(c, &child)?);
            }
            continue;
        }
        if !c
            .ctx()
            .property(&child, &mut out.properties, false, &mut slots)?
        {
            c.retained(&child);
        }
    }
    note_dag_siblings(c.r, &e, &out.properties);
    c.leave();
    Ok(out)
}

pub(crate) fn read_transform(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<Transform> {
    let mut e = el.clone();
    let mut t = Transform {
        rotation: c.attr(&mut e, "rot")?,
        flip_h: c.attr(&mut e, "flipH")?,
        flip_v: c.attr(&mut e, "flipV")?,
        ..Transform::default()
    };
    c.finish(&e);
    let mut seen = std::collections::HashSet::new();
    for child in c.children(&e)? {
        let name = child.local.as_str();
        if !child.in_namespace(ns::DML) || !matches!(name, "off" | "ext" | "chOff" | "chExt") {
            c.retained(&child);
            continue;
        }
        if !seen.insert(name.to_owned()) {
            c.duplicate(&child);
            continue;
        }
        match name {
            "off" => t.offset = read_point(c.r, &child)?,
            "ext" => t.extent = read_positive_size(c.r, &child)?,
            "chOff" => t.child_offset = read_point(c.r, &child)?,
            _ => t.child_extent = read_positive_size(c.r, &child)?,
        }
    }
    Ok(t)
}

pub(crate) fn read_text_body(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<TextBody> {
    Ok(c.text_reader().body(el)?)
}

pub(crate) fn read_list_style(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<TextListStyle> {
    Ok(c.text_reader().list_style(el)?)
}

pub(crate) fn read_character(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<CharacterProperties> {
    Ok(c.text_reader().character(el)?)
}

pub(crate) fn read_style(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<ShapeStyle> {
    c.finish(el);
    for child in c.children(el)? {
        let known = child.in_namespace(ns::DML)
            && matches!(
                child.local.as_str(),
                "lnRef" | "fillRef" | "effectRef" | "fontRef"
            );
        if !known {
            c.retained(&child);
        }
    }
    Ok(read_shape_style(c.r.tree, el.id, &mut *c.color))
}

pub(crate) fn read_identity(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<DrawingIdentity> {
    let mut e = el.clone();
    let out = DrawingIdentity {
        id: c.attr(&mut e, "id")?,
        name: c.attr(&mut e, "name")?,
        descr: c.attr(&mut e, "descr")?,
        hidden: c.attr(&mut e, "hidden")?,
        title: c.attr(&mut e, "title")?,
    };
    c.finish(&e);
    for child in c.children(&e)? {
        c.retained(&child);
    }
    Ok(out)
}

pub(crate) fn read_nv_shape(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<NvShapeProps> {
    let mut e = el.clone();
    let out = NvShapeProps {
        tx_box: c.attr(&mut e, "txBox")?,
    };
    c.finish(&e);
    for child in c.children(&e)? {
        c.retained(&child);
    }
    Ok(out)
}

pub(crate) fn read_nv_group(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<NvGroupProps> {
    c.finish(el);
    for child in c.children(el)? {
        c.retained(&child);
    }
    Ok(NvGroupProps {})
}

pub(crate) fn read_scene3d(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<Scene3D> {
    let read = c.ctx().guard(el, |x| x.scene3d(el))?;
    Ok(read.unwrap_or_default())
}

pub(crate) fn read_sp3d(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<Shape3D> {
    let read = c.ctx().guard(el, |x| x.sp3d(el))?;
    Ok(read.unwrap_or_default())
}

pub(crate) fn is_text3d(_: &SchemaReader<'_, '_>, el: &Elem) -> bool {
    el.in_namespace(ns::DML) && matches!(el.local.as_str(), "sp3d" | "flatTx")
}

pub(crate) fn read_text3d(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<Option<Text3D>> {
    if el.local == "sp3d" {
        let read = c.ctx().guard(el, |x| x.sp3d(el))?;
        Ok(read.map(|s| Text3D::Shape(Box::new(s))))
    } else {
        let read = c.ctx().guard(el, |x| x.flat_text(el))?;
        Ok(read.map(Text3D::Flat))
    }
}

pub(crate) fn is_color(c: &SchemaReader<'_, '_>, el: &Elem) -> bool {
    is_color_element(c.r.tree, el.id)
}

pub(crate) fn read_color_item(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<Option<Color>> {
    c.enter()?;
    let out = read_color(c.r.tree, el.id, &mut *c.color);
    c.leave();
    Ok(out)
}

pub(crate) fn read_formatting(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<Formatting> {
    c.finish(el);
    let mut out = Formatting::default();
    for child in c.children(el)? {
        if is_fill_element(&child) && out.fill.is_none() {
            out.fill = read_fill(c.r, c.rels, c.drawing, &child)?;
        } else if child.is(ns::DML, "ln") && out.line.is_none() {
            out.line = read_line(c.r, c.rels, c.drawing, &child)?;
        } else if child.in_namespace(ns::DML)
            && matches!(child.local.as_str(), "effectLst" | "effectDag")
            && out.effects.is_none()
        {
            out.effects = read_effects(c.r, c.rels, c.drawing, &child)?;
        } else {
            c.retained(&child);
        }
    }
    Ok(out)
}

pub(crate) fn read_ext_lst(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<Extensions> {
    c.enter()?;
    c.finish(el);
    let mut out = Extensions::default();
    for ext in c.children(el)? {
        if !ext.is(ns::DML, "ext") {
            c.retained(&ext);
            continue;
        }
        let mut e = ext.clone();
        let uri: Option<String> = c.attr(&mut e, "uri")?;
        c.finish(&e);
        let mut known = false;
        for inner in c.children(&e)? {
            if !known
                && schema::is_root(&inner)
                && let Some(body) = schema::read_root(c, &inner)?
            {
                out.items.push(Extension {
                    uri: uri.clone(),
                    body,
                });
                known = true;
                continue;
            }
            c.retained(&inner);
        }
    }
    c.leave();
    Ok(out)
}

pub fn import_diagram_root(
    tree: &XmlTree,
    part: &str,
    rels: &[Relationship],
    limits: &GraphicLimits,
    import_limits: &ImportLimits,
    findings: &mut Findings,
) -> Result<Option<m::Root>, GraphicError> {
    let mut r = Reader::new(tree, part, import_limits, findings);
    let root = Elem::root(tree, part).map_err(ImportError::from)?;
    let mut color = ColorFindings::default();
    let mut counts = TextCounts::default();
    let mut c = SchemaReader::new(
        &mut r,
        rels,
        &mut color,
        &mut counts,
        DrawingLimits::default(),
        *limits,
    );
    schema::read_root(&mut c, &root)
}

pub(crate) fn resolve_rel(package: &PresentationPackage, source: &str, id: &str) -> Option<String> {
    let rel = package
        .relationships_of(source)
        .iter()
        .find(|r| r.id == id)?;
    if rel.mode != TargetMode::Internal {
        return None;
    }
    let target = resolve_internal(source, &rel.target)?;
    let key = crate::slides::ooxml::part_name_key(&target)?;
    package
        .part_names()
        .into_iter()
        .find(|n| crate::slides::ooxml::part_name_key(n).as_deref() == Some(&key))
}

pub(crate) fn read_tree(
    package: &mut PresentationPackage,
    part: &str,
) -> Result<XmlTree, GraphicError> {
    let limits = *package.limits();
    let bytes = package.read_xml_part(part)?;
    Ok(XmlTree::parse(&bytes, part, &limits)?)
}

fn set_aside(
    diagram: &mut Diagram,
    role: DiagramRole,
    part: &str,
    code: &str,
    findings: &mut Findings,
) {
    findings.note(
        K::Graphic(GraphicFinding::PartSetAside),
        part,
        part_root(role),
        None,
    );
    diagram.set_aside.push((
        role,
        SetAside {
            part: part.to_owned(),
            code: code.to_owned(),
        },
    ));
}

fn part_root(role: DiagramRole) -> &'static str {
    match role {
        DiagramRole::Data => "dataModel",
        DiagramRole::Layout => "layoutDef",
        DiagramRole::Style => "styleDef",
        DiagramRole::Colors => "colorsDef",
        DiagramRole::Drawing => "drawing",
    }
}

pub fn import_diagram(
    package: &mut PresentationPackage,
    slide_part: &str,
    rel_ids: &m::RelIds,
    limits: &GraphicLimits,
    import_limits: &ImportLimits,
    findings: &mut Findings,
) -> Diagram {
    let mut diagram = Diagram::default();
    let links = [
        (DiagramRole::Data, rel_ids.dm.as_deref()),
        (DiagramRole::Layout, rel_ids.lo.as_deref()),
        (DiagramRole::Style, rel_ids.qs.as_deref()),
        (DiagramRole::Colors, rel_ids.cs.as_deref()),
    ];
    for (role, id) in links {
        read_role(
            package,
            slide_part,
            role,
            id,
            limits,
            import_limits,
            findings,
            &mut diagram,
        );
    }
    let drawing_rel = diagram
        .data
        .as_ref()
        .and_then(|d| d.ext_lst.as_deref())
        .and_then(|l| {
            l.items.iter().find_map(|e| match &e.body {
                m::Root::DspDataModelExt(x) => x.rel_id.clone(),
                _ => None,
            })
        });
    read_role(
        package,
        slide_part,
        DiagramRole::Drawing,
        drawing_rel.as_deref(),
        limits,
        import_limits,
        findings,
        &mut diagram,
    );
    let at = diagram
        .part(DiagramRole::Data)
        .unwrap_or(slide_part)
        .to_owned();
    for fault in diagram.inconsistencies() {
        let (kind, element) = match fault {
            Inconsistency::MissingPart(role) => {
                if diagram.is_set_aside(role) {
                    continue;
                }
                (GraphicFinding::MissingPart, part_root(role))
            }
            Inconsistency::DuplicatePoint => (GraphicFinding::DuplicatePoint, "pt"),
            Inconsistency::DanglingConnection => (GraphicFinding::DanglingConnection, "cxn"),
            Inconsistency::DanglingPresentation => (GraphicFinding::DanglingPresentation, "prSet"),
            Inconsistency::DanglingShape => (GraphicFinding::DanglingShape, "sp"),
            Inconsistency::DefinitionMismatch(_) => (GraphicFinding::DefinitionMismatch, "prSet"),
        };
        findings.note(K::Graphic(kind), &at, element, None);
    }
    diagram
}

#[allow(clippy::too_many_arguments)]
fn read_role(
    package: &mut PresentationPackage,
    slide_part: &str,
    role: DiagramRole,
    id: Option<&str>,
    limits: &GraphicLimits,
    import_limits: &ImportLimits,
    findings: &mut Findings,
    diagram: &mut Diagram,
) {
    let Some(id) = id else {
        return;
    };
    let Some(part) = resolve_rel(package, slide_part, id) else {
        findings.note(
            K::DanglingRelationship,
            slide_part,
            part_root(role),
            Some("r:id"),
        );
        return;
    };
    diagram.parts.push((role, part.clone()));
    let tree = match read_tree(package, &part) {
        Ok(tree) => tree,
        Err(err) => return set_aside(diagram, role, &part, err.code(), findings),
    };
    let rels = package.relationships_of(&part).to_vec();
    let read = import_diagram_root(&tree, &part, &rels, limits, import_limits, findings);
    let root = match read {
        Ok(Some(root)) => root,
        Ok(None) => return set_aside(diagram, role, &part, "SLIDES-IMP-0003", findings),
        Err(err) => return set_aside(diagram, role, &part, err.code(), findings),
    };
    match (role, root) {
        (DiagramRole::Data, m::Root::DataModel(v)) => diagram.data = Some(*v),
        (DiagramRole::Layout, m::Root::LayoutDef(v)) => diagram.layout = Some(*v),
        (DiagramRole::Style, m::Root::StyleDef(v)) => diagram.style = Some(*v),
        (DiagramRole::Colors, m::Root::ColorsDef(v)) => diagram.colors = Some(*v),
        (DiagramRole::Drawing, m::Root::DspDrawing(v)) => diagram.drawing = Some(*v),
        _ => set_aside(diagram, role, &part, "SLIDES-IMP-0003", findings),
    }
}

pub fn import_slide_diagrams(
    package: &mut PresentationPackage,
    slide_part: &str,
    part: &SlidePart,
    limits: &GraphicLimits,
    import_limits: &ImportLimits,
    findings: &mut Findings,
) -> Vec<(ObjectId, Diagram)> {
    let mut out = Vec::new();
    for node in part
        .shape_tree()
        .into_iter()
        .flat_map(ShapeNode::descendants)
    {
        if node.kind != NodeKind::GraphicFrame {
            continue;
        }
        if let Some(ids) = node.diagram.as_deref() {
            out.push((
                node.id,
                import_diagram(package, slide_part, ids, limits, import_limits, findings),
            ));
        }
    }
    out
}
