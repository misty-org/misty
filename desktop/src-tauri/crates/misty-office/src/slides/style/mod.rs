pub mod text;

use crate::slides::model::presentation::{Point, PositiveSize};
use crate::slides::model::shape::{NodeKind, ObjectId, Placeholder, PlaceholderType, ShapeNode};
use crate::slides::model::slide::{Background, HeaderFooter, SlideKind, SlidePart, SlideParts};
use crate::slides::model::theme::{ColorMap, ColorMapOverride};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Level {
    Slide,
    Layout,
    Master,
    Presentation,
    SchemaDefault,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Resolved<T> {
    pub value: T,
    pub from: Level,
}

impl<T> Resolved<T> {
    fn new(value: T, from: Level) -> Self {
        Self { value, from }
    }
}

pub const UNMATCHED_INDEX: u32 = u32::MAX;

pub fn placeholder_type(ph: &Placeholder) -> PlaceholderType {
    ph.placeholder_type.unwrap_or(PlaceholderType::Obj)
}

pub fn placeholder_index(ph: &Placeholder) -> u32 {
    ph.idx.unwrap_or(0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlaceholderClass {
    Title,
    Body,
    DateTime,
    Footer,
    SlideNumber,
    Header,
    SlideImage,
}

pub fn class_of(t: PlaceholderType) -> PlaceholderClass {
    use PlaceholderType as T;
    match t {
        T::Title | T::CtrTitle => PlaceholderClass::Title,
        T::Dt => PlaceholderClass::DateTime,
        T::Ftr => PlaceholderClass::Footer,
        T::SldNum => PlaceholderClass::SlideNumber,
        T::Hdr => PlaceholderClass::Header,
        T::SldImg => PlaceholderClass::SlideImage,
        T::Body
        | T::SubTitle
        | T::Obj
        | T::Chart
        | T::Tbl
        | T::ClipArt
        | T::Dgm
        | T::Media
        | T::Pic => PlaceholderClass::Body,
    }
}

pub fn placeholder_of(node: &ShapeNode) -> Option<&Placeholder> {
    if matches!(node.kind, NodeKind::Connector | NodeKind::Group) {
        return None;
    }
    node.placeholder()
}

pub fn placeholders(part: &SlidePart) -> impl Iterator<Item = (&ShapeNode, &Placeholder)> {
    part.shape_tree()
        .into_iter()
        .flat_map(ShapeNode::descendants)
        .filter_map(|n| placeholder_of(n).map(|ph| (n, ph)))
}

pub fn match_by_index<'a>(ph: &Placeholder, layout: &'a SlidePart) -> Option<&'a ShapeNode> {
    let idx = placeholder_index(ph);
    if idx == UNMATCHED_INDEX {
        return None;
    }
    placeholders(layout)
        .find(|(_, other)| placeholder_index(other) == idx)
        .map(|(n, _)| n)
}

pub fn match_by_type<'a>(ph: &Placeholder, master: &'a SlidePart) -> Option<&'a ShapeNode> {
    let t = placeholder_type(ph);
    placeholders(master)
        .find(|(_, other)| placeholder_type(other) == t)
        .or_else(|| {
            placeholders(master).find(|(_, other)| class_of(placeholder_type(other)) == class_of(t))
        })
        .map(|(n, _)| n)
}

pub fn match_by_exact_type<'a>(ph: &Placeholder, master: &'a SlidePart) -> Option<&'a ShapeNode> {
    let t = placeholder_type(ph);
    placeholders(master)
        .find(|(_, other)| placeholder_type(other) == t)
        .map(|(n, _)| n)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Inheritance<'a> {
    pub layout: Option<&'a ShapeNode>,
    pub master: Option<&'a ShapeNode>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EffectiveTransform {
    pub offset: Point,
    pub extent: PositiveSize,
    pub rotation: i32,
    pub flip_h: bool,
    pub flip_v: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EffectiveHeaderFooter {
    pub slide_number: bool,
    pub header: bool,
    pub footer: bool,
    pub date_time: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextStyle {
    Title,
    Body,
    Other,
    Notes,
    PresentationDefault,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Chain<'a> {
    pub slide: Option<&'a SlidePart>,
    pub layout: Option<&'a SlidePart>,
    pub master: Option<&'a SlidePart>,
}

impl<'a> Chain<'a> {
    pub fn of(parts: &'a SlideParts, ordinal: u32) -> Self {
        let Some(part) = parts.get(ordinal) else {
            return Self::default();
        };
        let entry = parts.structure.entry(ordinal);
        match part.kind {
            SlideKind::Slide | SlideKind::Notes => {
                let (layout, master) = parts.chain(ordinal);
                Self {
                    slide: Some(part),
                    layout,
                    master,
                }
            }
            SlideKind::Layout => Self {
                slide: None,
                layout: Some(part),
                master: entry.and_then(|e| e.master).and_then(|o| parts.get(o)),
            },
            SlideKind::Master | SlideKind::NotesMaster | SlideKind::HandoutMaster => Self {
                slide: None,
                layout: None,
                master: Some(part),
            },
        }
    }

    fn is_notes(&self) -> bool {
        self.slide.is_some_and(|s| s.kind == SlideKind::Notes)
    }

    fn level_of(&self, id: ObjectId) -> Option<Level> {
        let holds = |p: Option<&SlidePart>| p.is_some_and(|p| p.id.part == id.part);
        if holds(self.slide) {
            Some(Level::Slide)
        } else if holds(self.layout) {
            Some(Level::Layout)
        } else if holds(self.master) {
            Some(Level::Master)
        } else {
            None
        }
    }

    pub fn inherited(&self, shape: &ShapeNode) -> Inheritance<'a> {
        let Some(ph) = placeholder_of(shape) else {
            return Inheritance::default();
        };
        match self.level_of(shape.id) {
            Some(Level::Slide) if self.is_notes() => Inheritance {
                layout: None,
                master: self.master.and_then(|m| match_by_exact_type(ph, m)),
            },
            Some(Level::Slide) => {
                let layout = self.layout.and_then(|l| match_by_index(ph, l));
                let master = layout
                    .and_then(placeholder_of)
                    .and_then(|lph| self.master.and_then(|m| match_by_type(lph, m)));
                Inheritance { layout, master }
            }
            Some(Level::Layout) => Inheritance {
                layout: None,
                master: self.master.and_then(|m| match_by_type(ph, m)),
            },
            _ => Inheritance::default(),
        }
    }

    fn levels(&self, shape: &'a ShapeNode) -> Vec<(&'a ShapeNode, Level)> {
        let own = self.level_of(shape.id).unwrap_or(Level::Slide);
        let inherited = self.inherited(shape);
        let mut out = vec![(shape, own)];
        out.extend(inherited.layout.map(|n| (n, Level::Layout)));
        out.extend(inherited.master.map(|n| (n, Level::Master)));
        out
    }

    pub fn placeholder_type(&self, shape: &'a ShapeNode) -> Option<Resolved<PlaceholderType>> {
        placeholder_of(shape)?;
        let stated = self.levels(shape).into_iter().find_map(|(n, level)| {
            placeholder_of(n)?
                .placeholder_type
                .map(|t| Resolved::new(t, level))
        });
        Some(stated.unwrap_or(Resolved::new(PlaceholderType::Obj, Level::SchemaDefault)))
    }

    pub fn transform(&self, shape: &'a ShapeNode) -> Option<Resolved<EffectiveTransform>> {
        self.levels(shape).into_iter().find_map(|(n, level)| {
            let t = n.transform?;
            Some(Resolved::new(
                EffectiveTransform {
                    offset: t.offset?,
                    extent: t.extent?,
                    rotation: t.rotation.unwrap_or(0),
                    flip_h: t.flip_h.unwrap_or(false),
                    flip_v: t.flip_v.unwrap_or(false),
                },
                level,
            ))
        })
    }

    pub fn color_map(&self) -> Option<Resolved<&'a ColorMap>> {
        let overriding = |p: Option<&'a SlidePart>| match p?.color_map_override.as_ref()? {
            ColorMapOverride::Override(map) => Some(map),
            ColorMapOverride::Master => None,
        };
        if let Some(map) = overriding(self.slide) {
            return Some(Resolved::new(map, Level::Slide));
        }
        if let Some(map) = overriding(self.layout) {
            return Some(Resolved::new(map, Level::Layout));
        }
        let map = self.master?.color_map.as_ref()?;
        Some(Resolved::new(map, Level::Master))
    }

    pub fn background(&self) -> Option<Resolved<&'a Background>> {
        let bg = |p: Option<&'a SlidePart>| p?.common.as_ref()?.background.as_ref();
        [
            (self.slide, Level::Slide),
            (self.layout, Level::Layout),
            (self.master, Level::Master),
        ]
        .into_iter()
        .find_map(|(p, level)| bg(p).map(|b| Resolved::new(b, level)))
    }

    pub fn layout_shapes_visible(&self) -> Resolved<bool> {
        match self.slide.and_then(|s| s.show_master_shapes) {
            Some(v) => Resolved::new(v, Level::Slide),
            None => Resolved::new(true, Level::SchemaDefault),
        }
    }

    pub fn master_shapes_visible(&self) -> Resolved<bool> {
        let slide = self.slide.and_then(|s| s.show_master_shapes);
        let layout = self.layout.and_then(|l| l.show_master_shapes);
        match (slide, layout) {
            (Some(false), _) => Resolved::new(false, Level::Slide),
            (_, Some(false)) => Resolved::new(false, Level::Layout),
            (Some(true), _) => Resolved::new(true, Level::Slide),
            (_, Some(true)) => Resolved::new(true, Level::Layout),
            (None, None) => Resolved::new(true, Level::SchemaDefault),
        }
    }

    pub fn inherited_shapes(&self) -> Vec<&'a ShapeNode> {
        let drawable = |p: Option<&'a SlidePart>| {
            p.and_then(SlidePart::shape_tree)
                .into_iter()
                .flat_map(|t| t.children.iter())
                .filter(|n| placeholder_of(n).is_none())
        };
        let mut out = Vec::new();
        if self.slide.is_some() || self.layout.is_some() {
            if self.master_shapes_visible().value {
                out.extend(drawable(self.master));
            }
            if self.slide.is_some() && self.layout_shapes_visible().value {
                out.extend(drawable(self.layout));
            }
        }
        out
    }

    pub fn header_footer(&self) -> Option<Resolved<EffectiveHeaderFooter>> {
        let effective = |hf: &HeaderFooter| EffectiveHeaderFooter {
            slide_number: hf.slide_number.unwrap_or(true),
            header: hf.header.unwrap_or(true),
            footer: hf.footer.unwrap_or(true),
            date_time: hf.date_time.unwrap_or(true),
        };
        [(self.layout, Level::Layout), (self.master, Level::Master)]
            .into_iter()
            .find_map(|(p, level)| {
                p?.header_footer
                    .as_ref()
                    .map(|hf| Resolved::new(effective(hf), level))
            })
    }

    pub fn text_style(&self, shape: &'a ShapeNode) -> Resolved<TextStyle> {
        let wanted = match self.placeholder_type(shape).map(|t| t.value) {
            None => TextStyle::Other,
            Some(t) => match class_of(t) {
                PlaceholderClass::Title => TextStyle::Title,
                PlaceholderClass::Body if self.is_notes() => TextStyle::Notes,
                PlaceholderClass::Body => TextStyle::Body,
                _ => TextStyle::Other,
            },
        };
        let present = match wanted {
            _ if self.is_notes() && wanted != TextStyle::Notes => false,
            slot => self.master_list_style(slot).is_some(),
        };
        if present {
            Resolved::new(wanted, Level::Master)
        } else {
            Resolved::new(TextStyle::PresentationDefault, Level::Presentation)
        }
    }
}
