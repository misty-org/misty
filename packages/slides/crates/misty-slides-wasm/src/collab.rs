//! The browser's side of co-editing (`COL-04`, `VS-09`): the deck as a [`Replica`], and
//! the shared session over it.
//!
//! The page drives `collab_begin`, `collab_flush`, `collab_receive`,
//! `collab_acknowledge` and the rest. While a session is on, the undo history refuses an edit
//! the wire cannot carry ([`shareable`]) and journals every edit it applies, typed
//! text as the runs it became; the journal is turned into wire operations and recorded
//! in the [`ClientSession`] before anything is flushed or received, so local edits are
//! always rebased in order. Each arrival is folded into the undo history too
//! ([`rebase_history`]), so undo takes back this participant's own step where it now is.
//!
//! The wire's XML ([`Codec`]) is written by the writer, as a save writes a new shape:
//! an empty element patched to the model and read back. An arriving node or run is
//! read through the hardened reader, as a file's would be, and a picture's bytes are
//! sniffed and bounded before they become media. A shape or picture this participant
//! inserts takes its node, `cNvPr/@id` and relationship id from a range of its own, so
//! two participants never mint the same one.

use std::collections::BTreeMap;

use misty_slides_export::slide::patch_slide_part;
use misty_slides_export::writer::MediaBytes;
use misty_slides_import::properties::ImportLimits;
use misty_slides_import::slide::SlideLimits;
use misty_slides_model::shape::{NodeKind, ObjectId, ShapeNode};
use misty_slides_model::text::{CharacterProperties, Paragraph, TextBody, TextItem, TextRun};
use misty_slides_ooxml::{OoxmlLimits, Relationship, TargetMode, XmlTree};
use misty_slides_transaction::apply;
use misty_slides_transaction::collab::wire::{
    Codec, Id, MAX_WIRE_MEDIA, MAX_WIRE_MEDIA_TEXT, SlideEngine, WireError, WireMedia, WireOp,
    shareable,
};
use misty_slides_transaction::collab::{
    ClientId, ClientMessage, ClientSession, Engine, Presence, Replica, rebase_history,
};

use crate::build::{NAMESPACES, NEW_REL, TREE_HEAD, embed, read_slide, sniff};
use crate::{BridgeError, Viewer};

/// The most participants whose id ranges fit: each takes 2^20 node numbers and
/// `cNvPr/@id`s, under `u32`'s bound.
pub const MAX_PARTICIPANT: u64 = 4095;

/// A shared session's state in the bridge.
#[derive(Debug)]
pub(crate) struct Shared {
    session: ClientSession<SlideEngine>,
    /// The XML of each node this participant inserted from a template, which its
    /// insert carries as built.
    xml: BTreeMap<ObjectId, String>,
    /// The next id this participant mints, in its own range.
    minted: u32,
    /// What the last arrival did, for mapping a caret through it.
    arrived: Vec<WireOp>,
}

impl Shared {
    /// The next node number and `cNvPr/@id`, one value, from this participant's range.
    pub(crate) fn mint(&mut self) -> u32 {
        self.minted = self.minted.saturating_add(1);
        let base = u32::try_from(self.session.id().0).unwrap_or(0) << 20;
        base.saturating_add(self.minted)
    }

    /// Remember the XML a node was built from, so its insert can be sent.
    pub(crate) fn remember(&mut self, node: ObjectId, xml: String) {
        self.xml.insert(node, xml);
    }
}

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Bytes as standard base64, padded.
fn base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk.first().copied().unwrap_or(0),
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for (i, shift) in [18u32, 12, 6, 0].into_iter().enumerate() {
            if i <= chunk.len() {
                let index = usize::try_from((n >> shift) & 63).unwrap_or(0);
                out.push(char::from(BASE64.get(index).copied().unwrap_or(b'A')));
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Standard base64 back to bytes; `None` for anything else.
fn unbase64(text: &str) -> Option<Vec<u8>> {
    let bytes = text.as_bytes();
    if !bytes.len().is_multiple_of(4) {
        return None;
    }
    let value = |c: u8| BASE64.iter().position(|&b| b == c).map(|v| v as u32);
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    for (i, quad) in bytes.chunks(4).enumerate() {
        let last = i + 1 == bytes.len() / 4;
        let pad = quad.iter().rev().take_while(|&&c| c == b'=').count();
        if pad > 2 || (pad > 0 && !last) {
            return None;
        }
        let mut n = 0u32;
        for (j, &c) in quad.iter().enumerate() {
            let v = if j >= 4 - pad { 0 } else { value(c)? };
            n = (n << 6) | v;
        }
        let three = [(n >> 16) as u8, (n >> 8) as u8, n as u8];
        out.extend_from_slice(three.get(..3 - pad)?);
    }
    Some(out)
}

const WIRE_PART: &str = "ppt/slides/misty-slides-shared.xml";

/// Read one node from the XML element on the wire, as the reader reads a slide.
fn read_node(xml: &str, id: ObjectId) -> Option<ShapeNode> {
    let wrapped = format!(
        "<p:sld {NAMESPACES}><p:cSld><p:spTree>{TREE_HEAD}{xml}</p:spTree></p:cSld></p:sld>"
    );
    let part = read_slide(wrapped.as_bytes(), WIRE_PART, id.part).ok()?;
    let root = part.shape_tree()?;
    // Exactly one node, and a leaf: a group's children would need ids of their own.
    let [node] = root.children.as_slice() else {
        return None;
    };
    if !node.children.is_empty() {
        return None;
    }
    let mut node = node.clone();
    node.id = id;
    Some(node)
}

/// The element a node is written as: an empty one of its kind, patched to the model
/// by the writer and read back, as a save writes a new shape (ADR-013).
fn write_node(node: &ShapeNode) -> Option<String> {
    let spid = node.non_visual.as_ref().and_then(|n| n.spid).unwrap_or(2);
    let nv = |container: &str, own: &str| {
        format!("<p:{container}><p:cNvPr id=\"{spid}\" name=\"\"/>{own}<p:nvPr/></p:{container}>")
    };
    let body = if node.text_body.is_some() {
        "<p:txBody><a:bodyPr/><a:lstStyle/><a:p/></p:txBody>"
    } else {
        ""
    };
    let mut rels = Vec::new();
    let skeleton = match node.kind {
        NodeKind::Shape => format!(
            "<p:sp>{}<p:spPr/>{body}</p:sp>",
            nv("nvSpPr", "<p:cNvSpPr/>")
        ),
        NodeKind::Connector => format!(
            "<p:cxnSp>{}<p:spPr/></p:cxnSp>",
            nv("nvCxnSpPr", "<p:cNvCxnSpPr/>")
        ),
        NodeKind::Picture => {
            let rel = embed(node)?;
            rels.push(Relationship {
                id: rel.to_owned(),
                rel_type:
                    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image"
                        .to_owned(),
                target: "../media/shared".to_owned(),
                mode: TargetMode::Internal,
            });
            format!(
                "<p:pic>{}<p:blipFill><a:blip r:embed=\"{rel}\"/></p:blipFill><p:spPr/></p:pic>",
                nv("nvPicPr", "<p:cNvPicPr/>")
            )
        }
        _ => return None,
    };
    let xml = format!(
        "<p:sld {NAMESPACES}><p:cSld><p:spTree>{TREE_HEAD}{skeleton}</p:spTree></p:cSld></p:sld>"
    );
    let limits = OoxmlLimits::default();
    let mut tree = XmlTree::parse(xml.as_bytes(), WIRE_PART, &limits).ok()?;
    let mut after = read_slide(xml.as_bytes(), WIRE_PART, node.id.part).ok()?;
    let slot = after.shape_tree_mut()?.children.first_mut()?;
    let mut wanted = node.clone();
    wanted.id = slot.id;
    wanted.children.clear();
    // The skeleton's own non-visual elements, which the schema requires, where the
    // model has none (a run's carrier shape).
    if wanted.non_visual.is_none() {
        wanted.non_visual.clone_from(&slot.non_visual);
    }
    if wanted.app.is_none() {
        wanted.app.clone_from(&slot.app);
    }
    if let (Some(body), Some(skeleton)) =
        (wanted.text_body.as_deref_mut(), slot.text_body.as_deref())
        && body.properties.is_none()
    {
        body.properties.clone_from(&skeleton.properties);
    }
    *slot = wanted;
    patch_slide_part(
        &mut tree,
        WIRE_PART,
        false,
        &rels,
        &after,
        &SlideLimits::default(),
        &ImportLimits::default(),
        &limits,
    )
    .ok()?;
    let out = String::from_utf8(tree.to_bytes()).ok()?;
    let head = "<p:grpSpPr/>";
    let start = out.find(head)?.saturating_add(head.len());
    let end = out.rfind("</p:spTree>")?;
    out.get(start..end).map(str::to_owned)
}

/// Run properties as an `a:rPr` element: a shape holding one run with them, written,
/// and its `rPr` cut out.
fn write_run(properties: &CharacterProperties) -> Option<String> {
    let mut node = ShapeNode::new(ObjectId { part: 0, node: 2 }, NodeKind::Shape);
    node.text_body = Some(Box::new(TextBody {
        paragraphs: vec![Paragraph {
            items: vec![TextItem::Run(TextRun {
                properties: Some(Box::new(properties.clone())),
                text: Some("x".to_owned()),
            })],
            ..Default::default()
        }],
        ..Default::default()
    }));
    let xml = write_node(&node)?;
    let start = xml.find("<a:rPr")?;
    let end = xml.get(start..)?.find("<a:t>")?.saturating_add(start);
    xml.get(start..end).map(str::to_owned)
}

/// Run properties read from an `a:rPr` element, through the reader.
fn read_run(xml: &str) -> Option<CharacterProperties> {
    if !xml.starts_with("<a:rPr") {
        return None;
    }
    let element = format!(
        "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr/>\
         <p:txBody><a:bodyPr/><a:p><a:r>{xml}<a:t>x</a:t></a:r></a:p></p:txBody></p:sp>"
    );
    let node = read_node(&element, ObjectId { part: 0, node: 2 })?;
    let body = node.text_body.as_deref()?;
    let [paragraph] = body.paragraphs.as_slice() else {
        return None;
    };
    match paragraph.items.as_slice() {
        [TextItem::Run(run)] => Some(run.properties.as_deref().cloned().unwrap_or_default()),
        _ => None,
    }
}

/// The bridge's codec: the writer and the reader, the XML a node was inserted from,
/// and the pictures added this session.
struct Wire<'a> {
    xml: &'a BTreeMap<ObjectId, String>,
    media: &'a BTreeMap<String, MediaBytes>,
}

impl Codec for Wire<'_> {
    fn node_xml(&self, node: &ShapeNode) -> Option<String> {
        match self.xml.get(&node.id) {
            Some(xml) => Some(xml.clone()),
            None => write_node(node),
        }
    }

    fn node_media(&self, node: &ShapeNode) -> Option<WireMedia> {
        let rel = embed(node)?;
        let media = self.media.get(rel)?;
        Some(WireMedia {
            rel: rel.to_owned(),
            data: base64(&media.bytes),
        })
    }

    fn run_xml(&self, properties: &CharacterProperties) -> Option<String> {
        write_run(properties)
    }

    fn read_node(&self, xml: &str, id: ObjectId) -> Option<ShapeNode> {
        read_node(xml, id)
    }

    fn read_run(&self, xml: &str) -> Option<CharacterProperties> {
        read_run(xml)
    }
}

/// The deck as a replica of the shared document, with the pictures it was given.
struct Arrival<'a> {
    deck: &'a mut misty_slides_render::Deck,
    media: &'a mut BTreeMap<String, MediaBytes>,
}

impl Arrival<'_> {
    /// Add the pictures an arriving insert carries, as new media of its part. Only a
    /// relationship id of the shape this build mints is taken, and only PNG or JPEG
    /// within the wire's bound.
    fn take_media(&mut self, op: &WireOp) -> Result<(), BridgeError> {
        match op {
            WireOp::InsertNode {
                parent,
                media: Some(m),
                ..
            } => {
                if m.data.len() > MAX_WIRE_MEDIA_TEXT
                    || !m.rel.starts_with(NEW_REL)
                    || m.rel.len() > 64
                    || !m.rel.bytes().all(|b| b.is_ascii_alphanumeric())
                {
                    return Err(BridgeError::Collab(WireError::BadValue.code()));
                }
                let bytes =
                    unbase64(&m.data).ok_or(BridgeError::Collab(WireError::BadValue.code()))?;
                let (extension, content_type) =
                    sniff(&bytes).ok_or(BridgeError::Collab(WireError::BadValue.code()))?;
                let key = format!("misty-slides-new-media/{}", m.rel);
                self.deck
                    .add_media(parent.part, &m.rel, &key, bytes.clone());
                self.media.insert(
                    m.rel.clone(),
                    MediaBytes {
                        bytes,
                        extension: extension.to_owned(),
                        content_type: content_type.to_owned(),
                    },
                );
                Ok(())
            }
            WireOp::Batch { ops } => ops.iter().try_for_each(|o| self.take_media(o)),
            _ => Ok(()),
        }
    }
}

impl Replica<SlideEngine> for Arrival<'_> {
    type Error = BridgeError;

    fn apply_remote(&mut self, op: &WireOp) -> Result<(), BridgeError> {
        let (xml, media) = (BTreeMap::new(), BTreeMap::new());
        let codec = Wire {
            xml: &xml,
            media: &media,
        };
        let model = op
            .operation(&codec)
            .map_err(|e| BridgeError::Collab(e.code()))?;
        self.take_media(op)?;
        apply(self.deck.parts_mut(), model)?;
        Ok(())
    }

    fn write_snapshot(&self) -> Result<Vec<u8>, BridgeError> {
        Err(BridgeError::Collab(WireError::NotShared.code()))
    }

    fn read_snapshot(&mut self, _bytes: &[u8]) -> Result<(), BridgeError> {
        Err(BridgeError::Collab(WireError::NotShared.code()))
    }
}

impl Viewer {
    /// Start a shared session as participant `client` at `revision`, on the deck as it
    /// stands, which must be the room's (opened from its seed, with its log replayed).
    pub fn collab_begin(&mut self, client: u64, revision: u64) -> Result<(), BridgeError> {
        if client == 0 || client > MAX_PARTICIPANT {
            return Err(BridgeError::Collab("SLIDES-COL-0004"));
        }
        self.typing = None;
        self.history = misty_slides_transaction::History::with_depth(Some(crate::UNDO_DEPTH));
        self.history.share(Some(shareable));
        self.shared = Some(Shared {
            session: ClientSession::new(ClientId(client), revision),
            xml: BTreeMap::new(),
            minted: 0,
            arrived: Vec::new(),
        });
        Ok(())
    }

    /// End the shared session; editing goes on alone.
    pub fn collab_end(&mut self) {
        self.history.share(None);
        self.shared = None;
    }

    /// Whether a shared session is on.
    pub fn is_shared(&self) -> bool {
        self.shared.is_some()
    }

    /// A relationship id and media key for a picture added now: in a shared session
    /// from this participant's own range, so two participants' pictures never share
    /// one.
    pub(crate) fn mint_media(&mut self) -> (String, String) {
        self.minted = self.minted.saturating_add(1);
        let tag = match self.shared.as_ref() {
            Some(s) => format!("{}x{}", s.session.id().0, self.minted),
            None => self.minted.to_string(),
        };
        (
            format!("{NEW_REL}{tag}"),
            format!("misty-slides-new-media/{NEW_REL}{tag}"),
        )
    }

    /// Refuse, in a shared session, a picture larger than the wire carries.
    pub(crate) fn shared_media_fits(&self, bytes: usize) -> Result<(), BridgeError> {
        if self.is_shared() && bytes > MAX_WIRE_MEDIA {
            return Err(BridgeError::Edit(
                misty_slides_transaction::TxnError::NotShared,
            ));
        }
        Ok(())
    }

    /// Turn what the history applied since last time into wire operations, recorded to
    /// send. An edit with no wire form was refused before it was applied, so this
    /// fails only where the writer could not write a node or a run.
    fn collab_drain(&mut self) -> Result<(), BridgeError> {
        let journal = self.history.take_journal();
        let Some(shared) = self.shared.as_mut() else {
            return Ok(());
        };
        let codec = Wire {
            xml: &shared.xml,
            media: &self.new_media,
        };
        let mut wires = Vec::with_capacity(journal.len());
        for (op, inverse) in journal {
            wires.push(
                WireOp::of(&op, &inverse, &codec).map_err(|e| BridgeError::Collab(e.code()))?,
            );
        }
        for wire in wires {
            shared.session.record(wire);
        }
        Ok(())
    }

    /// The next submission to send, as the JSON message, if there is one.
    pub fn collab_flush(&mut self) -> Result<Option<String>, BridgeError> {
        self.collab_drain()?;
        let Some(shared) = self.shared.as_mut() else {
            return Ok(None);
        };
        Ok(shared.session.flush().map(|s| {
            serde_json::to_string(&ClientMessage::<SlideEngine>::Submit(s)).unwrap_or_default()
        }))
    }

    /// The server committed this participant's chunks through `through`.
    pub fn collab_acknowledge(&mut self, through: u64, revision: u64) {
        if let Some(shared) = self.shared.as_mut() {
            shared.session.acknowledge(through, revision);
        }
    }

    /// Whether any own edit is not yet acknowledged.
    pub fn collab_unacknowledged(&mut self) -> bool {
        let _ = self.collab_drain();
        self.shared
            .as_ref()
            .is_some_and(|s| s.session.has_unacknowledged())
    }

    /// Apply another participant's operations (a JSON array), as the server ordered
    /// them, at `revision`, and fold each into this participant's undo steps. Returns
    /// the slides they touched, by index, or `-2` when a slide could not be named.
    pub fn collab_receive(&mut self, ops: &str, revision: u64) -> Result<Vec<i32>, BridgeError> {
        self.collab_drain()?;
        let ops: Vec<WireOp> =
            serde_json::from_str(ops).map_err(|_| BridgeError::Collab("SLIDES-COL-0004"))?;
        let mut shared = self
            .shared
            .take()
            .ok_or(BridgeError::Collab("SLIDES-COL-0002"))?;
        shared.arrived.clear();
        let mut result = Ok(());
        for op in &ops {
            let mut arrival = Arrival {
                deck: &mut self.deck,
                media: &mut self.new_media,
            };
            match shared.session.receive(&mut arrival, op, revision) {
                Ok(applied) => {
                    rebase_history(&mut self.history, self.deck.parts(), &applied);
                    shared.arrived.push(applied);
                }
                Err(e) => {
                    result = Err(BridgeError::Collab(e.code()));
                    break;
                }
            }
        }
        let touched = self.touched(&shared.arrived);
        self.shared = Some(shared);
        self.reports.clear();
        self.typing = None;
        result.map(|()| touched)
    }

    /// Replay a room's log on a deck just opened from its seed, before the session.
    pub fn collab_replay(&mut self, ops: &str) -> Result<(), BridgeError> {
        let ops: Vec<WireOp> =
            serde_json::from_str(ops).map_err(|_| BridgeError::Collab("SLIDES-COL-0004"))?;
        for op in &ops {
            if !SlideEngine::is_noop(op) {
                Arrival {
                    deck: &mut self.deck,
                    media: &mut self.new_media,
                }
                .apply_remote(op)
                .map_err(|_| BridgeError::Collab("SLIDES-COL-0002"))?;
            }
        }
        self.reports.clear();
        Ok(())
    }

    /// The slide indexes a list of operations touched.
    fn touched(&self, ops: &[WireOp]) -> Vec<i32> {
        fn parts(op: &WireOp, out: &mut Vec<u32>) {
            match op {
                WireOp::SetTransform {
                    node: Id { part, .. },
                    ..
                }
                | WireOp::InsertNode {
                    parent: Id { part, .. },
                    ..
                }
                | WireOp::DeleteNode {
                    node: Id { part, .. },
                    ..
                }
                | WireOp::InsertText {
                    object: Id { part, .. },
                    ..
                }
                | WireOp::DeleteRange {
                    object: Id { part, .. },
                    ..
                }
                | WireOp::FormatRange {
                    object: Id { part, .. },
                    ..
                } => out.push(*part),
                WireOp::Batch { ops } => ops.iter().for_each(|o| parts(o, out)),
                _ => {}
            }
        }
        let mut ordinals = Vec::new();
        ops.iter().for_each(|o| parts(o, &mut ordinals));
        let slides = &self.deck.parts().structure.slides;
        let mut out: Vec<i32> = ordinals
            .into_iter()
            .map(|o| {
                slides
                    .iter()
                    .position(|&s| s == o)
                    .and_then(|i| i32::try_from(i).ok())
                    .unwrap_or(-2)
            })
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// Where a caret at `offset` in a shape's text moves to after the last arrival.
    pub fn collab_map_offset(&self, part: u32, node: u32, offset: usize) -> usize {
        let Some(shared) = self.shared.as_ref() else {
            return offset;
        };
        shared
            .arrived
            .iter()
            .fold(offset, |at, op| op.map_offset(Id { part, node }, at))
    }

    /// This participant's presence as the JSON message to send.
    pub fn collab_presence(presence: Presence) -> String {
        serde_json::to_string(&ClientMessage::<SlideEngine>::Presence(presence)).unwrap_or_default()
    }

    /// The node number and `cNvPr/@id` for a shape inserted now: this participant's
    /// own range in a shared session; `None` alone.
    pub(crate) fn shared_mint(&mut self) -> Option<u32> {
        self.shared.as_mut().map(Shared::mint)
    }

    /// Keep the XML of a node inserted in a shared session, so it can be sent.
    pub(crate) fn shared_remember(&mut self, node: ObjectId, xml: &str) {
        if let Some(shared) = self.shared.as_mut() {
            shared.remember(node, xml.to_owned());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deck() -> Viewer {
        Viewer::blank().unwrap()
    }

    #[test]
    fn an_edit_a_shared_session_cannot_send_is_refused_and_changes_nothing() {
        let mut a = deck();
        a.collab_begin(1, 0).unwrap();
        let before = a.save().unwrap();
        // Hiding a slide has no wire form yet: refused before it changes anything.
        assert!(a.set_hidden(0, true).is_err());
        assert_eq!(a.save().unwrap(), before);
        assert!(a.collab_flush().unwrap().is_none(), "nothing was journaled");
    }

    #[test]
    fn run_properties_cross_as_xml_and_come_back_the_same() {
        let props = CharacterProperties {
            size: Some(4000),
            bold: Some(true),
            latin: Some(Box::new(misty_slides_model::presentation::TextFont {
                typeface: "Georgia".to_owned(),
                panose: None,
                pitch_family: None,
                charset: None,
            })),
            ..Default::default()
        };
        let xml = write_run(&props).unwrap();
        assert!(xml.starts_with("<a:rPr"), "{xml}");
        assert_eq!(read_run(&xml).unwrap(), props);
        assert!(read_run("<a:rPr><!DOCTYPE x></a:rPr>").is_none());
        assert_eq!(unbase64(&base64(b"hello!?")).unwrap(), b"hello!?");
        assert!(unbase64("a=bc").is_none());
    }

    #[test]
    fn a_node_on_the_wire_must_be_one_leaf_shape() {
        let id = ObjectId { part: 2, node: 9 };
        assert!(read_node("<p:sp><p:nvSpPr><p:cNvPr id=\"9\" name=\"x\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr/></p:sp>", id).is_some());
        assert!(read_node("<!DOCTYPE x [<!ENTITY a \"b\">]><p:sp/>", id).is_none());
        assert!(read_node("", id).is_none());
    }
}
