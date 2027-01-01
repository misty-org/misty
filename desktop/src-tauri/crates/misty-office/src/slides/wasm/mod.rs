use std::cell::RefCell;
use std::collections::BTreeMap;

use crate::slides::export::writer::Op;
use crate::slides::model::presentation::{
    Coordinate, POSITIVE_COORDINATE_MAX, Point, PositiveSize,
};
use crate::slides::model::shape::{ObjectId, ShapeNode};
use crate::slides::model::slide::{SlidePart, SlideParts};
use crate::slides::ooxml::{PresentationPackage, XmlTree};
use crate::slides::render::display::Affine;
use crate::slides::render::{Deck, PdfMetadata, RenderError};
use wasm_bindgen::prelude::*;

mod design;
use design::DeckDoc;
pub use design::{BackgroundChoice, BuiltinTheme, Fit, THEMES};

mod animate;
mod build;
mod clipboard;
mod edit;
mod file;
pub use file::{CustomKind, PROPERTY_KEYS};
mod alt;
mod fonts;
mod format;
mod group;
#[cfg(test)]
mod home_tests;
mod layout;
mod picture;
mod regroup;
pub use picture::{MAX_CROP, MAX_PAD};
mod review;
mod rich;
mod shapes;
pub use crate::slides::export::new_chart::{ChartGrid, NewChartKind};
pub use animate::{AnimationItem, TransitionChoice};
pub use build::{Ends, Insert, MAX_PICTURE_BYTES, WORDART_STYLES};
pub use clipboard::{Clip, MAX_CLIP_SHAPES, PASTE_OFFSET, SlideClip};
pub use edit::{Move, Toggle};
pub use format::{
    MAX_FONT_POINTS, MIN_FONT_POINTS, RichParagraph, RichPiece, RunSetting, SIZE_LADDER,
    font_families_json, step_size,
};
pub use review::Writer;
pub use rich::{DEFAULT_TABLE_STYLE, TableEdit};
pub use shapes::{MAX_LINE_WIDTH, parse_color, preset_outline, theme_style};
mod show;
pub use show::{MAX_NOTES_CHARS, MAX_TRANSITION_MS, ShowSlide, ShowTransition};
mod arrange;
mod views;
pub use arrange::Order;
mod find;
pub use find::{Found, MAX_FIND_MATCHES};
mod hf;
mod links;
mod sections;
pub use hf::{HeaderFooter, MAX_FOOTER_CHARS};
pub use links::{MAX_LINK_BYTES, link_allowed};
pub use sections::MAX_SECTION_NAME;
pub use views::OutlineSlide;

use crate::slides::transaction::{History, Operation, TxnError};

pub const MAX_WIDTH_PX: u32 = 4096;

pub const MAX_PIXELS: u64 = 4096 * 4096;

const EMU_PER_INCH: f64 = 914_400.0;

pub const UNDO_DEPTH: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum BridgeError {
    NoDeck,
    InvalidWidth(u32),
    Decode,
    Render(RenderError),
    Save(&'static str),
    Edit(TxnError),
    CannotDelete,
    NoText,
    BadArgument,
    Build(&'static str),
    NotAPicture,
    CannotCopy,
}

impl BridgeError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::NoDeck => "SLIDES-WSM-0001",
            Self::InvalidWidth(_) => "SLIDES-WSM-0002",
            Self::Decode => "SLIDES-WSM-0003",
            Self::Render(e) => e.code(),
            Self::Save(code) => code,
            Self::Edit(e) => e.code(),
            Self::CannotDelete => "SLIDES-WSM-0004",
            Self::NoText => "SLIDES-WSM-0005",
            Self::BadArgument => "SLIDES-WSM-0006",
            Self::Build(code) => code,
            Self::NotAPicture => "SLIDES-WSM-0008",
            Self::CannotCopy => "SLIDES-WSM-0010",
        }
    }
}

impl core::fmt::Display for BridgeError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::NoDeck => write!(f, "[{}] no deck is open", self.code()),
            Self::InvalidWidth(w) => write!(
                f,
                "[{}] width {w} is outside 1 to {MAX_WIDTH_PX} pixels",
                self.code()
            ),
            Self::Decode => write!(
                f,
                "[{}] the rendered picture could not be read back",
                self.code()
            ),
            Self::Render(e) => e.fmt(f),
            Self::Save(code) => write!(f, "[{code}] the presentation could not be saved"),
            Self::Edit(e) => e.fmt(f),
            Self::CannotDelete => write!(
                f,
                "[{}] this shape is animated or has no id of its own, so it cannot be deleted yet",
                self.code()
            ),
            Self::NoText => write!(f, "[{}] that shape has no text to edit", self.code()),
            Self::BadArgument => write!(f, "[{}] an argument named nothing", self.code()),
            Self::Build(code) => write!(f, "[{code}] the new slide or shape could not be built"),
            Self::NotAPicture => write!(
                f,
                "[{}] only PNG and JPEG pictures up to 64 MB can be inserted",
                self.code()
            ),
            Self::CannotCopy => write!(
                f,
                "[{}] this shape cannot be copied or pasted here yet",
                self.code()
            ),
        }
    }
}

impl std::error::Error for BridgeError {}

impl From<TxnError> for BridgeError {
    fn from(e: TxnError) -> Self {
        Self::Edit(e)
    }
}

impl From<RenderError> for BridgeError {
    fn from(e: RenderError) -> Self {
        Self::Render(e)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShapeBox {
    pub node: u32,
    pub x: i64,
    pub y: i64,
    pub cx: i64,
    pub cy: i64,
    pub rotation: i32,
    pub flags: u32,
}

impl ShapeBox {
    pub const FLIP_H: u32 = 1;
    pub const FLIP_V: u32 = 2;
    pub const NO_MOVE: u32 = 4;
    pub const NO_RESIZE: u32 = 8;
    pub const NO_ROTATE: u32 = 16;
    pub const KEEP_ASPECT: u32 = 32;
    pub const GROUP: u32 = 64;
    pub const PLACEHOLDER: u32 = 128;
    pub const TABLE: u32 = 256;
    pub const CHART: u32 = 512;
    pub const PICTURE: u32 = 1024;
}

enum DesignEdit {
    Op(Op),
    Replace(String, Vec<u8>),
}

#[derive(Debug)]
pub struct Viewer {
    deck: Deck,
    reports: BTreeMap<usize, Vec<String>>,
    original: SlideParts,
    original_themes: BTreeMap<u32, crate::slides::model::theme::Theme>,
    original_size: (i64, i64),
    original_properties: crate::slides::model::properties::DocumentProperties,
    history: History,
    edited_charts: std::collections::BTreeSet<String>,
    typing: Option<u64>,
    wide: bool,
    origins: BTreeMap<u32, build::Origin>,
    new_media: BTreeMap<String, crate::slides::export::writer::MediaBytes>,
    new_links: BTreeMap<String, String>,
    sections: Vec<crate::slides::transaction::SectionMark>,
    original_sections: Vec<crate::slides::transaction::SectionMark>,
    minted: u32,
    serial: u64,
    review: crate::slides::transaction::Review,
    original_review: crate::slides::transaction::Review,
    review_parts: review::ReviewParts,
    cjk_wanted: std::collections::BTreeSet<(crate::fonts::cjk::Variant, char)>,
}

impl Viewer {
    pub fn open(bytes: Vec<u8>) -> Result<Self, BridgeError> {
        let deck = Deck::open(bytes)?;
        let (original_review, review_parts) = review::read(&deck);
        let original = deck.parts().clone();
        let original_themes = deck.themes().clone();
        let original_size = deck.size();
        let original_properties = deck.properties().clone();
        let sections = sections::read_sections(deck.source_bytes(), &deck.parts().structure);
        Ok(Self {
            deck,
            reports: BTreeMap::new(),
            original,
            original_themes,
            original_size,
            original_properties,
            history: History::with_depth(Some(UNDO_DEPTH)),
            edited_charts: std::collections::BTreeSet::new(),
            typing: None,
            wide: false,
            origins: BTreeMap::new(),
            new_media: BTreeMap::new(),
            new_links: BTreeMap::new(),
            original_sections: sections.clone(),
            sections,
            minted: 0,
            serial: clipboard::next_serial(),
            review: original_review.clone(),
            original_review,
            review_parts,
            cjk_wanted: std::collections::BTreeSet::new(),
        })
    }

    pub fn slide_count(&self) -> usize {
        self.deck.slide_count()
    }

    pub fn slide_size(&self) -> (i64, i64) {
        self.deck.size()
    }

    fn dpi_for(&self, width: u32) -> Result<f64, BridgeError> {
        if width == 0 || width > MAX_WIDTH_PX {
            return Err(BridgeError::InvalidWidth(width));
        }
        let (cx, cy) = self.slide_size();
        let (cx, cy) = (cx.max(1) as f64, cy.max(1) as f64);
        let mut w = f64::from(width);
        let h = w * cy / cx;
        let pixels = w * h;
        if pixels > MAX_PIXELS as f64 {
            w *= (MAX_PIXELS as f64 / pixels).sqrt();
        }
        Ok(w.max(1.0) * EMU_PER_INCH / cx)
    }

    pub fn render_png(&mut self, index: usize, width: u32) -> Result<Vec<u8>, BridgeError> {
        let dpi = self.dpi_for(width)?;
        let (png, report) = self.deck.render_slide_png(index, dpi, None)?;
        self.reports.insert(index, report.lines());
        self.cjk_wanted = report.scene.cjk_wanted;
        Ok(png)
    }

    pub fn save(&self) -> Result<Vec<u8>, BridgeError> {
        self.save_built()
    }

    fn design_edits(
        &self,
        package: &mut PresentationPackage,
    ) -> Result<Vec<DesignEdit>, BridgeError> {
        let save = |code: &'static str| BridgeError::Save(code);
        let limits = *package.limits();
        let mut out = Vec::new();
        for (master, now) in self.deck.themes() {
            let Some(before) = self.original_themes.get(master) else {
                continue;
            };
            if before == now {
                continue;
            }
            let (Some(b), Some(a)) = (before.elements.as_ref(), now.elements.as_ref()) else {
                continue;
            };
            let Some(entry) = self.original.structure.entry(*master) else {
                continue;
            };
            let Some(name) = entry.theme.as_deref() else {
                continue;
            };
            let bytes = package.read_xml_part(name).map_err(|e| save(e.code()))?;
            let mut tree = XmlTree::parse(&bytes, name, &limits).map_err(|e| save(e.code()))?;
            if crate::slides::export::design::patch_theme_schemes(&mut tree, b, a)
                .map_err(|e| save(e.code()))?
            {
                out.push(DesignEdit::Op(Op::EditTheme {
                    master: entry.part.clone(),
                    bytes: tree.to_bytes(),
                }));
            }
        }
        let (cx, cy) = self.deck.size();
        if (cx, cy) != self.original_size {
            let name = package.main_part().to_owned();
            let bytes = package.read_xml_part(&name).map_err(|e| save(e.code()))?;
            let mut tree = XmlTree::parse(&bytes, &name, &limits).map_err(|e| save(e.code()))?;
            if crate::slides::export::design::set_slide_size(&mut tree, cx, cy)
                .map_err(|e| save(e.code()))?
            {
                out.push(DesignEdit::Replace(name, tree.to_bytes()));
            }
        }
        Ok(out)
    }

    fn slide_ordinal(&self, index: usize) -> Result<u32, BridgeError> {
        self.deck
            .parts()
            .structure
            .slide(index)
            .ok_or(BridgeError::Render(RenderError::NoSuchSlide(index)))
    }

    pub fn shapes(&self, index: usize) -> Result<Vec<ShapeBox>, BridgeError> {
        let ordinal = self.slide_ordinal(index)?;
        let parts = self.deck.parts();
        let chain = crate::slides::style::Chain::of(parts, ordinal);
        let Some(root) = parts.get(ordinal).and_then(SlidePart::shape_tree) else {
            return Ok(Vec::new());
        };
        Ok(root
            .children
            .iter()
            .filter_map(|shape| group::shape_box(&chain, shape, &Affine::IDENTITY))
            .collect())
    }

    pub fn set_transform(
        &mut self,
        index: usize,
        node: u32,
        b: (i64, i64, i64, i64),
        rotation: i32,
    ) -> Result<(), BridgeError> {
        let op = self.transform_op(index, node, b, rotation)?;
        self.typing = None;
        self.history.apply(self.deck.parts_mut(), op)?;
        self.reports.remove(&index);
        Ok(())
    }

    pub(crate) fn transform_op(
        &self,
        index: usize,
        node: u32,
        (x, y, cx, cy): (i64, i64, i64, i64),
        rotation: i32,
    ) -> Result<Operation, BridgeError> {
        let ordinal = self.slide_ordinal(index)?;
        let id = ObjectId {
            part: ordinal,
            node,
        };
        let parts = self.deck.parts();
        let shape = parts
            .get(ordinal)
            .and_then(|p| p.node(id))
            .ok_or(TxnError::NoSuchObject(id))?;
        let inherited = crate::slides::style::Chain::of(parts, ordinal)
            .transform(shape)
            .map(|t| t.value);
        let ((x, y, cx, cy), rotation) = match parts
            .get(ordinal)
            .and_then(SlidePart::shape_tree)
            .and_then(|root| group::parent_mapping(root, node))
        {
            Some(m) => group::to_child_space(&m, (x, y, cx, cy), rotation),
            None => ((x, y, cx, cy), rotation),
        };
        let own = shape.transform;
        let mut t = own.unwrap_or_default();
        let coordinate =
            |v: i64| Coordinate(v.clamp(-POSITIVE_COORDINATE_MAX, POSITIVE_COORDINATE_MAX));
        let size = |v: i64| v.clamp(0, POSITIVE_COORDINATE_MAX);
        t.offset = Some(Point {
            x: coordinate(x),
            y: coordinate(y),
        });
        t.extent = Some(PositiveSize {
            cx: size(cx),
            cy: size(cy),
        });
        let rotation = rotation.rem_euclid(21_600_000);
        if rotation != 0 || t.rotation.is_some() {
            t.rotation = Some(rotation);
        }
        if own.is_none()
            && let Some(e) = inherited
        {
            if e.flip_h {
                t.flip_h = Some(true);
            }
            if e.flip_v {
                t.flip_v = Some(true);
            }
        }
        Ok(Operation::SetTransform {
            node: id,
            transform: Some(t),
        })
    }

    pub fn delete(&mut self, index: usize, node: u32) -> Result<(), BridgeError> {
        let ordinal = self.slide_ordinal(index)?;
        self.check_removable(ordinal, node)?;
        self.history.apply(
            self.deck.parts_mut(),
            Operation::DeleteNode {
                node: ObjectId {
                    part: ordinal,
                    node,
                },
            },
        )?;
        self.reports.remove(&index);
        Ok(())
    }

    pub(crate) fn check_removable(&self, ordinal: u32, node: u32) -> Result<(), BridgeError> {
        let id = ObjectId {
            part: ordinal,
            node,
        };
        let parts = self.deck.parts();
        let part = parts.get(ordinal).ok_or(TxnError::NoSuchObject(id))?;
        let shape = part.node(id).ok_or(TxnError::NoSuchObject(id))?;
        let animated = part.animated_spids();
        let spid_of = |n: &ShapeNode| n.non_visual.as_ref().and_then(|v| v.spid);
        let removable = spid_of(shape).is_some_and(|spid| {
            let shared = part.shape_tree().map_or(0, |root| {
                root.descendants()
                    .filter(|n| spid_of(n) == Some(spid))
                    .count()
            }) > 1;
            let names_animated = shape
                .descendants()
                .any(|n| spid_of(n).is_some_and(|s| animated.contains(&s)));
            !shared && !names_animated
        });
        if !removable {
            return Err(BridgeError::CannotDelete);
        }
        Ok(())
    }

    fn slide_of(&mut self, op: Option<Operation>) -> Option<usize> {
        self.wide = op
            .as_ref()
            .is_some_and(|op| design::redraws_all(op, &self.deck.parts().structure));
        let part = op?.part()?;
        self.deck
            .parts()
            .structure
            .slides
            .iter()
            .position(|&o| o == part)
    }

    pub fn undo(&mut self) -> Result<Option<usize>, BridgeError> {
        self.typing = None;
        let op = self.history.undo(&mut DeckDoc(
            &mut self.deck,
            &mut self.review,
            Some(&mut self.sections),
        ))?;
        self.reports.clear();
        Ok(self.slide_of(op))
    }

    pub fn redo(&mut self) -> Result<Option<usize>, BridgeError> {
        self.typing = None;
        let op = self.history.redo(&mut DeckDoc(
            &mut self.deck,
            &mut self.review,
            Some(&mut self.sections),
        ))?;
        self.reports.clear();
        Ok(self.slide_of(op))
    }

    pub fn undid_wide(&self) -> bool {
        self.wide
    }

    pub fn can_undo_redo(&self) -> (bool, bool) {
        (self.history.can_undo(), self.history.can_redo())
    }

    pub fn export_pdf(&mut self) -> Result<Vec<u8>, BridgeError> {
        let (pdf, reports) = self.deck.render_pdf(&PdfMetadata::default())?;
        for (index, report) in reports.iter().enumerate() {
            self.reports.insert(index, report.lines());
        }
        Ok(pdf)
    }

    pub fn report(&mut self, index: usize) -> Result<Vec<String>, BridgeError> {
        if !self.reports.contains_key(&index) {
            self.render_png(index, 64)?;
        }
        Ok(self.reports.get(&index).cloned().unwrap_or_default())
    }
}

thread_local! {
    static SESSION: RefCell<Option<Viewer>> = const { RefCell::new(None) };
}

fn js(e: BridgeError) -> JsError {
    JsError::new(&e.to_string())
}

fn with_viewer<T>(f: impl FnOnce(&mut Viewer) -> Result<T, BridgeError>) -> Result<T, JsError> {
    SESSION.with(|s| match s.borrow_mut().as_mut() {
        Some(v) => f(v).map_err(js),
        None => Err(js(BridgeError::NoDeck)),
    })
}

fn changed_code(v: &Viewer, slide: Option<usize>) -> i32 {
    if v.undid_wide() {
        return -2;
    }
    slide.map_or(-1, |i| i32::try_from(i).unwrap_or(-1))
}

#[wasm_bindgen]
#[must_use]
pub fn version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

#[wasm_bindgen]
pub fn open(bytes: Vec<u8>) -> Result<(), JsError> {
    let viewer = Viewer::open(bytes).map_err(js)?;
    SESSION.with(|s| *s.borrow_mut() = Some(viewer));
    Ok(())
}

#[wasm_bindgen]
pub fn close() {
    SESSION.with(|s| *s.borrow_mut() = None);
}

#[wasm_bindgen]
pub fn slide_count() -> Result<u32, JsError> {
    with_viewer(|v| Ok(u32::try_from(v.slide_count()).unwrap_or(u32::MAX)))
}

#[wasm_bindgen]
pub fn slide_size() -> Result<Vec<f64>, JsError> {
    with_viewer(|v| {
        let (cx, cy) = v.slide_size();
        Ok(vec![cx as f64, cy as f64])
    })
}

#[wasm_bindgen]
pub fn render_slide_png(index: u32, width: u32) -> Result<Vec<u8>, JsError> {
    with_viewer(|v| v.render_png(index as usize, width))
}

#[wasm_bindgen]
pub fn save_deck() -> Result<Vec<u8>, JsError> {
    with_viewer(|v| v.save())
}

#[wasm_bindgen]
pub fn export_pdf() -> Result<Vec<u8>, JsError> {
    with_viewer(|v| v.export_pdf())
}

#[wasm_bindgen]
pub fn slide_shapes(index: u32) -> Result<Vec<f64>, JsError> {
    with_viewer(|v| Ok(flat_boxes(v.shapes(index as usize)?)))
}

#[wasm_bindgen]
pub fn group_shapes(index: u32, group: u32) -> Result<Vec<f64>, JsError> {
    with_viewer(|v| Ok(flat_boxes(v.group_shapes(index as usize, group)?)))
}

fn flat_boxes(boxes: Vec<ShapeBox>) -> Vec<f64> {
    boxes
        .into_iter()
        .flat_map(|b| {
            [
                f64::from(b.node),
                b.x as f64,
                b.y as f64,
                b.cx as f64,
                b.cy as f64,
                f64::from(b.rotation),
                f64::from(b.flags),
            ]
        })
        .collect()
}

#[wasm_bindgen]
pub fn set_shape_transform(
    index: u32,
    node: u32,
    x: f64,
    y: f64,
    cx: f64,
    cy: f64,
    rotation: f64,
) -> Result<(), JsError> {
    with_viewer(|v| {
        v.set_transform(
            index as usize,
            node,
            (x as i64, y as i64, cx as i64, cy as i64),
            rotation as i32,
        )
    })
}

#[wasm_bindgen]
pub fn delete_shape(index: u32, node: u32) -> Result<(), JsError> {
    with_viewer(|v| v.delete(index as usize, node))
}

#[wasm_bindgen]
pub fn undo() -> Result<i32, JsError> {
    with_viewer(|v| {
        let slide = v.undo()?;
        Ok(changed_code(v, slide))
    })
}

#[wasm_bindgen]
pub fn redo() -> Result<i32, JsError> {
    with_viewer(|v| {
        let slide = v.redo()?;
        Ok(changed_code(v, slide))
    })
}

#[wasm_bindgen]
#[must_use]
pub fn undo_state() -> Vec<u8> {
    SESSION.with(|s| match s.borrow().as_ref() {
        Some(v) => {
            let (u, r) = v.can_undo_redo();
            vec![u8::from(u), u8::from(r)]
        }
        None => vec![0, 0],
    })
}

thread_local! {
    static LAST_RGBA_WIDTH: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

#[wasm_bindgen]
pub fn slide_report(index: u32) -> Result<Vec<String>, JsError> {
    with_viewer(|v| v.report(index as usize))
}

/* ── Presenting ─────────────────────────────────────────────── */

#[wasm_bindgen]
pub fn show_plan() -> Result<Vec<u32>, JsError> {
    with_viewer(|v| {
        let mut out = Vec::with_capacity(v.slide_count().saturating_mul(2));
        for i in 0..v.slide_count() {
            let s = v.show_slide(i)?;
            let mut flags = u32::from(s.hidden);
            let mut ms = 0;
            if let Some(t) = &s.transition {
                flags |= 2;
                if t.played_as_is {
                    flags |= 4;
                }
                ms = t.duration_ms;
            }
            out.extend_from_slice(&[flags, ms]);
        }
        Ok(out)
    })
}

#[wasm_bindgen]
pub fn slide_transition(index: u32) -> Result<String, JsError> {
    with_viewer(|v| {
        Ok(v.show_slide(index as usize)?
            .transition
            .map_or(String::new(), |t| t.effect.to_string()))
    })
}

#[wasm_bindgen]
pub fn slide_notes(index: u32) -> Result<String, JsError> {
    with_viewer(|v| v.notes_text(index as usize))
}

fn object(part: u32, node: u32) -> ObjectId {
    ObjectId { part, node }
}

fn to_u32(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

#[wasm_bindgen]
pub fn text_hit(index: u32, x: f64, y: f64) -> Result<Vec<f64>, JsError> {
    with_viewer(|v| {
        Ok(v.hit_text(index as usize, x, y)?
            .map(|(o, at)| vec![f64::from(o.part), f64::from(o.node), at as f64])
            .unwrap_or_default())
    })
}

#[wasm_bindgen]
pub fn text_offset_near(index: u32, part: u32, node: u32, x: f64, y: f64) -> Result<u32, JsError> {
    with_viewer(|v| {
        Ok(to_u32(v.offset_near(
            index as usize,
            object(part, node),
            x,
            y,
        )?))
    })
}

#[wasm_bindgen]
pub fn text_caret(index: u32, part: u32, node: u32, offset: u32) -> Result<Vec<f64>, JsError> {
    with_viewer(|v| {
        Ok(
            v.caret_rect(index as usize, object(part, node), offset as usize)?
                .to_vec(),
        )
    })
}

#[wasm_bindgen]
pub fn text_selection(
    index: u32,
    part: u32,
    node: u32,
    start: u32,
    end: u32,
) -> Result<Vec<f64>, JsError> {
    with_viewer(|v| {
        v.selection_rects(
            index as usize,
            object(part, node),
            start as usize,
            end as usize,
        )
    })
}

#[wasm_bindgen]
pub fn text_navigate(
    index: u32,
    part: u32,
    node: u32,
    offset: u32,
    how: u32,
) -> Result<u32, JsError> {
    with_viewer(|v| {
        let how = Move::from_code(how).ok_or(BridgeError::BadArgument)?;
        Ok(to_u32(v.navigate(
            index as usize,
            object(part, node),
            offset as usize,
            how,
        )?))
    })
}

#[wasm_bindgen]
pub fn text_length(part: u32, node: u32) -> Result<u32, JsError> {
    with_viewer(|v| Ok(to_u32(v.text_length(object(part, node))?)))
}

#[wasm_bindgen]
pub fn text_insert(
    part: u32,
    node: u32,
    at: u32,
    text: String,
    typing: bool,
) -> Result<bool, JsError> {
    with_viewer(|v| {
        v.edit(
            Operation::InsertText {
                object: object(part, node),
                at: at as usize,
                text,
            },
            typing,
        )
    })
}

#[wasm_bindgen]
pub fn text_delete(part: u32, node: u32, start: u32, end: u32) -> Result<bool, JsError> {
    with_viewer(|v| {
        v.edit(
            Operation::DeleteRange {
                object: object(part, node),
                start: start.min(end) as usize,
                end: start.max(end) as usize,
            },
            false,
        )
    })
}

#[wasm_bindgen]
pub fn text_toggle(
    part: u32,
    node: u32,
    start: u32,
    end: u32,
    which: u32,
) -> Result<bool, JsError> {
    with_viewer(|v| {
        let which = Toggle::from_code(which).ok_or(BridgeError::BadArgument)?;
        v.toggle(object(part, node), start as usize, end as usize, which)
    })
}

#[wasm_bindgen]
pub fn text_format_state(part: u32, node: u32, offset: u32) -> Result<u32, JsError> {
    with_viewer(|v| v.format_state(object(part, node), offset as usize))
}

#[wasm_bindgen]
pub fn edit_break_typing() {
    let _ = with_viewer(|v| {
        v.break_typing();
        Ok(())
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_that_are_no_deck_are_refused_with_the_readers_code() {
        let err = Viewer::open(b"not a zip".to_vec()).unwrap_err();
        assert!(err.code().starts_with("SLIDES-"), "{}", err.code());
        assert_ne!(err.code(), "SLIDES-WSM-0001");
    }
}

#[wasm_bindgen]
pub fn open_blank() -> Result<(), JsError> {
    let viewer = Viewer::blank().map_err(js)?;
    SESSION.with(|s| *s.borrow_mut() = Some(viewer));
    Ok(())
}

#[wasm_bindgen]
pub fn open_template(theme: u32) -> Result<(), JsError> {
    let viewer = Viewer::template(theme as usize).map_err(js)?;
    SESSION.with(|s| *s.borrow_mut() = Some(viewer));
    Ok(())
}

#[wasm_bindgen]
pub fn slide_layouts() -> Result<Vec<String>, JsError> {
    with_viewer(|v| {
        Ok(v.layouts()
            .into_iter()
            .flat_map(|(o, n)| [o.to_string(), n])
            .collect())
    })
}

#[wasm_bindgen]
pub fn slide_layout(index: u32) -> Result<i64, JsError> {
    with_viewer(|v| Ok(v.layout_of(index as usize).map_or(-1, i64::from)))
}

#[wasm_bindgen]
pub fn new_slide(at: u32, layout: u32) -> Result<u32, JsError> {
    with_viewer(|v| v.new_slide(at as usize, layout).map(to_u32))
}

#[wasm_bindgen]
pub fn duplicate_slide(index: u32) -> Result<u32, JsError> {
    with_viewer(|v| v.duplicate_slide(index as usize).map(to_u32))
}

#[wasm_bindgen]
pub fn delete_slide(index: u32) -> Result<(), JsError> {
    with_viewer(|v| v.delete_slide(index as usize))
}

#[wasm_bindgen]
pub fn move_slide(from: u32, to: u32) -> Result<(), JsError> {
    with_viewer(|v| v.move_slide(from as usize, to as usize))
}

#[wasm_bindgen]
pub fn hidden_slides() -> Result<Vec<u8>, JsError> {
    with_viewer(|v| {
        (0..v.slide_count())
            .map(|i| v.is_hidden(i).map(u8::from))
            .collect()
    })
}

#[wasm_bindgen]
pub fn set_slide_hidden(index: u32, hidden: bool) -> Result<(), JsError> {
    with_viewer(|v| v.set_hidden(index as usize, hidden))
}

#[wasm_bindgen]
pub fn insert_shape(
    index: u32,
    kind: u32,
    x: f64,
    y: f64,
    cx: f64,
    cy: f64,
) -> Result<u32, JsError> {
    with_viewer(|v| {
        let kind = Insert::from_u32(kind).ok_or(BridgeError::BadArgument)?;
        v.insert_shape(
            index as usize,
            kind,
            [x as i64, y as i64, cx as i64, cy as i64],
        )
    })
}

#[wasm_bindgen]
pub fn insert_picture(
    index: u32,
    bytes: Vec<u8>,
    x: f64,
    y: f64,
    cx: f64,
    cy: f64,
) -> Result<u32, JsError> {
    with_viewer(|v| {
        v.insert_picture(
            index as usize,
            bytes,
            [x as i64, y as i64, cx as i64, cy as i64],
        )
    })
}

#[wasm_bindgen]
#[must_use]
pub fn preset_names() -> Vec<String> {
    crate::slides::geometry::preset_shapes()
        .iter()
        .map(|d| d.name.to_string())
        .collect()
}

#[wasm_bindgen]
pub fn preset_icon(name: &str, w: f64, h: f64) -> String {
    preset_outline(name, w, h).unwrap_or_default()
}

#[wasm_bindgen]
#[allow(clippy::too_many_arguments)]
pub fn insert_preset(
    index: u32,
    preset: &str,
    label: &str,
    x: f64,
    y: f64,
    cx: f64,
    cy: f64,
    flags: u32,
) -> Result<u32, JsError> {
    with_viewer(|v| {
        let ends = match (flags >> 2) & 3 {
            0 => Ends::Plain,
            1 => Ends::Tail,
            _ => Ends::Both,
        };
        v.insert_preset(
            index as usize,
            preset,
            ends,
            label,
            [x as i64, y as i64, cx as i64, cy as i64],
            (flags & 1 != 0, flags & 2 != 0),
        )
    })
}

#[wasm_bindgen]
pub fn shape_handles(index: u32, node: u32) -> Result<Vec<f64>, JsError> {
    with_viewer(|v| v.handles(index as usize, node))
}

#[wasm_bindgen]
pub fn drag_shape_handle(
    index: u32,
    node: u32,
    handle: u32,
    x: f64,
    y: f64,
    first: bool,
) -> Result<bool, JsError> {
    with_viewer(|v| v.drag_handle(index as usize, node, handle as usize, (x, y), first))
}

#[wasm_bindgen]
pub fn set_shape_fill(index: u32, node: u32, spec: &str) -> Result<bool, JsError> {
    with_viewer(|v| v.set_fill(index as usize, node, spec))
}

#[wasm_bindgen]
pub fn set_shape_outline(index: u32, node: u32, what: u32, value: &str) -> Result<bool, JsError> {
    with_viewer(|v| v.set_outline(index as usize, node, what, value))
}

#[wasm_bindgen]
pub fn picture_crop(index: u32, node: u32) -> Result<Vec<i32>, JsError> {
    with_viewer(|v| v.picture_crop(index as usize, node).map(|c| c.to_vec()))
}

#[wasm_bindgen]
#[allow(clippy::too_many_arguments)]
pub fn set_picture_crop(
    index: u32,
    node: u32,
    l: i32,
    t: i32,
    r: i32,
    b: i32,
    x: f64,
    y: f64,
    cx: f64,
    cy: f64,
) -> Result<(), JsError> {
    with_viewer(|v| {
        v.set_picture_crop(
            index as usize,
            node,
            [l, t, r, b],
            (x as i64, y as i64, cx as i64, cy as i64),
        )
    })
}

#[wasm_bindgen]
pub fn reset_picture(index: u32, node: u32, and_size: bool) -> Result<bool, JsError> {
    with_viewer(|v| v.reset_picture(index as usize, node, and_size))
}

#[wasm_bindgen]
pub fn set_picture_style(index: u32, node: u32, name: &str) -> Result<bool, JsError> {
    with_viewer(|v| v.set_picture_style(index as usize, node, name))
}

#[wasm_bindgen]
pub fn set_shape_style(index: u32, node: u32, row: u32, column: u32) -> Result<bool, JsError> {
    with_viewer(|v| v.set_theme_style(index as usize, node, row, column))
}

#[wasm_bindgen]
pub fn slide_palette(index: u32) -> Result<Vec<String>, JsError> {
    with_viewer(|v| v.palette(index as usize))
}

fn bad<T>(v: Option<T>) -> Result<T, BridgeError> {
    v.ok_or(BridgeError::BadArgument)
}

#[wasm_bindgen]
pub fn transition_choice(index: u32) -> Result<Vec<u32>, JsError> {
    with_viewer(|v| {
        let c = v.transition_choice(index as usize)?;
        Ok(vec![
            c.kind.map_or(99, |k| k.code()),
            c.duration_ms,
            c.option.map_or(99, |o| o.code()),
            u32::from(c.on_click),
            c.after_ms.map_or(0, |ms| ms.saturating_add(1)),
        ])
    })
}

#[wasm_bindgen]
pub fn set_slide_transition(index: u32, kind: u32, option: u32, ms: u32) -> Result<bool, JsError> {
    with_viewer(|v| {
        let kind = bad(crate::slides::transaction::TransitionKind::from_code(kind))?;
        let option = crate::slides::transaction::TransitionOption::from_code(option);
        v.set_transition(index as usize, kind, option, ms)
    })
}

#[wasm_bindgen]
pub fn set_transition_advance(index: u32, on_click: bool, after_ms: u32) -> Result<bool, JsError> {
    with_viewer(|v| {
        v.set_transition_advance(
            index as usize,
            on_click,
            (after_ms != u32::MAX).then_some(after_ms),
        )
    })
}

#[wasm_bindgen]
pub fn show_advance() -> Result<Vec<u32>, JsError> {
    with_viewer(|v| {
        let mut out = Vec::with_capacity(v.slide_count().saturating_mul(2));
        for i in 0..v.slide_count() {
            let s = v.show_slide(i)?;
            out.push(u32::from(s.advance_on_click));
            out.push(s.advance_after_ms.map_or(0, |ms| ms.saturating_add(1)));
        }
        Ok(out)
    })
}

#[wasm_bindgen]
pub fn transition_to_all(index: u32) -> Result<bool, JsError> {
    with_viewer(|v| v.transition_to_all(index as usize))
}

#[wasm_bindgen]
pub fn slide_animations(index: u32) -> Result<Vec<f64>, JsError> {
    with_viewer(|v| {
        let boxes = v.shapes(index as usize)?;
        let mut out = Vec::new();
        for a in v.animations(index as usize)? {
            let b = a.node.and_then(|n| boxes.iter().find(|b| b.node == n));
            let e = &a.entry;
            out.extend_from_slice(&[
                a.node.map_or(-1.0, f64::from),
                e.kind.map_or(-1.0, |k| f64::from(k.code())),
                f64::from(animate::class_code(e.class)),
                f64::from(e.start.code()),
                f64::from(e.duration_ms),
            ]);
            match b {
                Some(b) => {
                    out.extend_from_slice(&[b.x as f64, b.y as f64, b.cx as f64, b.cy as f64])
                }
                None => out.extend_from_slice(&[0.0; 4]),
            }
            out.extend_from_slice(&[
                e.option.map_or(-1.0, |o| f64::from(o.code())),
                f64::from(e.delay_ms),
            ]);
        }
        Ok(out)
    })
}

#[wasm_bindgen]
pub fn shape_name(index: u32, node: u32) -> Result<String, JsError> {
    with_viewer(|v| v.shape_name(index as usize, node))
}

#[wasm_bindgen]
pub fn add_animation(index: u32, node: u32, kind: u32, start: u32) -> Result<bool, JsError> {
    with_viewer(|v| {
        let kind = bad(crate::slides::transaction::EffectKind::from_code(kind))?;
        let start = bad(crate::slides::transaction::EffectStart::from_code(start))?;
        v.add_animation(index as usize, node, kind, start)
    })
}

#[wasm_bindgen]
pub fn replace_animation(index: u32, node: u32, kind: i32) -> Result<bool, JsError> {
    with_viewer(|v| {
        let kind = match u32::try_from(kind) {
            Ok(k) => Some(bad(crate::slides::transaction::EffectKind::from_code(k))?),
            Err(_) => None,
        };
        v.replace_animation(index as usize, node, kind)
    })
}

#[wasm_bindgen]
pub fn remove_animation(index: u32, at: u32) -> Result<bool, JsError> {
    with_viewer(|v| v.remove_animation(index as usize, at as usize))
}

#[wasm_bindgen]
pub fn move_animation(index: u32, from: u32, to: u32) -> Result<bool, JsError> {
    with_viewer(|v| v.move_animation(index as usize, from as usize, to as usize))
}

#[wasm_bindgen]
pub fn set_animation_start(index: u32, at: u32, start: u32) -> Result<bool, JsError> {
    with_viewer(|v| {
        let start = bad(crate::slides::transaction::EffectStart::from_code(start))?;
        v.set_animation_start(index as usize, at as usize, start)
    })
}

#[wasm_bindgen]
pub fn set_animation(
    index: u32,
    at: u32,
    option: u32,
    ms: u32,
    delay: u32,
) -> Result<bool, JsError> {
    with_viewer(|v| {
        let option = crate::slides::transaction::EffectOption::from_code(option);
        v.set_animation(index as usize, at as usize, option, ms, delay)
    })
}

#[wasm_bindgen]
pub fn paint_animation(index: u32, from: u32, to: u32) -> Result<bool, JsError> {
    with_viewer(|v| v.paint_animation(index as usize, from, to))
}

#[wasm_bindgen]
pub fn render_slide_png_hiding(
    index: u32,
    width: u32,
    nodes: Vec<u32>,
) -> Result<Vec<u8>, JsError> {
    with_viewer(|v| v.render_png_hiding(index as usize, width, &nodes))
}

#[wasm_bindgen]
pub fn transition_direction(index: u32) -> Result<String, JsError> {
    with_viewer(|v| {
        Ok(v.show_slide(index as usize)?
            .transition
            .map_or(String::new(), |t| t.direction))
    })
}

#[wasm_bindgen]
pub fn insert_table(
    index: u32,
    rows: u32,
    columns: u32,
    x: f64,
    y: f64,
    cx: f64,
    cy: f64,
) -> Result<u32, JsError> {
    with_viewer(|v| {
        v.insert_table(
            index as usize,
            rows as usize,
            columns as usize,
            [x as i64, y as i64, cx as i64, cy as i64],
        )
    })
}

#[wasm_bindgen]
pub fn table_shape(index: u32, node: u32) -> Result<Vec<f64>, JsError> {
    with_viewer(|v| {
        Ok(v.table_shape(index as usize, node)?
            .into_iter()
            .map(|n| n as f64)
            .collect())
    })
}

#[wasm_bindgen]
pub fn table_cell_text(index: u32, node: u32, row: u32, column: u32) -> Result<String, JsError> {
    with_viewer(|v| v.table_cell_text(index as usize, node, row as usize, column as usize))
}

#[wasm_bindgen]
pub fn set_table_cell_text(
    index: u32,
    node: u32,
    row: u32,
    column: u32,
    text: String,
) -> Result<bool, JsError> {
    with_viewer(|v| {
        v.set_table_cell_text(index as usize, node, row as usize, column as usize, &text)
    })
}

#[wasm_bindgen]
pub fn edit_table(index: u32, node: u32, what: u32, at: u32) -> Result<bool, JsError> {
    with_viewer(|v| {
        let edit = TableEdit::from_u32(what).ok_or(BridgeError::BadArgument)?;
        v.edit_table(index as usize, node, edit, at as usize)
    })
}

#[wasm_bindgen]
pub fn table_styles() -> Result<Vec<String>, JsError> {
    with_viewer(|v| {
        Ok(v.table_styles()
            .into_iter()
            .flat_map(|(id, name)| [id, name])
            .collect())
    })
}

#[wasm_bindgen]
pub fn table_style(index: u32, node: u32) -> Result<String, JsError> {
    with_viewer(|v| v.table_style(index as usize, node))
}

#[wasm_bindgen]
pub fn set_table_style(index: u32, node: u32, style: String) -> Result<bool, JsError> {
    with_viewer(|v| v.set_table_style(index as usize, node, &style))
}

#[wasm_bindgen]
pub fn insert_chart(
    index: u32,
    kind: u32,
    x: f64,
    y: f64,
    cx: f64,
    cy: f64,
) -> Result<u32, JsError> {
    with_viewer(|v| {
        let kind = crate::slides::export::new_chart::NewChartKind::from_u32(kind)
            .ok_or(BridgeError::BadArgument)?;
        v.insert_chart(
            index as usize,
            kind,
            [x as i64, y as i64, cx as i64, cy as i64],
        )
    })
}

#[wasm_bindgen]
pub fn chart_data(index: u32, node: u32) -> Result<Vec<String>, JsError> {
    with_viewer(|v| {
        let g = v.chart_grid(index as usize, node)?;
        let mut out = vec![
            g.kind.code().to_string(),
            g.categories.len().to_string(),
            g.series.len().to_string(),
        ];
        out.extend(g.categories.iter().cloned());
        for (name, values) in &g.series {
            out.push(name.clone());
            out.extend(
                values
                    .iter()
                    .map(|x| x.map_or(String::new(), |x| x.to_string())),
            );
        }
        Ok(out)
    })
}

#[wasm_bindgen]
pub fn set_chart_data(index: u32, node: u32, data: Vec<String>) -> Result<bool, JsError> {
    with_viewer(|v| {
        let num = |i: usize| -> Result<usize, BridgeError> {
            data.get(i)
                .and_then(|s| s.parse::<usize>().ok())
                .filter(|n| *n <= crate::slides::export::new_chart::MAX_GRID_SIDE)
                .ok_or(BridgeError::BadArgument)
        };
        let (n, m) = (num(1)?, num(2)?);
        let mut it = data.iter().skip(3);
        let categories: Vec<String> = it.by_ref().take(n).cloned().collect();
        let mut series = Vec::new();
        for _ in 0..m {
            let name = it.next().cloned().ok_or(BridgeError::BadArgument)?;
            let values = it
                .by_ref()
                .take(n)
                .map(|s| s.trim().parse::<f64>().ok().filter(|x| x.is_finite()))
                .collect();
            series.push((name, values));
        }
        if categories.len() != n {
            return Err(BridgeError::BadArgument);
        }
        let kind = v.chart_grid(index as usize, node)?.kind;
        v.set_chart_grid(
            index as usize,
            node,
            crate::slides::export::new_chart::ChartGrid {
                kind,
                categories,
                series,
            },
        )
    })
}

#[wasm_bindgen]
pub fn text_run_state(part: u32, node: u32, offset: u32) -> Result<Vec<String>, JsError> {
    with_viewer(|v| v.run_state(object(part, node), offset as usize))
}

#[wasm_bindgen]
pub fn text_set_font(
    part: u32,
    node: u32,
    start: u32,
    end: u32,
    fields: Vec<String>,
) -> Result<bool, JsError> {
    with_viewer(|v| {
        if !fields.len().is_multiple_of(2) {
            return Err(BridgeError::BadArgument);
        }
        let pairs: Vec<(&str, &str)> = fields
            .chunks_exact(2)
            .map(|p| (p[0].as_str(), p[1].as_str()))
            .collect();
        v.set_font(object(part, node), (start as usize, end as usize), &pairs)
    })
}

#[wasm_bindgen]
pub fn text_change_case(
    part: u32,
    node: u32,
    start: u32,
    end: u32,
    mode: &str,
) -> Result<bool, JsError> {
    with_viewer(|v| v.change_case(object(part, node), (start as usize, end as usize), mode))
}

#[wasm_bindgen]
pub fn text_set_run(
    part: u32,
    node: u32,
    start: u32,
    end: u32,
    what: u32,
    value: &str,
) -> Result<bool, JsError> {
    with_viewer(|v| {
        let what = format::RunSetting::from_code(what).ok_or(BridgeError::BadArgument)?;
        v.set_run(
            object(part, node),
            (start as usize, end as usize),
            what,
            value,
        )
    })
}

#[wasm_bindgen]
pub fn text_grow(part: u32, node: u32, start: u32, end: u32, up: bool) -> Result<bool, JsError> {
    with_viewer(|v| v.grow_text(object(part, node), (start as usize, end as usize), up))
}

#[wasm_bindgen]
pub fn text_set_paragraphs(
    part: u32,
    node: u32,
    start: u32,
    end: u32,
    what: u32,
    value: &str,
) -> Result<bool, JsError> {
    with_viewer(|v| {
        v.set_paragraphs(
            object(part, node),
            (start as usize, end as usize),
            what,
            value,
        )
    })
}

#[wasm_bindgen]
pub fn arrange_order(index: u32, node: u32, order: u32) -> Result<bool, JsError> {
    with_viewer(|v| {
        let order = Order::from_code(order).ok_or(BridgeError::BadArgument)?;
        v.reorder(index as usize, node, order)
    })
}

#[wasm_bindgen]
pub fn arrange_flip(index: u32, node: u32, horizontal: bool) -> Result<bool, JsError> {
    with_viewer(|v| v.flip(index as usize, node, horizontal))
}

#[wasm_bindgen]
pub fn find_text(query: String, match_case: bool) -> Result<Vec<u32>, JsError> {
    with_viewer(|v| {
        let mut out = Vec::new();
        for f in v.find_text(&query, match_case)? {
            out.extend_from_slice(&[
                to_u32(f.index),
                f.object.part,
                f.object.node,
                to_u32(f.start),
                to_u32(f.end),
            ]);
        }
        Ok(out)
    })
}

#[wasm_bindgen]
pub fn replace_text_all(query: String, with: String, match_case: bool) -> Result<u32, JsError> {
    with_viewer(|v| v.replace_text_all(&query, &with, match_case).map(to_u32))
}

#[wasm_bindgen]
pub fn replace_text_one(
    part: u32,
    node: u32,
    start: u32,
    end: u32,
    with: String,
) -> Result<bool, JsError> {
    with_viewer(|v| v.replace_one(object(part, node), start as usize, end as usize, &with))
}

#[wasm_bindgen]
pub fn reset_slide(index: u32) -> Result<bool, JsError> {
    with_viewer(|v| v.reset_slide(index as usize))
}

#[wasm_bindgen]
pub fn insert_wordart(
    index: u32,
    style: u32,
    x: f64,
    y: f64,
    cx: f64,
    cy: f64,
) -> Result<u32, JsError> {
    with_viewer(|v| {
        let n = style as usize;
        if n >= build::WORDART_STYLES.len() {
            return Err(BridgeError::BadArgument);
        }
        v.insert_shape(
            index as usize,
            Insert::WordArt(n),
            [x as i64, y as i64, cx as i64, cy as i64],
        )
    })
}

#[wasm_bindgen]
pub fn wordart_styles() -> Vec<String> {
    build::WORDART_STYLES
        .iter()
        .map(|s| s.0.to_owned())
        .collect()
}

#[wasm_bindgen]
pub fn set_shape_link(index: u32, node: u32, url: String) -> Result<bool, JsError> {
    with_viewer(|v| {
        let url = url.trim();
        v.set_shape_link(index as usize, node, (!url.is_empty()).then_some(url))
    })
}

#[wasm_bindgen]
pub fn shape_link(index: u32, node: u32) -> Result<Option<String>, JsError> {
    with_viewer(|v| Ok(v.shape_link(index as usize, node)))
}

#[wasm_bindgen]
pub fn header_footer(
    index: u32,
    all: bool,
    date: String,
    footer: String,
    slide_number: bool,
    not_on_title: bool,
) -> Result<bool, JsError> {
    let some = |s: String| (!s.trim().is_empty()).then_some(s);
    with_viewer(|v| {
        v.header_footer(
            index as usize,
            all,
            &HeaderFooter {
                date: some(date),
                footer: some(footer),
                slide_number,
                not_on_title,
            },
        )
    })
}

#[wasm_bindgen]
pub fn slide_sections() -> Result<Vec<String>, JsError> {
    with_viewer(|v| {
        Ok(v.sections()
            .into_iter()
            .flat_map(|(s, i)| [s.name, i.to_string()])
            .collect())
    })
}

#[wasm_bindgen]
pub fn section_add(
    index: u32,
    name: String,
    id: String,
    default_id: String,
) -> Result<bool, JsError> {
    with_viewer(|v| v.add_section(index as usize, &name, &id, &default_id))
}

#[wasm_bindgen]
pub fn section_rename(at: u32, name: String) -> Result<bool, JsError> {
    with_viewer(|v| v.rename_section(at as usize, &name))
}

#[wasm_bindgen]
pub fn section_remove(at: u32) -> Result<bool, JsError> {
    with_viewer(|v| v.remove_section(at as usize))
}

#[wasm_bindgen]
pub fn slide_outline(index: u32) -> Result<Vec<i64>, JsError> {
    with_viewer(|v| {
        let o = v.outline(index as usize)?;
        Ok(vec![
            i64::from(o.part),
            o.title.map_or(-1, i64::from),
            o.body.map_or(-1, i64::from),
        ])
    })
}

#[wasm_bindgen]
pub fn text_replace_all(part: u32, node: u32, text: String) -> Result<bool, JsError> {
    with_viewer(|v| v.replace_text(object(part, node), &text))
}

#[wasm_bindgen]
pub fn text_paste_rich(
    part: u32,
    node: u32,
    start: u32,
    end: u32,
    texts: Vec<String>,
    looks: Vec<i32>,
    lists: Vec<u8>,
) -> Result<u32, JsError> {
    with_viewer(|v| {
        if looks.len() != texts.len().saturating_mul(5) || !lists.len().is_multiple_of(2) {
            return Err(BridgeError::BadArgument);
        }
        let flag = |n: i32| (n >= 0).then_some(n > 0);
        let pieces: Vec<format::RichPiece> = texts
            .into_iter()
            .zip(looks.chunks_exact(5))
            .map(|(text, l)| format::RichPiece {
                text,
                bold: l.first().copied().and_then(flag),
                italic: l.get(1).copied().and_then(flag),
                underline: l.get(2).copied().and_then(flag),
                size: l.get(3).copied().filter(|&n| n > 0),
                color: l.get(4).copied().and_then(|n| u32::try_from(n).ok()),
            })
            .collect();
        let paragraphs: Vec<format::RichParagraph> = lists
            .chunks_exact(2)
            .map(|p| format::RichParagraph {
                list: p.first().copied().unwrap_or(0),
                level: p.get(1).copied().unwrap_or(0),
            })
            .collect();
        v.paste_rich(
            object(part, node),
            (start as usize, end as usize),
            &pieces,
            &paragraphs,
        )
        .map(to_u32)
    })
}

#[wasm_bindgen]
pub fn text_slice(part: u32, node: u32, start: u32, end: u32) -> Result<String, JsError> {
    with_viewer(|v| v.text_slice(object(part, node), start as usize, end as usize))
}

#[wasm_bindgen]
pub fn font_families() -> String {
    format::font_families_json()
}

#[wasm_bindgen]
pub fn font_css_stack(name: &str) -> String {
    crate::fonts::substitution::css_stack(name)
}

#[wasm_bindgen]
pub fn font_face_bytes(name: &str) -> Vec<u8> {
    crate::fonts::faces::face_bytes_for(Some(name), false, false).to_vec()
}

#[wasm_bindgen]
pub fn copy_shapes(index: u32, nodes: Vec<u32>) -> Result<u32, JsError> {
    let clip = with_viewer(|v| v.copy_shapes(index as usize, &nodes))?;
    let n = to_u32(clip.len());
    clipboard::keep(clip);
    Ok(n)
}

#[wasm_bindgen]
pub fn copy_slides(indices: Vec<u32>) -> Result<u32, JsError> {
    let indices: Vec<usize> = indices.into_iter().map(|i| i as usize).collect();
    let clip = with_viewer(|v| v.copy_slides(&indices))?;
    let n = to_u32(clip.len());
    clipboard::keep_slides(clip);
    Ok(n)
}

#[wasm_bindgen]
pub fn clipboard_slides() -> u32 {
    clipboard::kept_slides().map_or(0, |c| to_u32(c.len()))
}

#[wasm_bindgen]
pub fn paste_slides(at: u32) -> Result<Vec<u32>, JsError> {
    let Some(clip) = clipboard::kept_slides() else {
        return Ok(Vec::new());
    };
    with_viewer(|v| {
        let other = !clip.from(v);
        let first = v.paste_slides(at as usize, &clip)?;
        let skipped = if other { clip.skipped() } else { 0 };
        Ok(vec![to_u32(first), to_u32(clip.len()), to_u32(skipped)])
    })
}

#[wasm_bindgen]
pub fn clipboard_shapes() -> u32 {
    clipboard::kept().map_or(0, |c| to_u32(c.len()))
}

#[wasm_bindgen]
pub fn paste_shapes(index: u32) -> Result<Vec<u32>, JsError> {
    let Some(clip) = clipboard::kept() else {
        return Ok(Vec::new());
    };
    with_viewer(|v| v.paste_shapes(index as usize, &clip))
}

#[wasm_bindgen]
pub fn duplicate_shapes(index: u32, nodes: Vec<u32>) -> Result<Vec<u32>, JsError> {
    with_viewer(|v| v.duplicate_shapes(index as usize, &nodes))
}

#[wasm_bindgen]
pub fn set_shape_transforms(index: u32, boxes: Vec<f64>) -> Result<(), JsError> {
    with_viewer(|v| {
        if !boxes.len().is_multiple_of(6) {
            return Err(BridgeError::BadArgument);
        }
        let mut out = Vec::with_capacity(boxes.len() / 6);
        for b in boxes.chunks_exact(6) {
            let mut one = [0i64; 6];
            for (slot, &x) in one.iter_mut().zip(b) {
                if !x.is_finite() {
                    return Err(BridgeError::BadArgument);
                }
                #[allow(clippy::cast_possible_truncation)]
                {
                    *slot = x.round() as i64;
                }
            }
            out.push(one);
        }
        v.set_transforms(index as usize, &out)
    })
}

#[wasm_bindgen]
pub fn delete_shapes(index: u32, nodes: Vec<u32>) -> Result<(), JsError> {
    with_viewer(|v| v.delete_shapes(index as usize, &nodes))
}

#[wasm_bindgen]
pub fn group_selection(index: u32, nodes: Vec<u32>) -> Result<u32, JsError> {
    with_viewer(|v| v.group(index as usize, &nodes))
}

#[wasm_bindgen]
pub fn ungroup_shape(index: u32, node: u32) -> Result<Vec<u32>, JsError> {
    with_viewer(|v| v.ungroup(index as usize, node))
}

#[wasm_bindgen]
pub fn shape_alt_text(index: u32, node: u32) -> Result<String, JsError> {
    with_viewer(|v| v.alt_text(index as usize, node))
}

#[wasm_bindgen]
pub fn set_shape_alt_text(index: u32, node: u32, text: &str) -> Result<bool, JsError> {
    with_viewer(|v| v.set_alt_text(index as usize, node, text))
}

#[wasm_bindgen]
pub fn change_slide_layout(index: u32, layout: u32) -> Result<bool, JsError> {
    with_viewer(|v| v.change_layout(index as usize, layout))
}
