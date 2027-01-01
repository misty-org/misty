use std::collections::{HashMap, HashSet};
use std::fmt;

use crate::slides::model::presentation::Presentation;
use crate::slides::model::shape::ObjectId;
use crate::slides::model::slide::{
    Background, BackgroundFill, BackgroundProperties, CommonSlideData, DeckStructure, HeaderFooter,
    MasterTextStyles, PartEntry, SLIDE_LAYOUT_ID_MIN, SlideKind, SlideLayoutId, SlidePart,
    SlideParts,
};
use crate::slides::ooxml::{
    OoxmlError, PresentationPackage, Relationship, TargetMode, XmlTree, part_name_key,
    resolve_compatibility, resolve_internal,
};

use crate::slides::import::chart::ChartLimits;
use crate::slides::import::color::Findings as ColorFindings;
use crate::slides::import::drawing::DrawingLimits;
use crate::slides::import::presentation::is_optional_part_fault;
use crate::slides::import::properties::{
    Elem, Findings, ImportError, ImportFindingKind as K, ImportLimits, Reader, ns,
};
use crate::slides::import::shape::{ShapeReader, SourceMap};
use crate::slides::import::table::{
    TableBound, TableCounts, TableLimits, check_style_references, read_deck_table_styles,
};
use crate::slides::import::text::{TextCounts, TextReader};
use crate::slides::import::theme::{
    read_color_map, read_color_map_override, read_style_matrix_ref,
};
use crate::slides::import::timing::{MotionReader, TimingLimits, branch_index, check_references};

const TRANSITIONAL_RELS: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";
const STRICT_RELS: &str = "http://purl.oclc.org/ooxml/officeDocument/relationships/";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlideLimits {
    pub max_shapes_per_part: usize,
    pub max_group_depth: usize,
    pub max_slides: usize,
    pub max_parts: usize,
    pub max_layout_ids: usize,
    pub table: TableLimits,
    pub chart: ChartLimits,
    pub drawing: DrawingLimits,
    pub timing: TimingLimits,
}

impl Default for SlideLimits {
    fn default() -> Self {
        Self {
            max_shapes_per_part: 100_000,
            max_group_depth: 64,
            max_slides: 100_000,
            max_parts: 250_000,
            max_layout_ids: 10_000,
            table: TableLimits::default(),
            chart: ChartLimits::default(),
            drawing: DrawingLimits::default(),
            timing: TimingLimits::default(),
        }
    }
}

#[derive(Debug)]
#[non_exhaustive]
pub enum SlideError {
    Import(ImportError),
    TooManyShapes {
        part: String,
        limit: usize,
    },
    GroupTooDeep {
        part: String,
        limit: usize,
    },
    TooManySlides {
        limit: usize,
    },
    TooManyParts {
        what: &'static str,
        limit: usize,
    },
    NoSuchPart {
        ordinal: u32,
    },
    Table {
        bound: TableBound,
        part: String,
        limit: usize,
    },
}

impl SlideError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Import(err) => err.code(),
            Self::TooManyShapes { .. } => "SLIDES-SLD-0001",
            Self::GroupTooDeep { .. } => "SLIDES-SLD-0002",
            Self::TooManySlides { .. } => "SLIDES-SLD-0003",
            Self::TooManyParts { .. } => "SLIDES-SLD-0004",
            Self::NoSuchPart { .. } => "SLIDES-SLD-0005",
            Self::Table { bound, .. } => bound.code(),
        }
    }
}

impl fmt::Display for SlideError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let code = self.code();
        match self {
            Self::Import(err) => write!(f, "{err}"),
            Self::TooManyShapes { part, limit } => {
                write!(f, "[{code}] {part:?}: more than {limit} shapes")
            }
            Self::GroupTooDeep { part, limit } => {
                write!(f, "[{code}] {part:?}: groups nested deeper than {limit}")
            }
            Self::TooManySlides { limit } => write!(f, "[{code}] more than {limit} slides"),
            Self::TooManyParts { what, limit } => {
                write!(f, "[{code}] {what} over the limit {limit}")
            }
            Self::NoSuchPart { ordinal } => write!(f, "[{code}] no part {ordinal}"),
            Self::Table { bound, part, limit } => {
                write!(
                    f,
                    "[{code}] {part:?}: {} over the limit {limit}",
                    bound.what()
                )
            }
        }
    }
}

impl std::error::Error for SlideError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Import(err) => Some(err),
            _ => None,
        }
    }
}

impl From<ImportError> for SlideError {
    fn from(err: ImportError) -> Self {
        Self::Import(err)
    }
}

impl From<OoxmlError> for SlideError {
    fn from(err: OoxmlError) -> Self {
        Self::Import(ImportError::Ooxml(err))
    }
}

pub fn is_part_fault(err: &SlideError) -> bool {
    matches!(err, SlideError::Import(e) if is_optional_part_fault(e))
}

fn is_too_deep(err: &SlideError) -> bool {
    matches!(
        err,
        SlideError::Import(ImportError::Ooxml(OoxmlError::TooDeep { .. }))
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedPart {
    pub value: SlidePart,
    pub findings: Findings,
    pub color_findings: ColorFindings,
    pub damaged: bool,
}

fn finish_children(r: &mut Reader<'_>, el: &Elem) -> Result<(), SlideError> {
    for child in r.children(el)? {
        r.retained(&child);
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub fn import_slide_part(
    tree: &XmlTree,
    part: &str,
    rels: &[Relationship],
    kind: SlideKind,
    ordinal: u32,
    limits: &SlideLimits,
    import_limits: &ImportLimits,
    findings: &mut Findings,
    color: &mut ColorFindings,
) -> Result<SlidePart, SlideError> {
    read_part(
        tree,
        part,
        rels,
        kind,
        ordinal,
        limits,
        import_limits,
        findings,
        color,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn import_slide_part_mapped(
    tree: &XmlTree,
    part: &str,
    rels: &[Relationship],
    kind: SlideKind,
    ordinal: u32,
    limits: &SlideLimits,
    import_limits: &ImportLimits,
) -> Result<(SlidePart, Elem, SourceMap), SlideError> {
    let mut findings = Findings::new(import_limits.max_findings);
    let mut color = ColorFindings::default();
    let mut map = SourceMap::default();
    let value = read_part(
        tree,
        part,
        rels,
        kind,
        ordinal,
        limits,
        import_limits,
        &mut findings,
        &mut color,
        Some(&mut map),
    )?;
    let root = Elem::root(tree, part)?;
    Ok((value, root, map))
}

#[allow(clippy::too_many_arguments)]
fn read_part(
    tree: &XmlTree,
    part: &str,
    rels: &[Relationship],
    kind: SlideKind,
    ordinal: u32,
    limits: &SlideLimits,
    import_limits: &ImportLimits,
    findings: &mut Findings,
    color: &mut ColorFindings,
    mut map: Option<&mut SourceMap>,
) -> Result<SlidePart, SlideError> {
    let compatibility = resolve_compatibility(tree);
    let mut reader = Reader::new(tree, part, import_limits, findings);
    let r = &mut reader;
    let mut root = r.root(ns::PML, kind.root())?;
    let mut p = SlidePart::new(ObjectId::part(ordinal), kind);
    if matches!(
        kind,
        SlideKind::Slide | SlideKind::Layout | SlideKind::Notes
    ) {
        p.show_master_shapes = r.attr(&mut root, "showMasterSp")?;
        p.show_master_placeholder_animations = r.attr(&mut root, "showMasterPhAnim")?;
    }
    match kind {
        SlideKind::Slide => p.show = r.attr(&mut root, "show")?,
        SlideKind::Layout => {
            p.matching_name = r.attr(&mut root, "matchingName")?;
            p.layout_type = r.attr(&mut root, "type")?;
            p.preserve = r.attr(&mut root, "preserve")?;
            p.user_drawn = r.attr(&mut root, "userDrawn")?;
        }
        SlideKind::Master => p.preserve = r.attr(&mut root, "preserve")?,
        _ => {}
    }
    r.finish(&root);
    let mut seen = HashSet::new();
    let has_motion = matches!(
        kind,
        SlideKind::Slide | SlideKind::Layout | SlideKind::Master
    );
    let branches = branch_index(&compatibility.alternates);
    for el in r.children(&root)? {
        if has_motion
            && MotionReader::new(&mut *r, rels, &mut *color, limits.timing, &branches)
                .root_child(&el, &mut p)
        {
            continue;
        }
        if !el.in_namespace(ns::PML) {
            r.retained(&el);
            continue;
        }
        let name = el.local.as_str();
        let modelled = match name {
            "cSld" => true,
            "clrMap" => kind.is_top_level(),
            "clrMapOvr" => !kind.is_top_level(),
            "hf" => matches!(
                kind,
                SlideKind::Layout
                    | SlideKind::Master
                    | SlideKind::NotesMaster
                    | SlideKind::HandoutMaster
            ),
            "sldLayoutIdLst" | "txStyles" => kind == SlideKind::Master,
            "notesStyle" => kind == SlideKind::NotesMaster,
            _ => false,
        };
        if !modelled {
            r.retained(&el);
            continue;
        }
        if !seen.insert(name.to_owned()) {
            r.note(K::DuplicateElement, &el, None);
            continue;
        }
        match name {
            "cSld" => {
                let mut shapes = ShapeReader {
                    r: &mut *r,
                    rels,
                    limits,
                    part_ordinal: ordinal,
                    alternates: &compatibility.alternates,
                    cursor: 0,
                    next_node: 0,
                    spids: HashSet::new(),
                    map: map.as_deref_mut(),
                    color: &mut *color,
                    text_counts: TextCounts::default(),
                    table_counts: TableCounts::default(),
                };
                p.common = Some(read_common(&mut shapes, &el)?);
            }
            "clrMap" => p.color_map = Some(read_color_map(tree, el.id, color)),
            "clrMapOvr" => {
                p.color_map_override = read_color_map_override(tree, el.id, color);
                if p.color_map_override.is_none() {
                    r.note(K::MissingRequired, &el, None);
                }
            }
            "hf" => p.header_footer = Some(read_header_footer(r, &el)?),
            "sldLayoutIdLst" => p.layout_ids = Some(read_layout_ids(r, &el, rels, limits)?),
            "txStyles" => {
                p.text_styles = Some(read_text_styles(r, &el, rels, color, limits.drawing)?)
            }
            _ => {
                let mut text = TextReader {
                    r: &mut *r,
                    rels,
                    color: &mut *color,
                    counts: &mut TextCounts::default(),
                    drawing: limits.drawing,
                };
                p.notes_style = Some(text.list_style(&el)?);
            }
        }
    }
    if p.common.is_none() {
        r.note(K::MissingRequired, &root, None);
    }
    if let Some(timing) = &mut p.timing {
        check_references(r, timing);
    }
    Ok(p)
}

fn read_common(
    shapes: &mut ShapeReader<'_, '_, '_>,
    el: &Elem,
) -> Result<CommonSlideData, SlideError> {
    let mut el = el.clone();
    let name = shapes.r.attr(&mut el, "name")?;
    shapes.r.finish(&el);
    let mut common = CommonSlideData {
        name,
        background: None,
        shape_tree: None,
        controls: Vec::new(),
    };
    let mut seen = HashSet::new();
    for child in shapes.r.children(&el)? {
        if child.is(ns::PML, "controls") && common.controls.is_empty() {
            common.controls =
                crate::slides::import::retained::read_controls(shapes.r, shapes.rels, &child)?;
            continue;
        }
        let known = child.in_namespace(ns::PML) && matches!(child.local.as_str(), "bg" | "spTree");
        if !known {
            shapes.r.retained(&child);
            continue;
        }
        if !seen.insert(child.local.clone()) {
            shapes.r.note(K::DuplicateElement, &child, None);
            continue;
        }
        if child.local == "bg" {
            common.background = Some(read_background(
                shapes.r,
                shapes.rels,
                shapes.limits.drawing,
                &child,
                shapes.color,
            )?);
        } else {
            common.shape_tree = Some(shapes.tree(&child)?);
        }
    }
    if common.shape_tree.is_none() {
        shapes.r.note(K::MissingRequired, &el, Some("spTree"));
    }
    Ok(common)
}

const FILLS: &[&str] = &[
    "noFill",
    "solidFill",
    "gradFill",
    "blipFill",
    "pattFill",
    "grpFill",
];

fn read_background(
    r: &mut Reader<'_>,
    rels: &[Relationship],
    drawing: DrawingLimits,
    el: &Elem,
    color: &mut ColorFindings,
) -> Result<Background, SlideError> {
    let mut el = el.clone();
    let mut bg = Background {
        bw_mode: r.attr(&mut el, "bwMode")?,
        fill: None,
    };
    r.finish(&el);
    for child in r.children(&el)? {
        let choice =
            child.in_namespace(ns::PML) && matches!(child.local.as_str(), "bgPr" | "bgRef");
        if !choice {
            r.retained(&child);
            continue;
        }
        if bg.fill.is_some() {
            r.note(K::DuplicateElement, &child, None);
            continue;
        }
        if child.local == "bgRef" {
            let reference = read_style_matrix_ref(r.tree, child.id, color);
            bg.fill = Some(BackgroundFill::Reference(reference));
            continue;
        }
        let mut pr = child.clone();
        let mut props = BackgroundProperties {
            shade_to_title: r.attr(&mut pr, "shadeToTitle")?,
            ..BackgroundProperties::default()
        };
        r.finish(&pr);
        for item in r.children(&pr)? {
            if item.in_namespace(ns::DML) {
                let name = item.local.as_str();
                let is_fill = FILLS.contains(&name);
                props.has_fill |= is_fill;
                props.has_effects |= matches!(name, "effectLst" | "effectDag");
                if is_fill && props.fill.is_none() {
                    props.fill =
                        crate::slides::import::drawing::read_fill(r, rels, drawing, &item)?;
                }
            }
            r.retained(&item);
        }
        bg.fill = Some(BackgroundFill::Properties(props));
    }
    if bg.fill.is_none() {
        r.note(K::MissingRequired, &el, Some("bgPr"));
    }
    Ok(bg)
}

pub fn read_header_footer(r: &mut Reader<'_>, el: &Elem) -> Result<HeaderFooter, SlideError> {
    let mut el = el.clone();
    let hf = HeaderFooter {
        slide_number: r.attr(&mut el, "sldNum")?,
        header: r.attr(&mut el, "hdr")?,
        footer: r.attr(&mut el, "ftr")?,
        date_time: r.attr(&mut el, "dt")?,
    };
    r.finish(&el);
    finish_children(r, &el)?;
    Ok(hf)
}

fn read_layout_ids(
    r: &mut Reader<'_>,
    el: &Elem,
    rels: &[Relationship],
    limits: &SlideLimits,
) -> Result<Vec<SlideLayoutId>, SlideError> {
    r.finish(el);
    if r.tree.child_elements(el.id).len() > limits.max_layout_ids {
        return Err(SlideError::TooManyParts {
            what: "layout ids",
            limit: limits.max_layout_ids,
        });
    }
    let mut out = Vec::new();
    let mut ids = HashSet::new();
    for child in r.children(el)? {
        if !child.is(ns::PML, "sldLayoutId") {
            r.retained(&child);
            continue;
        }
        let mut c = child.clone();
        let raw = c.take("id");
        let id = match raw {
            None => None,
            Some(raw) => {
                match <u32 as crate::slides::model::properties::Lexical>::parse_lexical(&raw) {
                    None => {
                        r.note(K::MalformedValue, &c, Some("id"));
                        continue;
                    }
                    Some(v) => {
                        if v < SLIDE_LAYOUT_ID_MIN {
                            r.note(K::OutOfRange, &c, Some("id"));
                        }
                        if !ids.insert(v) {
                            r.note(K::DuplicateId, &c, Some("id"));
                        }
                        Some(v)
                    }
                }
            }
        };
        let rel_id = c.take_ns(ns::REL, "id");
        r.finish(&c);
        finish_children(r, &c)?;
        let Some(rel_id) = rel_id else {
            r.note(K::MissingRequired, &c, Some("r:id"));
            continue;
        };
        match rels.iter().find(|x| x.id == rel_id) {
            None => r.note(K::DanglingRelationship, &c, Some("r:id")),
            Some(rel) if rel_suffix(rel) != Some("slideLayout") => {
                r.note(K::WrongRelationship, &c, Some("r:id"));
            }
            Some(_) => {}
        }
        out.push(SlideLayoutId { id, rel_id });
    }
    Ok(out)
}

fn read_text_styles(
    r: &mut Reader<'_>,
    el: &Elem,
    rels: &[Relationship],
    color: &mut ColorFindings,
    drawing: DrawingLimits,
) -> Result<MasterTextStyles, SlideError> {
    r.finish(el);
    let mut styles = MasterTextStyles::default();
    for child in r.children(el)? {
        let slot = match child.local.as_str() {
            _ if !child.in_namespace(ns::PML) => None,
            "titleStyle" => Some(&mut styles.title),
            "bodyStyle" => Some(&mut styles.body),
            "otherStyle" => Some(&mut styles.other),
            _ => None,
        };
        let Some(slot) = slot else {
            r.retained(&child);
            continue;
        };
        if slot.is_some() {
            r.note(K::DuplicateElement, &child, None);
            continue;
        }
        let mut text = TextReader {
            r: &mut *r,
            rels,
            color: &mut *color,
            counts: &mut TextCounts::default(),
            drawing,
        };
        *slot = Some(text.list_style(&child)?);
    }
    Ok(styles)
}

pub fn rel_suffix(rel: &Relationship) -> Option<&str> {
    rel.rel_type
        .strip_prefix(TRANSITIONAL_RELS)
        .or_else(|| rel.rel_type.strip_prefix(STRICT_RELS))
}

struct Indexer<'p> {
    package: &'p PresentationPackage,
    names: HashMap<String, String>,
    by_name: HashMap<String, u32>,
    structure: DeckStructure,
    limits: &'p SlideLimits,
}

impl Indexer<'_> {
    fn target(&self, source: &str, rel: &Relationship) -> Option<String> {
        if rel.mode != TargetMode::Internal {
            return None;
        }
        let target = resolve_internal(source, &rel.target)?;
        self.names.get(&part_name_key(&target)?).cloned()
    }

    fn follow(&self, source: &str, kind: &str, findings: &mut Findings) -> Option<Option<String>> {
        let mut found = self
            .package
            .relationships_of(source)
            .iter()
            .filter(|r| rel_suffix(r) == Some(kind));
        let rel = found.next()?;
        if found.next().is_some() {
            findings.note_role(K::DuplicateRelationship, source, kind);
        }
        let target = self.target(source, rel);
        if target.is_none() {
            findings.note_role(K::UnusableRelationship, source, kind);
        }
        Some(target)
    }

    fn add(
        &mut self,
        kind: SlideKind,
        part: &str,
        source: &str,
        findings: &mut Findings,
    ) -> Result<Option<u32>, SlideError> {
        let declared = self.package.content_types().resolve(part);
        if declared != Some(kind.content_type()) {
            findings.note_role(K::WrongRelationship, source, kind.rel_type());
            return Ok(None);
        }
        if let Some(&ordinal) = self.by_name.get(part) {
            return Ok(Some(ordinal));
        }
        if self.structure.parts.len() >= self.limits.max_parts {
            if !self.package.is_strict() {
                findings.note_role(K::UnresolvedReference, source, kind.rel_type());
                return Ok(None);
            }
            return Err(SlideError::TooManyParts {
                what: "slide-like parts",
                limit: self.limits.max_parts,
            });
        }
        let ordinal =
            u32::try_from(self.structure.parts.len()).map_err(|_| SlideError::TooManyParts {
                what: "slide-like parts",
                limit: self.limits.max_parts,
            })?;
        self.structure.parts.push(PartEntry {
            id: ObjectId::part(ordinal),
            kind,
            part: part.to_owned(),
            layout: None,
            master: None,
            notes: None,
            theme: None,
        });
        self.by_name.insert(part.to_owned(), ordinal);
        match kind {
            SlideKind::Master => self.structure.masters.push(ordinal),
            SlideKind::Layout => self.structure.layouts.push(ordinal),
            SlideKind::Notes => self.structure.notes.push(ordinal),
            _ => {}
        }
        Ok(Some(ordinal))
    }

    fn add_related(
        &mut self,
        source: &str,
        kind: SlideKind,
        findings: &mut Findings,
    ) -> Result<Option<Option<u32>>, SlideError> {
        let Some(target) = self.follow(source, kind.rel_type(), findings) else {
            return Ok(None);
        };
        Ok(Some(match target {
            Some(part) => self.add(kind, &part, source, findings)?,
            None => None,
        }))
    }

    fn entry_mut(&mut self, ordinal: u32) -> Option<&mut PartEntry> {
        self.structure.parts.get_mut(usize::try_from(ordinal).ok()?)
    }

    fn part_name(&self, ordinal: u32) -> String {
        self.structure
            .entry(ordinal)
            .map(|e| e.part.clone())
            .unwrap_or_default()
    }
}

pub fn index_deck(
    package: &PresentationPackage,
    presentation: &Presentation,
    limits: &SlideLimits,
    findings: &mut Findings,
) -> Result<DeckStructure, SlideError> {
    let main = package.main_part().to_owned();
    let names = package
        .part_names()
        .into_iter()
        .filter_map(|n| Some((part_name_key(&n)?, n)))
        .collect();
    let mut ix = Indexer {
        package,
        names,
        by_name: HashMap::new(),
        structure: DeckStructure::default(),
        limits,
    };
    let main_rels = package.relationships_of(&main);
    let by_id = |id: &str| main_rels.iter().find(|r| r.id == id);
    let reach = |ix: &Indexer<'_>, id: &str, kind: SlideKind, findings: &mut Findings| {
        let rel = by_id(id).filter(|r| rel_suffix(r) == Some(kind.rel_type()));
        let target = rel.and_then(|r| ix.target(&main, r));
        if target.is_none() {
            findings.note_role(K::UnresolvedReference, &main, kind.rel_type());
        }
        target
    };

    for entry in presentation.slide_masters.iter().flatten() {
        if let Some(part) = reach(&ix, &entry.rel_id, SlideKind::Master, findings) {
            ix.add(SlideKind::Master, &part, &main, findings)?;
        }
    }
    let mut at = 0;
    while let Some(&master) = ix.structure.masters.get(at) {
        at += 1;
        let part = ix.part_name(master);
        let theme = ix.follow(&part, "theme", findings).flatten();
        if let Some(e) = ix.entry_mut(master) {
            e.theme = theme;
        }
        let layouts: Vec<Relationship> = package
            .relationships_of(&part)
            .iter()
            .filter(|r| rel_suffix(r) == Some("slideLayout"))
            .cloned()
            .collect();
        for rel in layouts {
            match ix.target(&part, &rel) {
                Some(layout) => {
                    ix.add(SlideKind::Layout, &layout, &part, findings)?;
                }
                None => findings.note_role(K::UnusableRelationship, &part, "slideLayout"),
            }
        }
    }

    let slide_count = presentation.slides.as_ref().map_or(0, Vec::len);
    if slide_count > limits.max_slides {
        if package.is_strict() {
            return Err(SlideError::TooManySlides {
                limit: limits.max_slides,
            });
        }
        findings.note_role(K::UnresolvedReference, &main, "slide");
    }
    let mut seen_slides = HashSet::new();
    for entry in presentation.slides.iter().flatten().take(limits.max_slides) {
        let Some(part) = reach(&ix, &entry.rel_id, SlideKind::Slide, findings) else {
            continue;
        };
        let Some(slide) = ix.add(SlideKind::Slide, &part, &main, findings)? else {
            continue;
        };
        ix.structure.slides.push(slide);
        if !seen_slides.insert(slide) {
            findings.note(K::DuplicateId, &main, "sldId", Some("r:id"));
            continue;
        }
        let layout = match ix.add_related(&part, SlideKind::Layout, findings)? {
            Some(layout) => layout,
            None => {
                findings.note_role(K::UnresolvedReference, &part, "slideLayout");
                None
            }
        };
        let notes = ix.add_related(&part, SlideKind::Notes, findings)?.flatten();
        if let Some(e) = ix.entry_mut(slide) {
            e.layout = layout;
            e.notes = notes;
        }
    }

    let first = |list: &Option<Vec<String>>| list.as_ref().and_then(|l| l.first().cloned());
    if let Some(id) = first(&presentation.notes_masters)
        && let Some(part) = reach(&ix, &id, SlideKind::NotesMaster, findings)
    {
        ix.structure.notes_master = ix.add(SlideKind::NotesMaster, &part, &main, findings)?;
    }
    if let Some(id) = first(&presentation.handout_masters)
        && let Some(part) = reach(&ix, &id, SlideKind::HandoutMaster, findings)
    {
        ix.structure.handout_master = ix.add(SlideKind::HandoutMaster, &part, &main, findings)?;
    }

    let layouts = ix.structure.layouts.clone();
    for layout in layouts {
        let part = ix.part_name(layout);
        let master = match ix.add_related(&part, SlideKind::Master, findings)? {
            Some(master) => master,
            None => {
                findings.note_role(K::UnresolvedReference, &part, "slideMaster");
                None
            }
        };
        if let Some(e) = ix.entry_mut(layout) {
            e.master = master;
        }
    }
    let notes = ix.structure.notes.clone();
    for n in notes {
        let part = ix.part_name(n);
        let master = ix
            .add_related(&part, SlideKind::NotesMaster, findings)?
            .flatten();
        if let Some(e) = ix.entry_mut(n) {
            e.master = master;
        }
    }
    if ix.structure.notes_master.is_none() && ix.follow(&main, "notesMaster", findings).is_some() {
        findings.note_role(K::RetainedElement, &main, "notesMaster");
    }
    if ix.structure.handout_master.is_none()
        && ix.follow(&main, "handoutMaster", findings).is_some()
    {
        findings.note_role(K::RetainedElement, &main, "handoutMaster");
    }
    for &master in &ix.structure.masters.clone() {
        let needs = ix
            .structure
            .entry(master)
            .is_some_and(|e| e.theme.is_none());
        if needs {
            let part = ix.part_name(master);
            let theme = ix.follow(&part, "theme", &mut Findings::new(0)).flatten();
            if let Some(e) = ix.entry_mut(master) {
                e.theme = theme;
            }
        }
    }
    Ok(ix.structure)
}

pub fn load_part(
    package: &mut PresentationPackage,
    structure: &DeckStructure,
    ordinal: u32,
    limits: &SlideLimits,
    import_limits: &ImportLimits,
) -> Result<ImportedPart, SlideError> {
    let entry = structure
        .entry(ordinal)
        .ok_or(SlideError::NoSuchPart { ordinal })?;
    let (tree, _) = package.read_resolved(&entry.part)?;
    let rels = package.relationships_of(&entry.part).to_vec();
    let mut findings = Findings::new(import_limits.max_findings);
    let mut color = ColorFindings::default();
    let value = import_slide_part(
        &tree,
        &entry.part,
        &rels,
        entry.kind,
        ordinal,
        limits,
        import_limits,
        &mut findings,
        &mut color,
    )?;
    let damaged = package.is_damaged(&entry.part);
    if damaged {
        findings.note(K::UnreadablePart, &entry.part, "", None);
    }
    Ok(ImportedPart {
        value,
        findings,
        color_findings: color,
        damaged,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedSlides {
    pub parts: SlideParts,
    pub findings: Findings,
    pub color_findings: ColorFindings,
    pub table_styles: Option<crate::slides::model::table::TableStyleList>,
    pub damaged: Vec<u32>,
    pub charts: crate::slides::import::chart::DeckCharts,
}

fn load_every_part(
    package: &mut PresentationPackage,
    structure: &DeckStructure,
    limits: &SlideLimits,
    import_limits: &ImportLimits,
) -> Vec<Result<ImportedPart, SlideError>> {
    structure
        .parts
        .iter()
        .map(|entry| load_part(package, structure, entry.id.part, limits, import_limits))
        .collect()
}

pub fn import_slide_parts(
    package: &mut PresentationPackage,
    presentation: &Presentation,
    limits: &SlideLimits,
    import_limits: &ImportLimits,
) -> Result<ImportedSlides, SlideError> {
    let mut findings = Findings::new(import_limits.max_findings);
    let mut structure = index_deck(package, presentation, limits, &mut findings)?;
    let mut loaded = load_every_part(package, &structure, limits, import_limits);
    if !package.is_strict() && loaded.iter().any(Result::is_err) {
        let mut again = Findings::new(import_limits.max_findings);
        structure = index_deck(package, presentation, limits, &mut again)?;
        findings = again;
        loaded = load_every_part(package, &structure, limits, import_limits);
    }
    let mut color_findings = ColorFindings::default();
    let mut parts = Vec::with_capacity(structure.parts.len());
    let mut damaged = Vec::new();
    if !package.is_strict() {
        let unusable: Vec<String> = structure
            .parts
            .iter()
            .zip(&loaded)
            .filter(|(_, read)| read.is_err())
            .map(|(entry, _)| entry.part.clone())
            .collect();
        if !unusable.is_empty() {
            package.set_parts_aside(&unusable, usize::MAX)?;
            for part in &unusable {
                findings.note(K::UnreadablePart, part, "", None);
            }
            for (entry, read) in structure.parts.iter().zip(&mut loaded) {
                if read.is_err() {
                    *read = load_part(package, &structure, entry.id.part, limits, import_limits);
                }
            }
        }
    }
    for (entry, read) in structure.parts.iter().zip(loaded) {
        match read {
            Ok(part) => {
                if part.damaged {
                    damaged.push(entry.id.part);
                }
                for f in part.findings.iter() {
                    findings.note(f.kind, &f.part, &f.element, f.attribute.as_deref());
                }
                color_findings.total = color_findings
                    .total
                    .saturating_add(part.color_findings.total);
                color_findings.items.extend(
                    part.color_findings.items.into_iter().take(
                        color_findings
                            .bounds
                            .findings
                            .saturating_sub(color_findings.items.len()),
                    ),
                );
                parts.push(Some(part.value));
            }
            Err(err) if is_part_fault(&err) || is_too_deep(&err) => {
                findings.note(K::UnreadablePart, &entry.part, "", None);
                parts.push(None);
            }
            Err(err) => return Err(err),
        }
    }
    let table_styles = read_deck_table_styles(
        package,
        limits,
        import_limits,
        &mut findings,
        &mut color_findings,
    )?;
    let parts = SlideParts { structure, parts };
    check_style_references(&parts, table_styles.as_ref(), &mut findings);
    let charts = crate::slides::import::chart::read_deck_charts(
        package,
        &limits.chart,
        limits.drawing,
        import_limits,
        &mut findings,
        &mut color_findings,
    );
    Ok(ImportedSlides {
        parts,
        findings,
        color_findings,
        table_styles,
        damaged,
        charts,
    })
}
