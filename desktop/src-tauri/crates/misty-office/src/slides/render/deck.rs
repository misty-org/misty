use std::collections::{BTreeMap, BTreeSet};

use crate::slides::import::presentation::import_deck;
use crate::slides::import::properties::ImportLimits;
use crate::slides::import::slide::{SlideLimits, import_slide_parts};
use crate::slides::import::theme::import_theme_limited;
use crate::slides::model::shape::{ObjectId, ShapeNode};
use crate::slides::model::slide::{SlideKind, SlideParts};
use crate::slides::model::table::TableStyleList;
use crate::slides::model::text::TextListStyle;
use crate::slides::model::theme::Theme;
use crate::slides::ooxml::{
    OoxmlLimits, PresentationPackage, TargetMode, XmlTree, resolve_internal,
};

use crate::slides::render::display::{DisplayItem, DisplayList, Paint};
use crate::slides::render::raster::{BundledOutlines, GlyphOutlines, render_png};
use crate::slides::render::scene::{
    MediaResolver, SceneReport, SceneText, SlideScene, build_slide, build_slide_text,
};
use crate::slides::render::{RenderError, RenderReport};

pub const MAX_MEDIA_BYTES: u64 = 64 * 1024 * 1024;

pub const DEFAULT_SLIDE_SIZE: (i64, i64) = (9_144_000, 6_858_000);

#[derive(Debug, Default)]
struct Relationships(BTreeMap<u32, BTreeMap<String, String>>);

impl MediaResolver for Relationships {
    fn media_part(&self, ordinal: u32, rel_id: &str) -> Option<String> {
        self.0.get(&ordinal)?.get(rel_id).cloned()
    }
}

pub struct Deck {
    package: PresentationPackage,
    parts: SlideParts,
    themes: BTreeMap<u32, Theme>,
    rels: Relationships,
    size: (i64, i64),
    default_text_style: Option<TextListStyle>,
    table_styles: Option<TableStyleList>,
    charts: crate::slides::import::chart::DeckCharts,
    diagrams: BTreeMap<ObjectId, Vec<ShapeNode>>,
    media: BTreeMap<String, Vec<u8>>,
    unreadable_media: BTreeSet<String>,
    pub themes_unread: u32,
    properties: crate::slides::model::properties::DocumentProperties,
}

impl core::fmt::Debug for Deck {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Deck")
            .field("slides", &self.slide_count())
            .field("size", &self.size)
            .field("themes", &self.themes.len())
            .finish_non_exhaustive()
    }
}

impl Deck {
    pub fn open(bytes: Vec<u8>) -> Result<Deck, RenderError> {
        let limits = ImportLimits::default();
        let mut package = PresentationPackage::open(bytes, OoxmlLimits::default())
            .map_err(|e| RenderError::Open(e.code()))?;
        let deck = import_deck(&mut package, &limits)
            .map_err(|e| RenderError::Open(e.code()))?
            .deck;
        let imported = import_slide_parts(
            &mut package,
            &deck.presentation,
            &SlideLimits::default(),
            &limits,
        )
        .map_err(|e| RenderError::Open(e.code()))?;
        let parts = imported.parts;
        let table_styles = imported.table_styles;
        let charts = imported.charts;
        let size = deck
            .presentation
            .slide_size
            .map(|s| (i64::from(s.cx), i64::from(s.cy)))
            .filter(|&(w, h)| w > 0 && h > 0)
            .unwrap_or(DEFAULT_SLIDE_SIZE);

        let mut themes = BTreeMap::new();
        let mut themes_unread = 0u32;
        let xml_limits = *package.limits();
        for entry in &parts.structure.parts {
            if entry.kind != SlideKind::Master && entry.kind != SlideKind::NotesMaster {
                continue;
            }
            let Some(name) = entry.theme.as_deref() else {
                continue;
            };
            let theme = package
                .read_xml_part(name)
                .ok()
                .and_then(|bytes| XmlTree::parse(&bytes, name, &xml_limits).ok())
                .and_then(|tree| import_theme_limited(&tree, &xml_limits).ok());
            match theme {
                Some(t) => {
                    themes.insert(entry.id.part, t.value);
                }
                None => themes_unread = themes_unread.saturating_add(1),
            }
        }

        let mut diagrams = BTreeMap::new();
        let graphic_limits = crate::slides::import::diagram::GraphicLimits::default();
        let mut findings = crate::slides::import::properties::Findings::new(limits.max_findings);
        for entry in &parts.structure.parts {
            let Some(part) = parts.get(entry.id.part) else {
                continue;
            };
            let found = crate::slides::import::diagram::import_slide_diagrams(
                &mut package,
                &entry.part,
                part,
                &graphic_limits,
                &limits,
                &mut findings,
            );
            for (frame, diagram) in found {
                if let Some(drawing) = diagram.drawing.as_ref() {
                    diagrams.insert(
                        frame,
                        crate::slides::render::diagram::drawing_nodes(frame, drawing),
                    );
                }
            }
        }

        let mut rels = Relationships::default();
        for entry in &parts.structure.parts {
            let mut map = BTreeMap::new();
            for rel in package.relationships_of(&entry.part) {
                if rel.mode != TargetMode::Internal {
                    continue;
                }
                if let Some(target) = resolve_internal(&entry.part, &rel.target) {
                    map.insert(rel.id.clone(), target);
                }
            }
            rels.0.insert(entry.id.part, map);
        }

        Ok(Deck {
            package,
            parts,
            themes,
            rels,
            size,
            default_text_style: deck.presentation.default_text_style.clone(),
            table_styles,
            charts,
            diagrams,
            media: BTreeMap::new(),
            unreadable_media: BTreeSet::new(),
            themes_unread,
            properties: deck.properties,
        })
    }

    pub fn slide_count(&self) -> usize {
        self.parts.structure.slides.len()
    }

    pub fn properties(&self) -> &crate::slides::model::properties::DocumentProperties {
        &self.properties
    }

    pub fn properties_mut(&mut self) -> &mut crate::slides::model::properties::DocumentProperties {
        &mut self.properties
    }

    pub fn size(&self) -> (i64, i64) {
        self.size
    }

    pub fn characters(&self) -> BTreeSet<char> {
        use crate::slides::model::text::{TextBody, TextItem};
        fn body(out: &mut BTreeSet<char>, b: &TextBody) {
            for p in &b.paragraphs {
                for item in &p.items {
                    let text = match item {
                        TextItem::Run(r) => r.text.as_deref(),
                        TextItem::Field(f) => f.text.as_deref(),
                        _ => None,
                    };
                    out.extend(text.unwrap_or_default().chars());
                }
            }
        }
        fn node(out: &mut BTreeSet<char>, n: &ShapeNode) {
            for n in n.descendants() {
                if let Some(b) = n.text_body.as_deref() {
                    body(out, b);
                }
                let cells = n
                    .table
                    .iter()
                    .flat_map(|t| t.rows.iter())
                    .flat_map(|r| &r.cells);
                for b in cells.filter_map(|c| c.tx_body.as_deref()) {
                    body(out, b);
                }
            }
        }
        let mut out = BTreeSet::new();
        let trees = self
            .parts
            .parts
            .iter()
            .flatten()
            .filter_map(|p| p.common.as_ref()?.shape_tree.as_ref());
        for tree in trees {
            node(&mut out, tree);
        }
        for drawn in self.diagrams.values().flatten() {
            node(&mut out, drawn);
        }
        out
    }

    pub fn display_list(&self, index: usize) -> Result<(DisplayList, SceneReport), RenderError> {
        let ordinal = self
            .parts
            .structure
            .slide(index)
            .ok_or(RenderError::NoSuchSlide(index))?;
        Ok(self.display_list_of_part(ordinal))
    }

    pub fn display_list_of_part(&self, ordinal: u32) -> (DisplayList, SceneReport) {
        build_slide(self.scene(ordinal), ordinal)
    }

    pub fn slide_text(
        &self,
        index: usize,
        capture: Option<ObjectId>,
    ) -> Result<SceneText, RenderError> {
        let ordinal = self
            .parts
            .structure
            .slide(index)
            .ok_or(RenderError::NoSuchSlide(index))?;
        Ok(build_slide_text(self.scene(ordinal), ordinal, capture).2)
    }

    pub fn text_chain(
        &self,
        object: ObjectId,
    ) -> Option<crate::slides::style::text::TextChain<'_>> {
        let node = self.parts.get(object.part)?.node(object)?;
        let chain = crate::slides::style::Chain::of(&self.parts, object.part);
        let defaults = chain
            .master
            .and_then(|m| self.themes.get(&m.id.part))
            .and_then(|t| t.object_defaults.as_ref());
        Some(chain.text_chain(node, self.default_text_style.as_ref(), defaults))
    }

    fn scene(&self, ordinal: u32) -> SlideScene<'_> {
        let master = crate::slides::style::Chain::of(&self.parts, ordinal)
            .master
            .map(|m| m.id.part);
        SlideScene {
            parts: &self.parts,
            theme: master.and_then(|m| self.themes.get(&m)),
            size: self.size,
            media: &self.rels,
            default_text_style: self.default_text_style.as_ref(),
            table_styles: self.table_styles.as_ref(),
            charts: Some(&self.charts),
            diagrams: Some(&self.diagrams),
        }
    }

    pub fn theme_of_slide(&self, index: usize) -> Option<&Theme> {
        let ordinal = self.parts.structure.slide(index)?;
        self.scene(ordinal).theme
    }

    pub fn source_bytes(&self) -> Vec<u8> {
        self.package.save_unedited()
    }

    pub fn parts(&self) -> &SlideParts {
        &self.parts
    }

    pub fn parts_mut(&mut self) -> &mut SlideParts {
        &mut self.parts
    }

    pub fn themes(&self) -> &BTreeMap<u32, Theme> {
        &self.themes
    }

    pub fn theme_mut(&mut self, master: u32) -> Option<&mut Theme> {
        self.themes.get_mut(&master)
    }

    pub fn table_styles(&self) -> Option<&TableStyleList> {
        self.table_styles.as_ref()
    }

    pub fn chart(&self, part: &str) -> Option<&crate::slides::model::chart::ChartPart> {
        match &self.charts.get(part)?.status {
            crate::slides::import::chart::ChartStatus::Read(p) => Some(p),
            crate::slides::import::chart::ChartStatus::SetAside { .. } => None,
        }
    }

    pub fn chart_mut(&mut self, part: &str) -> Option<&mut crate::slides::model::chart::ChartPart> {
        let chart = self.charts.parts.iter_mut().find(|p| p.part == part)?;
        match &mut chart.status {
            crate::slides::import::chart::ChartStatus::Read(p) => Some(p),
            crate::slides::import::chart::ChartStatus::SetAside { .. } => None,
        }
    }

    pub fn add_chart(
        &mut self,
        ordinal: u32,
        rel_id: &str,
        key: &str,
        chart: crate::slides::model::chart::ChartPart,
    ) {
        self.rels
            .0
            .entry(ordinal)
            .or_default()
            .insert(rel_id.to_owned(), key.to_owned());
        self.charts.parts.retain(|p| p.part != key);
        self.charts
            .parts
            .push(crate::slides::import::chart::DeckChart {
                part: key.to_owned(),
                owner: String::new(),
                status: crate::slides::import::chart::ChartStatus::Read(chart),
            });
    }

    pub fn related_part(&self, ordinal: u32, rel_id: &str) -> Option<String> {
        self.rels.media_part(ordinal, rel_id)
    }

    pub fn size_mut(&mut self) -> &mut (i64, i64) {
        &mut self.size
    }

    pub fn read_part(&mut self, name: &str) -> Option<Vec<u8>> {
        self.package.read_xml_part(name).ok()
    }

    pub fn conformance(&self) -> crate::slides::ooxml::Conformance {
        self.package.conformance()
    }

    pub fn share_relationships(&mut self, from: u32, ordinal: u32) {
        let map = self.rels.0.get(&from).cloned().unwrap_or_default();
        self.rels.0.insert(ordinal, map);
    }

    pub fn add_media(&mut self, ordinal: u32, rel_id: &str, key: &str, bytes: Vec<u8>) {
        self.rels
            .0
            .entry(ordinal)
            .or_default()
            .insert(rel_id.to_owned(), key.to_owned());
        self.unreadable_media.remove(key);
        self.media.insert(key.to_owned(), bytes);
    }

    fn load_media(&mut self, list: &DisplayList) {
        for item in &list.items {
            let DisplayItem::Path { fill, stroke, .. } = item else {
                continue;
            };
            let paints = fill.iter().chain(stroke.iter().map(|s| &s.paint));
            for paint in paints {
                let Paint::Picture { part, .. } = paint else {
                    continue;
                };
                if self.media.contains_key(part) || self.unreadable_media.contains(part) {
                    continue;
                }
                match self.package.read_part_capped(part, MAX_MEDIA_BYTES) {
                    Ok(bytes) => {
                        self.media.insert(part.clone(), bytes);
                    }
                    Err(_) => {
                        self.unreadable_media.insert(part.clone());
                    }
                }
            }
        }
    }

    pub fn render_pdf(
        &mut self,
        meta: &crate::slides::render::pdf::PdfMetadata,
    ) -> Result<(Vec<u8>, Vec<RenderReport>), RenderError> {
        let mut lists = Vec::with_capacity(self.slide_count());
        let mut scenes = Vec::with_capacity(self.slide_count());
        for index in 0..self.slide_count() {
            let (list, scene) = self.display_list(index)?;
            self.load_media(&list);
            lists.push(list);
            scenes.push(scene);
        }
        let refs: Vec<&DisplayList> = lists.iter().collect();
        let (pdf, mut reports) = crate::slides::render::pdf::write_pdf(&refs, &self.media, meta)?;
        for (report, scene) in reports.iter_mut().zip(scenes) {
            let own = std::mem::take(&mut report.scene.features);
            report.scene = scene;
            for (feature, n) in own {
                let total = report.scene.features.entry(feature).or_insert(0);
                *total = total.saturating_add(n);
            }
        }
        Ok((pdf, reports))
    }

    pub fn render_slide_png(
        &mut self,
        index: usize,
        dpi: f64,
        glyphs: Option<&dyn GlyphOutlines>,
    ) -> Result<(Vec<u8>, RenderReport), RenderError> {
        let (list, scene) = self.display_list(index)?;
        self.load_media(&list);
        let glyphs = glyphs.unwrap_or(&BundledOutlines);
        let (png, mut report) = render_png(&list, dpi, &self.media, Some(glyphs))?;
        report.scene = scene;
        Ok((png, report))
    }
}
