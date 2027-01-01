use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;

use crate::slides::export::writer::MediaBytes;
use crate::slides::model::fill::Fill;
use crate::slides::model::shape::{NodeKind, ObjectId, PlaceholderType, ShapeNode};
use crate::slides::model::slide::{PartEntry, SlidePart};
use crate::slides::model::text::TextBody;
use crate::slides::model::text::{Bullet, CharacterProperties, TextItem};
use crate::slides::transaction::Operation;

use crate::slides::wasm::build::{MAX_PICTURE_BYTES, Origin, embed, highest, renumber_part, sniff};
use crate::slides::wasm::{BridgeError, Viewer};

pub const MAX_CLIP_SHAPES: usize = 1000;

pub const PASTE_OFFSET: i64 = 152_400;

#[derive(Debug, Clone)]
pub struct ClipShape {
    node: ShapeNode,
    picture: Option<MediaBytes>,
}

#[derive(Debug, Clone)]
pub struct Clip {
    serial: u64,
    part: u32,
    shapes: Vec<ClipShape>,
}

impl Clip {
    pub fn len(&self) -> usize {
        self.shapes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.shapes.is_empty()
    }
}

pub const MAX_CLIP_SLIDES: usize = 1000;

type PlaceholderKey = (u8, Option<u32>);

type PlaceholderText = (PlaceholderKey, Option<TextBody>);

#[derive(Debug, Clone)]
pub struct ClipSlide {
    ordinal: u32,
    entry: PartEntry,
    part: SlidePart,
    layout_name: Option<String>,
    shapes: Vec<(Option<PlaceholderText>, ClipShape)>,
    skipped: usize,
}

#[derive(Debug, Clone)]
pub struct SlideClip {
    serial: u64,
    slides: Vec<ClipSlide>,
}

impl SlideClip {
    pub fn len(&self) -> usize {
        self.slides.len()
    }

    pub fn is_empty(&self) -> bool {
        self.slides.is_empty()
    }

    pub fn from(&self, viewer: &Viewer) -> bool {
        self.serial == viewer.serial
    }

    pub fn skipped(&self) -> usize {
        self.slides.iter().map(|s| s.skipped).sum()
    }
}

thread_local! {
    static NEXT_SERIAL: Cell<u64> = const { Cell::new(0) };
    pub(crate) static CLIPBOARD: RefCell<Option<Clip>> = const { RefCell::new(None) };
    static SLIDE_CLIPBOARD: RefCell<Option<SlideClip>> = const { RefCell::new(None) };
}

pub(crate) fn keep_slides(clip: SlideClip) {
    SLIDE_CLIPBOARD.with(|c| *c.borrow_mut() = Some(clip));
}

pub(crate) fn kept_slides() -> Option<SlideClip> {
    SLIDE_CLIPBOARD.with(|c| c.borrow().clone())
}

fn placeholder_key(node: &ShapeNode) -> Option<Option<PlaceholderKey>> {
    let Some(ph) = node.placeholder() else {
        return Some(None);
    };
    let kind = match ph.placeholder_type {
        Some(PlaceholderType::Title | PlaceholderType::CtrTitle) => 0,
        Some(PlaceholderType::SubTitle) => 1,
        None | Some(PlaceholderType::Body | PlaceholderType::Obj) => 2,
        Some(
            PlaceholderType::Dt
            | PlaceholderType::Ftr
            | PlaceholderType::SldNum
            | PlaceholderType::Hdr,
        ) => return None,
        Some(_) => return Some(None),
    };
    Some(Some((kind, ph.idx)))
}

pub(crate) fn next_serial() -> u64 {
    NEXT_SERIAL.with(|n| {
        let v = n.get().wrapping_add(1);
        n.set(v);
        v
    })
}

fn props_link(p: Option<&CharacterProperties>) -> bool {
    p.is_some_and(|p| p.hyperlink_click.is_some() || p.hyperlink_mouse_over.is_some())
}

fn holds_relationship(node: &ShapeNode) -> bool {
    if node.rel_id.is_some() || matches!(node.properties.fill, Some(Fill::Blip(_))) {
        return true;
    }
    if node
        .non_visual
        .as_ref()
        .is_some_and(|n| n.hyperlink_click.is_some() || n.hyperlink_hover.is_some())
    {
        return true;
    }
    let Some(body) = node.text_body.as_deref() else {
        return false;
    };
    body.paragraphs.iter().any(|p| {
        props_link(p.end_properties.as_deref())
            || p.properties
                .as_deref()
                .is_some_and(|pp| matches!(pp.bullet, Some(Bullet::Picture(_))))
            || p.items.iter().any(|item| match item {
                TextItem::Run(r) => props_link(r.properties.as_deref()),
                TextItem::Break(b) => props_link(b.properties.as_deref()),
                TextItem::Field(f) => props_link(f.properties.as_deref()),
                TextItem::Math(_) | TextItem::Retained(_) => true,
            })
    })
}

impl Viewer {
    pub fn copy_shapes(&mut self, index: usize, nodes: &[u32]) -> Result<Clip, BridgeError> {
        if nodes.is_empty() || nodes.len() > MAX_CLIP_SHAPES {
            return Err(BridgeError::BadArgument);
        }
        let ordinal = self.slide_ordinal(index)?;
        let mut shapes = Vec::with_capacity(nodes.len());
        let tree = self
            .deck
            .parts()
            .get(ordinal)
            .and_then(|p| p.shape_tree())
            .ok_or(BridgeError::BadArgument)?;
        let chain = crate::slides::style::Chain::of(self.deck.parts(), ordinal);
        let mut chosen: Vec<ShapeNode> = Vec::with_capacity(nodes.len());
        for child in &tree.children {
            if nodes.contains(&child.id.node) {
                chosen.push(self.folded_copy(child, &chain));
            }
        }
        if chosen.len() != nodes.len() {
            return Err(BridgeError::BadArgument);
        }
        for node in chosen {
            let picture = match node.kind {
                NodeKind::Shape | NodeKind::Connector => None,
                NodeKind::Picture => Some(self.picture_bytes(ordinal, &node)?),
                _ => return Err(BridgeError::CannotCopy),
            };
            shapes.push(ClipShape { node, picture });
        }
        Ok(Clip {
            serial: self.serial,
            part: ordinal,
            shapes,
        })
    }

    pub fn copy_slides(&mut self, indices: &[usize]) -> Result<SlideClip, BridgeError> {
        if indices.is_empty() || indices.len() > MAX_CLIP_SLIDES {
            return Err(BridgeError::BadArgument);
        }
        let mut slides = Vec::with_capacity(indices.len());
        for &index in indices {
            let ordinal = self.slide_ordinal(index)?;
            let parts = self.deck.parts();
            let part = parts.get(ordinal).ok_or(BridgeError::BadArgument)?.clone();
            let entry = parts
                .structure
                .entry(ordinal)
                .ok_or(BridgeError::BadArgument)?
                .clone();
            let layout_name = entry
                .layout
                .and_then(|l| parts.get(l))
                .and_then(|l| l.common.as_ref())
                .and_then(|c| c.name.clone());
            let chain = crate::slides::style::Chain::of(parts, ordinal);
            let mut ready = Vec::new();
            let mut skipped = 0usize;
            for child in part.shape_tree().map_or(&[][..], |t| &t.children[..]) {
                let Some(key) = placeholder_key(child) else {
                    continue;
                };
                let movable = matches!(
                    child.kind,
                    NodeKind::Shape | NodeKind::Connector | NodeKind::Picture
                );
                if !movable || holds_relationship(child) {
                    skipped += 1;
                    continue;
                }
                let key = key.map(|k| (k, child.text_body.as_deref().cloned()));
                ready.push((key, self.folded_copy(child, &chain)));
            }
            let mut shapes = Vec::with_capacity(ready.len());
            for (key, node) in ready {
                let picture = match node.kind {
                    NodeKind::Picture => match self.picture_bytes(ordinal, &node) {
                        Ok(p) => Some(p),
                        Err(_) => {
                            skipped += 1;
                            continue;
                        }
                    },
                    _ => None,
                };
                shapes.push((key, ClipShape { node, picture }));
            }
            slides.push(ClipSlide {
                ordinal,
                entry,
                part,
                layout_name,
                shapes,
                skipped,
            });
        }
        Ok(SlideClip {
            serial: self.serial,
            slides,
        })
    }

    pub fn paste_slides(&mut self, at: usize, clip: &SlideClip) -> Result<usize, BridgeError> {
        let count = self.deck.parts().structure.slides.len();
        if at > count || clip.slides.is_empty() {
            return Err(BridgeError::BadArgument);
        }
        let mut ordinal = self.next_ordinal()?;
        let mut list = Vec::with_capacity(clip.slides.len());
        for (k, slide) in clip.slides.iter().enumerate() {
            let place = at + k;
            let here = clip.serial == self.serial && self.deck.parts().get(slide.ordinal).is_some();
            if here {
                let mut part = slide.part.clone();
                let mut entry = slide.entry.clone();
                renumber_part(&mut part, ordinal);
                entry.id = ObjectId::part(ordinal);
                entry.part = format!("ppt/slides/misty-slides-new-{ordinal}.xml");
                entry.notes = None;
                self.deck.share_relationships(slide.ordinal, ordinal);
                list.push((place, entry, part, Origin::Copy(slide.ordinal)));
            } else {
                let layout = self.layout_for(slide.layout_name.as_deref(), at)?;
                let (entry, mut part) = self.layout_slide(layout, ordinal)?;
                self.fill_slide(&mut part, ordinal, slide)?;
                list.push((place, entry, part, Origin::Layout(layout)));
            }
            ordinal = ordinal.checked_add(1).ok_or(BridgeError::BadArgument)?;
        }
        self.add_slide_parts(list)?;
        Ok(at)
    }

    fn layout_for(&self, name: Option<&str>, at: usize) -> Result<u32, BridgeError> {
        let layouts = self.layouts();
        if let Some(name) = name
            && let Some((o, _)) = layouts.iter().find(|(_, n)| n.eq_ignore_ascii_case(name))
        {
            return Ok(*o);
        }
        at.checked_sub(1)
            .and_then(|i| self.layout_of(i))
            .or_else(|| self.layout_of(at))
            .or_else(|| layouts.first().map(|(o, _)| *o))
            .ok_or(BridgeError::BadArgument)
    }

    fn fill_slide(
        &mut self,
        part: &mut SlidePart,
        ordinal: u32,
        slide: &ClipSlide,
    ) -> Result<(), BridgeError> {
        let (mut top_spid, mut top_node) = highest(part);
        let tree = part.shape_tree_mut().ok_or(BridgeError::BadArgument)?;
        let mut used = BTreeSet::new();
        for (key, shape) in &slide.shapes {
            if let Some((key, body)) = key {
                let matches = |c: &ShapeNode, exact: bool| {
                    placeholder_key(c)
                        .flatten()
                        .is_some_and(|k| k.0 == key.0 && (!exact || k.1 == key.1))
                };
                let found = (0..tree.children.len())
                    .find(|i| {
                        !used.contains(i) && tree.children.get(*i).is_some_and(|c| matches(c, true))
                    })
                    .or_else(|| {
                        (0..tree.children.len()).find(|i| {
                            !used.contains(i)
                                && tree.children.get(*i).is_some_and(|c| matches(c, false))
                        })
                    });
                if let Some(i) = found
                    && let Some(target) = tree.children.get_mut(i)
                {
                    used.insert(i);
                    if let (Some(from), Some(to)) = (body, target.text_body.as_mut()) {
                        to.paragraphs.clone_from(&from.paragraphs);
                    }
                    continue;
                }
            }
            let mut node = shape.node.clone();
            top_spid = top_spid.checked_add(1).ok_or(BridgeError::BadArgument)?;
            top_node = top_node.checked_add(1).ok_or(BridgeError::BadArgument)?;
            node.id = ObjectId {
                part: ordinal,
                node: top_node,
            };
            node.children.clear();
            let nv = node.non_visual.get_or_insert_with(Default::default);
            nv.spid = Some(top_spid);
            nv.creation_id = None;
            node.start_connection = None;
            node.end_connection = None;
            if let Some(picture) = &shape.picture {
                let (rel, key) = self.mint_media();
                let blip = node
                    .properties
                    .picture
                    .as_mut()
                    .and_then(|p| p.blip.as_mut())
                    .ok_or(BridgeError::CannotCopy)?;
                blip.embed = Some(rel.clone());
                blip.link = None;
                self.deck
                    .add_media(ordinal, &rel, &key, picture.bytes.clone());
                self.new_media.insert(rel, picture.clone());
            }
            tree.children.push(node);
        }
        Ok(())
    }

    fn folded_copy(&self, child: &ShapeNode, chain: &crate::slides::style::Chain<'_>) -> ShapeNode {
        let mut copy = child.clone();
        if copy.placeholder().is_some() {
            if let Some(t) = chain.transform(child) {
                let mut own = copy.transform.unwrap_or_default();
                own.offset = Some(t.value.offset);
                own.extent = Some(t.value.extent);
                copy.transform = Some(own);
            }
            self.fold_inherited(child, chain, &mut copy);
            if let Some(app) = copy.app.as_mut() {
                app.placeholder = None;
            }
        }
        copy
    }

    fn fold_inherited(
        &self,
        original: &ShapeNode,
        chain: &crate::slides::style::Chain<'_>,
        copy: &mut ShapeNode,
    ) {
        if let (Some(text), Some(target)) =
            (self.deck.text_chain(original.id), copy.text_body.as_mut())
        {
            let own = original.text_body.as_deref();
            let style = text.folded_list_style();
            let body = text.folded_body(own.and_then(|b| b.properties.as_ref()));
            if style != Default::default() || target.list_style.is_some() {
                target.list_style = Some(style);
            }
            target.properties = Some(body);
        }
        let inherited = chain.inherited(original);
        for from in [inherited.layout, inherited.master].into_iter().flatten() {
            let (to, p) = (&mut copy.properties, &from.properties);
            if to.fill.is_none() && !matches!(p.fill, Some(Fill::Blip(_))) {
                to.fill.clone_from(&p.fill);
            }
            if to.line.is_none() {
                to.line.clone_from(&p.line);
            }
            if to.effects.is_none() {
                to.effects.clone_from(&p.effects);
            }
            if to.geometry.is_none() {
                to.geometry.clone_from(&p.geometry);
            }
            if copy.style.is_none() {
                copy.style.clone_from(&from.style);
            }
        }
    }

    fn picture_bytes(&mut self, ordinal: u32, node: &ShapeNode) -> Result<MediaBytes, BridgeError> {
        let rel = embed(node).ok_or(BridgeError::CannotCopy)?.to_owned();
        if let Some(m) = self.new_media.get(&rel) {
            return Ok(m.clone());
        }
        let name = self
            .deck
            .related_part(ordinal, &rel)
            .ok_or(BridgeError::CannotCopy)?;
        let bytes = self.deck.read_part(&name).ok_or(BridgeError::CannotCopy)?;
        if bytes.len() > MAX_PICTURE_BYTES {
            return Err(BridgeError::CannotCopy);
        }
        let (extension, content_type) = sniff(&bytes).ok_or(BridgeError::CannotCopy)?;
        Ok(MediaBytes {
            bytes,
            extension: extension.to_owned(),
            content_type: content_type.to_owned(),
        })
    }

    pub fn paste_shapes(&mut self, index: usize, clip: &Clip) -> Result<Vec<u32>, BridgeError> {
        let ordinal = self.slide_ordinal(index)?;
        let same_slide = clip.serial == self.serial && clip.part == ordinal;
        let offset = if same_slide { PASTE_OFFSET } else { 0 };
        if !same_slide && clip.shapes.iter().any(|s| holds_relationship(&s.node)) {
            return Err(BridgeError::CannotCopy);
        }
        self.insert_copies(ordinal, index, clip, offset)
    }

    pub fn duplicate_shapes(
        &mut self,
        index: usize,
        nodes: &[u32],
    ) -> Result<Vec<u32>, BridgeError> {
        let clip = self.copy_shapes(index, nodes)?;
        self.paste_shapes(index, &clip)
    }

    fn insert_copies(
        &mut self,
        ordinal: u32,
        index: usize,
        clip: &Clip,
        offset: i64,
    ) -> Result<Vec<u32>, BridgeError> {
        let part = self
            .deck
            .parts()
            .get(ordinal)
            .ok_or(BridgeError::BadArgument)?;
        let root = part.shape_tree().ok_or(BridgeError::BadArgument)?;
        let parent = root.id;
        let first = root.children.len();
        let (mut top_spid, mut top_node) = highest(part);
        let mut ops = Vec::with_capacity(clip.shapes.len());
        let mut out = Vec::with_capacity(clip.shapes.len());
        let mut media = Vec::new();
        for (at, shape) in (first..).zip(&clip.shapes) {
            let mut node = shape.node.clone();
            top_spid = top_spid.checked_add(1).ok_or(BridgeError::BadArgument)?;
            top_node = top_node.checked_add(1).ok_or(BridgeError::BadArgument)?;
            node.id = ObjectId {
                part: ordinal,
                node: top_node,
            };
            node.children.clear();
            let nv = node.non_visual.get_or_insert_with(Default::default);
            nv.spid = Some(top_spid);
            nv.creation_id = None;
            node.start_connection = None;
            node.end_connection = None;
            if let Some(t) = node.transform.as_mut()
                && let Some(off) = t.offset.as_mut()
            {
                off.x.0 = off.x.0.saturating_add(offset);
                off.y.0 = off.y.0.saturating_add(offset);
            }
            if let Some(picture) = &shape.picture {
                let (rel, _) = self.mint_media();
                let blip = node
                    .properties
                    .picture
                    .as_mut()
                    .and_then(|p| p.blip.as_mut())
                    .ok_or(BridgeError::CannotCopy)?;
                blip.embed = Some(rel.clone());
                blip.link = None;
                media.push((rel, picture.clone()));
            }
            ops.push(Operation::InsertNode {
                parent,
                index: at,
                node: Box::new(node),
            });
            out.push(top_node);
        }
        for (rel, picture) in media {
            let key = format!("misty-slides-new-media/{rel}");
            self.deck
                .add_media(ordinal, &rel, &key, picture.bytes.clone());
            self.new_media.insert(rel, picture);
        }
        self.typing = None;
        self.history
            .apply(self.deck.parts_mut(), Operation::Batch(ops))?;
        self.reports.remove(&index);
        Ok(out)
    }

    pub fn set_transforms(&mut self, index: usize, boxes: &[[i64; 6]]) -> Result<(), BridgeError> {
        if boxes.is_empty() || boxes.len() > MAX_CLIP_SHAPES {
            return Err(BridgeError::BadArgument);
        }
        let mut ops = Vec::with_capacity(boxes.len());
        for &[node, x, y, cx, cy, rotation] in boxes {
            let node = u32::try_from(node).map_err(|_| BridgeError::BadArgument)?;
            let rotation = i32::try_from(rotation).map_err(|_| BridgeError::BadArgument)?;
            ops.push(self.transform_op(index, node, (x, y, cx, cy), rotation)?);
        }
        self.typing = None;
        self.history
            .apply(self.deck.parts_mut(), Operation::Batch(ops))?;
        self.reports.remove(&index);
        Ok(())
    }

    pub fn delete_shapes(&mut self, index: usize, nodes: &[u32]) -> Result<(), BridgeError> {
        if nodes.is_empty() || nodes.len() > MAX_CLIP_SHAPES {
            return Err(BridgeError::BadArgument);
        }
        let ordinal = self.slide_ordinal(index)?;
        for &node in nodes {
            self.check_removable(ordinal, node)?;
        }
        let ops = nodes
            .iter()
            .map(|&node| Operation::DeleteNode {
                node: ObjectId {
                    part: ordinal,
                    node,
                },
            })
            .collect();
        self.history
            .apply(self.deck.parts_mut(), Operation::Batch(ops))?;
        self.reports.remove(&index);
        Ok(())
    }
}

pub(crate) fn keep(clip: Clip) {
    CLIPBOARD.with(|c| *c.borrow_mut() = Some(clip));
}

pub(crate) fn kept() -> Option<Clip> {
    CLIPBOARD.with(|c| c.borrow().clone())
}
