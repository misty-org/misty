use std::collections::HashMap;
use std::collections::VecDeque;

use crate::docs::layout::flow::append_node_plain_text;
use crate::docs::model::NodeId;
use crate::docs::model::v1::{
    BlockNode, Document, HeaderFooterKind, InlineNode, ReviewProjection, Revision, TableCell,
    TableRow,
};
use serde::Serialize;

use crate::docs::diff::hash::{ContentHasher, hash_str};
use crate::docs::diff::record::{PathSegment, SideSummary, Story};

const DIFF_REVIEW_PROJECTION: ReviewProjection = ReviewProjection::FinalWithMarkup;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockKey {
    Paragraph,
    Table,
    Row,
    Cell,
    Sdt,
    AltChunk,
}

impl BlockKey {
    const fn tag(self) -> u8 {
        match self {
            Self::Paragraph => 1,
            Self::Table => 2,
            Self::Row => 3,
            Self::Cell => 4,
            Self::Sdt => 5,
            Self::AltChunk => 6,
        }
    }

    pub(crate) const fn segment(self, index: u32) -> PathSegment {
        match self {
            Self::Row => PathSegment::Row { index },
            Self::Cell => PathSegment::Cell { index },
            _ => PathSegment::Block { index },
        }
    }
}

pub const NO_PARENT: u32 = u32::MAX;

#[derive(Clone, Copy, Debug)]
pub struct ProjectedBlock {
    pub node: NodeId,
    pub kind: BlockKey,
    pub story: u32,
    pub parent: u32,
    pub sibling_index: u32,
    pub first_child: u32,
    pub child_count: u32,
    pub text_hash: u128,
    pub format_hash: u128,
    pub object_hash: u128,
    pub review_hash: u128,
    pub own_key: u128,
    pub subtree_hash: u128,
}

#[derive(Clone, Debug)]
pub struct StorySlot {
    pub story: Story,
    pub key: StoryKey,
    pub first_root: u32,
    pub root_count: u32,
    pub content_hash: u128,
}

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum StoryKey {
    Body,
    Header(u32, u8),
    Footer(u32, u8),
    Footnote(u32),
    Endnote(u32),
    Comment(String),
}

#[derive(Clone, Debug, Default)]
pub struct Projection {
    pub blocks: Vec<ProjectedBlock>,
    pub stories: Vec<StorySlot>,
    pub summary: SideSummary,
}

impl Projection {
    #[must_use]
    pub fn path(&self, index: u32) -> Vec<PathSegment> {
        let mut segments = Vec::new();
        let mut cursor = index;
        while let Some(block) = self.blocks.get(cursor as usize) {
            segments.push(block.kind.segment(block.sibling_index));
            if block.parent == NO_PARENT {
                break;
            }
            cursor = block.parent;
        }
        segments.reverse();
        segments
    }

    #[must_use]
    pub fn order_key(&self, index: u32) -> (u32, Vec<u32>) {
        let mut indices = Vec::new();
        let mut cursor = index;
        let mut story = 0;
        while let Some(block) = self.blocks.get(cursor as usize) {
            indices.push(block.sibling_index);
            story = block.story;
            if block.parent == NO_PARENT {
                break;
            }
            cursor = block.parent;
        }
        indices.reverse();
        (story, indices)
    }

    #[must_use]
    pub fn children(&self, index: u32) -> std::ops::Range<u32> {
        self.blocks.get(index as usize).map_or(0..0, |block| {
            block.first_child..block.first_child.saturating_add(block.child_count)
        })
    }
}

#[derive(Debug, Default)]
pub struct ValueHashes {
    by_address: HashMap<usize, u128>,
    pub serialized: u64,
}

impl ValueHashes {
    pub fn hash_shared<T: Serialize>(&mut self, value: &T) -> u128 {
        let address = std::ptr::from_ref(value) as usize;
        if let Some(found) = self.by_address.get(&address) {
            return *found;
        }
        let hash = self.hash_value(value);
        self.by_address.insert(address, hash);
        hash
    }

    pub fn hash_value<T: Serialize>(&mut self, value: &T) -> u128 {
        self.serialized += 1;
        match serde_json::to_string(value) {
            Ok(json) => hash_str(&json),
            Err(_) => hash_str("\u{0}unserializable"),
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Pending {
    story: u32,
    parent: u32,
}

#[derive(Debug, Default)]
pub struct Projector {
    queue: VecDeque<Pending>,
    out: Projection,
    values: ValueHashes,
    started: bool,
    folded: bool,
    pub visited: u64,
}

impl Projector {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn step(&mut self, document: &Document, budget: usize) -> bool {
        if !self.started {
            self.enumerate_stories(document);
            self.started = true;
        }
        let mut spent = 0usize;
        while spent < budget {
            let Some(pending) = self.queue.pop_front() else {
                break;
            };
            spent += self.project_list(document, pending);
        }
        if !self.queue.is_empty() {
            return false;
        }
        if !self.folded {
            self.fold_subtrees();
            self.folded = true;
        }
        true
    }

    #[must_use]
    pub fn finish(self) -> (Projection, ValueHashes, u64) {
        (self.out, self.values, self.visited)
    }

    fn enumerate_stories(&mut self, document: &Document) {
        self.push_story(Story::Body, StoryKey::Body);
        let definitions = document.definitions();
        for (section_index, section) in definitions.sections.iter().enumerate() {
            let section_index = u32::try_from(section_index).unwrap_or(u32::MAX);
            for reference in &section.headers {
                if definitions.headers.contains_key(&reference.reference) {
                    self.push_story(
                        Story::Header {
                            section: section_index,
                            page: kind_name(reference.kind).to_owned(),
                        },
                        StoryKey::Header(section_index, kind_tag(reference.kind)),
                    );
                }
            }
            for reference in &section.footers {
                if definitions.footers.contains_key(&reference.reference) {
                    self.push_story(
                        Story::Footer {
                            section: section_index,
                            page: kind_name(reference.kind).to_owned(),
                        },
                        StoryKey::Footer(section_index, kind_tag(reference.kind)),
                    );
                }
            }
        }
        for (index, _) in definitions.footnotes.iter().enumerate() {
            let index = u32::try_from(index).unwrap_or(u32::MAX);
            self.push_story(Story::Footnote { index }, StoryKey::Footnote(index));
        }
        for (index, _) in definitions.endnotes.iter().enumerate() {
            let index = u32::try_from(index).unwrap_or(u32::MAX);
            self.push_story(Story::Endnote { index }, StoryKey::Endnote(index));
        }
        for (index, (_, comment)) in definitions.comments.iter().enumerate() {
            let key = comment
                .durable_id
                .as_ref()
                .or(comment.para_id.as_ref())
                .cloned()
                .unwrap_or_else(|| format!("#{index}"));
            self.push_story(Story::Comment { id: key.clone() }, StoryKey::Comment(key));
        }
    }

    fn push_story(&mut self, story: Story, key: StoryKey) {
        let index = u32::try_from(self.out.stories.len()).unwrap_or(u32::MAX);
        self.out.stories.push(StorySlot {
            story,
            key,
            first_root: 0,
            root_count: 0,
            content_hash: 0,
        });
        self.queue.push_back(Pending {
            story: index,
            parent: NO_PARENT,
        });
    }

    fn project_list(&mut self, document: &Document, pending: Pending) -> usize {
        let first = u32::try_from(self.out.blocks.len()).unwrap_or(u32::MAX);
        let count = match self.locate(document, pending) {
            Some(List::Blocks(blocks)) => {
                let blocks: Vec<&BlockNode> = blocks.iter().collect();
                for (index, block) in blocks.iter().enumerate() {
                    let index = u32::try_from(index).unwrap_or(u32::MAX);
                    self.append_block(pending, index, block);
                }
                blocks.len()
            }
            Some(List::Rows(rows)) => {
                for (index, row) in rows.iter().enumerate() {
                    let index = u32::try_from(index).unwrap_or(u32::MAX);
                    self.append_row(pending, index, row);
                }
                rows.len()
            }
            Some(List::Cells(cells)) => {
                for (index, cell) in cells.iter().enumerate() {
                    let index = u32::try_from(index).unwrap_or(u32::MAX);
                    self.append_cell(pending, index, cell);
                }
                cells.len()
            }
            None => 0,
        };
        let count32 = u32::try_from(count).unwrap_or(u32::MAX);
        if pending.parent == NO_PARENT {
            if let Some(slot) = self.out.stories.get_mut(pending.story as usize) {
                slot.first_root = first;
                slot.root_count = count32;
            }
        } else if let Some(parent) = self.out.blocks.get_mut(pending.parent as usize) {
            parent.first_child = first;
            parent.child_count = count32;
        }
        for offset in 0..count32 {
            let index = first.saturating_add(offset);
            let has_children = self.out.blocks.get(index as usize).is_some_and(|block| {
                !matches!(block.kind, BlockKey::Paragraph | BlockKey::AltChunk)
            });
            if has_children {
                self.queue.push_back(Pending {
                    story: pending.story,
                    parent: index,
                });
            }
        }
        count
    }

    fn locate<'a>(&self, document: &'a Document, pending: Pending) -> Option<List<'a>> {
        if pending.parent == NO_PARENT {
            let slot = self.out.stories.get(pending.story as usize)?;
            return story_blocks(document, &slot.story).map(List::Blocks);
        }
        let path = self.model_path(pending.parent);
        let mut list = {
            let slot = self
                .out
                .stories
                .get(self.out.blocks.get(pending.parent as usize)?.story as usize)?;
            List::Blocks(story_blocks(document, &slot.story)?)
        };
        for step in path {
            list = descend(list, step)?;
        }
        Some(list)
    }

    fn model_path(&self, index: u32) -> Vec<u32> {
        let mut path = Vec::new();
        let mut cursor = index;
        while let Some(block) = self.out.blocks.get(cursor as usize) {
            path.push(block.sibling_index);
            if block.parent == NO_PARENT {
                break;
            }
            cursor = block.parent;
        }
        path.reverse();
        path
    }

    fn append_block(&mut self, pending: Pending, sibling_index: u32, block: &BlockNode) {
        self.visited += 1;
        let (node, kind, text_hash, format_hash, object_hash, review_hash) = match block {
            BlockNode::Paragraph(paragraph) => {
                let mut text = String::new();
                append_node_plain_text(&paragraph.inlines, DIFF_REVIEW_PROJECTION, &mut text);
                let properties = self.values.hash_shared(&*paragraph.properties);
                let (format, object, review) = self.hash_inlines(&paragraph.inlines);
                let mut formatting = ContentHasher::new();
                formatting.write_u128(properties);
                formatting.write_u128(format);
                (
                    paragraph.id,
                    BlockKey::Paragraph,
                    hash_str(&text),
                    formatting.finish(),
                    object,
                    review,
                )
            }
            BlockNode::Table(table) => {
                let mut formatting = ContentHasher::new();
                formatting.write_u128(self.values.hash_value(&table.properties));
                formatting.write_u128(self.values.hash_value(&table.grid));
                formatting.write_u128(self.values.hash_value(&table.grid_change));
                (
                    table.id,
                    BlockKey::Table,
                    hash_str(""),
                    formatting.finish(),
                    hash_str(""),
                    hash_str(""),
                )
            }
            BlockNode::Sdt(sdt) => (
                sdt.id,
                BlockKey::Sdt,
                hash_str(""),
                self.values.hash_value(&sdt.properties),
                hash_str(""),
                hash_str(""),
            ),
            BlockNode::AltChunk(chunk) => (
                chunk.id,
                BlockKey::AltChunk,
                hash_str(""),
                self.values.hash_value(&chunk.properties),
                self.values.hash_value(&chunk.part),
                hash_str(""),
            ),
        };
        self.push_block(
            pending,
            sibling_index,
            node,
            kind,
            text_hash,
            format_hash,
            object_hash,
            review_hash,
        );
    }

    fn append_row(&mut self, pending: Pending, sibling_index: u32, row: &TableRow) {
        self.visited += 1;
        let format = self.values.hash_value(&row.properties);
        self.push_block(
            pending,
            sibling_index,
            row.id,
            BlockKey::Row,
            hash_str(""),
            format,
            hash_str(""),
            hash_str(""),
        );
    }

    fn append_cell(&mut self, pending: Pending, sibling_index: u32, cell: &TableCell) {
        self.visited += 1;
        let format = self.values.hash_value(&cell.properties);
        self.push_block(
            pending,
            sibling_index,
            cell.id,
            BlockKey::Cell,
            hash_str(""),
            format,
            hash_str(""),
            hash_str(""),
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn push_block(
        &mut self,
        pending: Pending,
        sibling_index: u32,
        node: NodeId,
        kind: BlockKey,
        text_hash: u128,
        format_hash: u128,
        object_hash: u128,
        review_hash: u128,
    ) {
        let mut own = ContentHasher::new();
        own.write_tag(kind.tag());
        own.write_u128(text_hash);
        own.write_u128(format_hash);
        own.write_u128(object_hash);
        own.write_u128(review_hash);
        self.out.blocks.push(ProjectedBlock {
            node,
            kind,
            story: pending.story,
            parent: pending.parent,
            sibling_index,
            first_child: 0,
            child_count: 0,
            text_hash,
            format_hash,
            object_hash,
            review_hash,
            own_key: own.finish(),
            subtree_hash: 0,
        });
    }

    fn hash_inlines(&mut self, inlines: &[InlineNode]) -> (u128, u128, u128) {
        let mut format = ContentHasher::new();
        let mut object = ContentHasher::new();
        let mut review = ContentHasher::new();
        self.walk_inlines(inlines, &mut format, &mut object, &mut review);
        (format.finish(), object.finish(), review.finish())
    }

    fn walk_inlines(
        &mut self,
        inlines: &[InlineNode],
        format: &mut ContentHasher,
        object: &mut ContentHasher,
        review: &mut ContentHasher,
    ) {
        for inline in inlines {
            match inline {
                InlineNode::Run(run) => {
                    format.write_u128(self.values.hash_shared(&*run.properties));
                    format.write_u64(run.text.len() as u64);
                }
                InlineNode::Hyperlink(hyperlink) => {
                    object.write_tag(7);
                    object.write_u128(self.values.hash_value(&hyperlink.target));
                    self.walk_inlines(&hyperlink.inlines, format, object, review);
                }
                InlineNode::Revision(revision) => {
                    self.hash_revision(revision, review);
                    self.walk_inlines(&revision.inlines, format, object, review);
                }
                InlineNode::Sdt(sdt) => {
                    object.write_tag(8);
                    object.write_u128(self.values.hash_value(&sdt.properties));
                    self.walk_inlines(&sdt.inlines, format, object, review);
                }
                InlineNode::Field(field) => {
                    object.write_tag(9);
                    object.write_u128(self.values.hash_value(&field.instruction));
                    self.walk_inlines(&field.inlines, format, object, review);
                }
                InlineNode::Tab(_) | InlineNode::Break(_) => {}
                other => {
                    object.write_tag(10);
                    object.write_u128(self.values.hash_value(other));
                }
            }
        }
    }

    fn hash_revision(&mut self, revision: &Revision, review: &mut ContentHasher) {
        review.write_tag(match revision.kind {
            crate::docs::model::v1::RevisionKind::Insertion => 1,
            crate::docs::model::v1::RevisionKind::Deletion => 2,
            crate::docs::model::v1::RevisionKind::MoveFrom => 3,
            crate::docs::model::v1::RevisionKind::MoveTo => 4,
        });
        review.write_str(revision.author.as_deref().unwrap_or(""));
        review.write_str(revision.date.as_deref().unwrap_or(""));
    }

    fn fold_subtrees(&mut self) {
        for index in (0..self.out.blocks.len()).rev() {
            let block = self.out.blocks[index];
            let mut hasher = ContentHasher::new();
            hasher.write_u128(block.own_key);
            hasher.write_u64(u64::from(block.child_count));
            for child in block.first_child..block.first_child + block.child_count {
                if let Some(child) = self.out.blocks.get(child as usize) {
                    hasher.write_u128(child.subtree_hash);
                }
            }
            self.out.blocks[index].subtree_hash = hasher.finish();
        }
        for slot in &mut self.out.stories {
            let mut hasher = ContentHasher::new();
            hasher.write_u64(u64::from(slot.root_count));
            for root in slot.first_root..slot.first_root + slot.root_count {
                if let Some(block) = self.out.blocks.get(root as usize) {
                    hasher.write_u128(block.subtree_hash);
                }
            }
            slot.content_hash = hasher.finish();
        }
        self.out.summary = SideSummary {
            blocks: u32::try_from(self.out.blocks.len()).unwrap_or(u32::MAX),
            stories: u32::try_from(self.out.stories.len()).unwrap_or(u32::MAX),
        };
    }
}

#[derive(Clone, Copy, Debug)]
pub enum List<'a> {
    Blocks(&'a [BlockNode]),
    Rows(&'a [TableRow]),
    Cells(&'a [TableCell]),
}

fn descend<'a>(list: List<'a>, index: u32) -> Option<List<'a>> {
    let index = index as usize;
    match list {
        List::Blocks(blocks) => match blocks.get(index)? {
            BlockNode::Table(table) => Some(List::Rows(&table.rows)),
            BlockNode::Sdt(sdt) => Some(List::Blocks(&sdt.blocks)),
            BlockNode::Paragraph(_) | BlockNode::AltChunk(_) => None,
        },
        List::Rows(rows) => Some(List::Cells(&rows.get(index)?.cells)),
        List::Cells(cells) => Some(List::Blocks(&cells.get(index)?.blocks)),
    }
}

#[must_use]
pub fn story_blocks<'a>(document: &'a Document, story: &Story) -> Option<&'a [BlockNode]> {
    let definitions = document.definitions();
    match story {
        Story::Body => Some(document.body()),
        Story::Header { section, page } => {
            let boundary = definitions.sections.get(*section as usize)?;
            let reference = boundary
                .headers
                .iter()
                .find(|reference| kind_name(reference.kind) == page)?;
            Some(&definitions.headers.get(&reference.reference)?.blocks)
        }
        Story::Footer { section, page } => {
            let boundary = definitions.sections.get(*section as usize)?;
            let reference = boundary
                .footers
                .iter()
                .find(|reference| kind_name(reference.kind) == page)?;
            Some(&definitions.footers.get(&reference.reference)?.blocks)
        }
        Story::Footnote { index } => definitions
            .footnotes
            .iter()
            .nth(*index as usize)
            .map(|(_, note)| note.blocks.as_slice()),
        Story::Endnote { index } => definitions
            .endnotes
            .iter()
            .nth(*index as usize)
            .map(|(_, note)| note.blocks.as_slice()),
        Story::Comment { id } => definitions
            .comments
            .iter()
            .find(|(_, comment)| {
                comment.durable_id.as_deref() == Some(id.as_str())
                    || comment.para_id.as_deref() == Some(id.as_str())
            })
            .map(|(_, comment)| comment.blocks.as_slice()),
        Story::Definitions => None,
    }
}

#[must_use]
pub fn block_at_path<'a>(
    document: &'a Document,
    story: &Story,
    path: &[PathSegment],
) -> Option<&'a BlockNode> {
    let (last, container) = path.split_last()?;
    let PathSegment::Block { index } = last else {
        return None;
    };
    let mut list = List::Blocks(story_blocks(document, story)?);
    for segment in container {
        list = descend(list, segment_index(*segment))?;
    }
    match list {
        List::Blocks(blocks) => blocks.get(*index as usize),
        List::Rows(_) | List::Cells(_) => None,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InsertionPoint {
    pub container: Option<NodeId>,
    pub index: u32,
}

#[must_use]
pub fn insertion_point_at_path(
    document: &Document,
    story: &Story,
    path: &[PathSegment],
) -> Option<InsertionPoint> {
    let (last, container) = path.split_last()?;
    let PathSegment::Block { index } = last else {
        return None;
    };
    let mut list = List::Blocks(story_blocks(document, story)?);
    let mut owner = None;
    for segment in container {
        let at = segment_index(*segment);
        owner = match list {
            List::Blocks(blocks) => match blocks.get(at as usize)? {
                BlockNode::Sdt(sdt) => Some(sdt.id),
                _ => owner,
            },
            List::Cells(cells) => Some(cells.get(at as usize)?.id),
            List::Rows(_) => owner,
        };
        list = descend(list, at)?;
    }
    let List::Blocks(blocks) = list else {
        return None;
    };
    (*index as usize <= blocks.len()).then_some(InsertionPoint {
        container: owner,
        index: *index,
    })
}

const fn segment_index(segment: PathSegment) -> u32 {
    match segment {
        PathSegment::Block { index } | PathSegment::Row { index } | PathSegment::Cell { index } => {
            index
        }
    }
}

#[must_use]
pub fn block_text(block: &BlockNode) -> Option<String> {
    match block {
        BlockNode::Paragraph(paragraph) => {
            let mut text = String::new();
            append_node_plain_text(&paragraph.inlines, DIFF_REVIEW_PROJECTION, &mut text);
            Some(text)
        }
        _ => None,
    }
}

#[must_use]
pub fn resolve<'a>(
    document: &'a Document,
    projection: &Projection,
    index: u32,
) -> Option<List<'a>> {
    let block = projection.blocks.get(index as usize)?;
    let slot = projection.stories.get(block.story as usize)?;
    let mut list = List::Blocks(story_blocks(document, &slot.story)?);
    let mut path = Vec::new();
    let mut cursor = index;
    while let Some(step) = projection.blocks.get(cursor as usize) {
        path.push(step.sibling_index);
        if step.parent == NO_PARENT {
            break;
        }
        cursor = step.parent;
    }
    path.reverse();
    for step in &path[..path.len().saturating_sub(1)] {
        list = descend(list, *step)?;
    }
    Some(list)
}

#[must_use]
pub fn resolve_block<'a>(
    document: &'a Document,
    projection: &Projection,
    index: u32,
) -> Option<&'a BlockNode> {
    let sibling = projection.blocks.get(index as usize)?.sibling_index as usize;
    match resolve(document, projection, index)? {
        List::Blocks(blocks) => blocks.get(sibling),
        List::Rows(_) | List::Cells(_) => None,
    }
}

const fn kind_name(kind: HeaderFooterKind) -> &'static str {
    match kind {
        HeaderFooterKind::Default => "default",
        HeaderFooterKind::First => "first",
        HeaderFooterKind::Even => "even",
    }
}

const fn kind_tag(kind: HeaderFooterKind) -> u8 {
    match kind {
        HeaderFooterKind::Default => 0,
        HeaderFooterKind::First => 1,
        HeaderFooterKind::Even => 2,
    }
}
