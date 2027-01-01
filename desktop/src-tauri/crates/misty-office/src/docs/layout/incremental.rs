use std::collections::{BTreeSet, HashMap};

use crate::docs::model::NodeId;

use crate::docs::layout::block::BlockFragment;
use crate::docs::layout::page::Page;
use crate::docs::layout::units::Twip;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct DirtySet {
    all: bool,
    nodes: BTreeSet<NodeId>,
    complete: bool,
}

impl DirtySet {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn everything() -> Self {
        Self {
            all: true,
            nodes: BTreeSet::new(),
            complete: false,
        }
    }

    #[must_use]
    pub fn complete<I: IntoIterator<Item = NodeId>>(nodes: I) -> Self {
        Self {
            all: false,
            nodes: nodes.into_iter().collect(),
            complete: true,
        }
    }

    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.complete && !self.all
    }

    pub fn mark(&mut self, id: NodeId) -> &mut Self {
        self.nodes.insert(id);
        self
    }

    #[must_use]
    pub fn is_all(&self) -> bool {
        self.all
    }

    #[must_use]
    pub fn contains(&self, id: NodeId) -> bool {
        self.all || self.nodes.contains(&id)
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        !self.all && self.nodes.is_empty()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn iter(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.nodes.iter().copied()
    }
}

impl FromIterator<NodeId> for DirtySet {
    fn from_iter<I: IntoIterator<Item = NodeId>>(iter: I) -> Self {
        Self {
            all: false,
            nodes: iter.into_iter().collect(),
            complete: false,
        }
    }
}

impl Extend<NodeId> for DirtySet {
    fn extend<I: IntoIterator<Item = NodeId>>(&mut self, iter: I) {
        self.nodes.extend(iter);
    }
}

#[derive(Clone, Debug)]
struct CachedParagraph {
    hash: u64,
    fragment: BlockFragment,
    bytes: usize,
    last_used: u64,
}

#[derive(Clone, Copy, Debug)]
struct RetainedBlock {
    node: NodeId,
    start: u32,
    end: u32,
    hash: u64,
    reusable: bool,
}

#[derive(Clone, Debug)]
struct RetainedGalley {
    width: Twip,
    labels: u64,
    folds: u64,
    blocks: Vec<RetainedBlock>,
    fragments: Vec<Option<BlockFragment>>,
}

pub(crate) struct ReusedBlock {
    pub(crate) fragments: Vec<BlockFragment>,
    pub(crate) hash: u64,
}

#[derive(Clone, Debug, Default)]
pub struct GalleyCache {
    width: Option<Twip>,
    entries: HashMap<NodeId, CachedParagraph>,
    live: std::collections::HashSet<NodeId>,
    shaped_last_build: usize,
    budget_bytes: Option<usize>,
    bytes: usize,
    clock: u64,
    evicted_last_build: usize,
    retained_editing: Option<RetainedGalley>,
    retained_markup: Option<RetainedGalley>,
    reusing: Option<RetainedGalley>,
    building_markup: bool,
    building_folds: u64,
    pending_blocks: Vec<RetainedBlock>,
    pending_retainable: bool,
    reused_any: bool,
    rebuilt_last_build: usize,
    first_rebuilt_last_build: Option<usize>,
    last_rebuilt_end_last_build: Option<usize>,
    reused_galley_len: Option<usize>,
    pages_reflowed_last_build: usize,
    resumed_last_build: bool,
}

impl GalleyCache {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn bytes(&self) -> usize {
        self.bytes
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    #[must_use]
    pub fn shaped_last_build(&self) -> usize {
        self.shaped_last_build
    }

    #[must_use]
    pub fn rebuilt_last_build(&self) -> usize {
        self.rebuilt_last_build
    }

    #[must_use]
    pub fn rebuilt_span_last_build(&self) -> Option<(usize, usize, usize)> {
        if !self.reused_any {
            return None;
        }
        Some((
            self.first_rebuilt_last_build?,
            self.last_rebuilt_end_last_build?,
            self.reused_galley_len?,
        ))
    }

    #[must_use]
    pub fn reused_retained_galley(&self) -> bool {
        self.reused_any
    }

    #[must_use]
    pub fn pages_reflowed_last_build(&self) -> usize {
        self.pages_reflowed_last_build
    }

    #[must_use]
    pub fn resumed_previous_layout(&self) -> bool {
        self.resumed_last_build
    }

    pub(crate) fn note_reflowed_pages(&mut self, pages: usize, resumed: bool) {
        self.pages_reflowed_last_build = pages;
        self.resumed_last_build = resumed;
    }

    pub(crate) fn begin_build(
        &mut self,
        width: Twip,
        markup: bool,
        labels: u64,
        folds: u64,
        dirty: &DirtySet,
    ) {
        if self.width != Some(width) {
            self.entries.clear();
            self.bytes = 0;
            self.width = Some(width);
        }
        self.shaped_last_build = 0;
        self.evicted_last_build = 0;
        self.rebuilt_last_build = 0;
        self.first_rebuilt_last_build = None;
        self.last_rebuilt_end_last_build = None;
        self.pages_reflowed_last_build = 0;
        self.resumed_last_build = false;
        self.reused_any = false;
        self.building_markup = markup;
        self.pending_blocks = Vec::new();
        self.pending_retainable = true;
        self.live.clear();
        let slot = if markup {
            &mut self.retained_markup
        } else {
            &mut self.retained_editing
        };
        self.building_folds = folds;
        self.reusing = slot.take().filter(|retained| {
            dirty.is_complete()
                && retained.width == width
                && retained.labels == labels
                && retained.folds == folds
        });
        self.reused_galley_len = self.reusing.as_ref().map(|r| r.fragments.len());
    }

    pub(crate) fn reuse_block(
        &mut self,
        index: usize,
        node: NodeId,
        dirty: &DirtySet,
    ) -> Option<ReusedBlock> {
        if dirty.contains(node) {
            return None;
        }
        let retained = self.reusing.as_mut()?;
        let block = *retained.blocks.get(index)?;
        if block.node != node || !block.reusable {
            return None;
        }
        let mut fragments = Vec::with_capacity((block.end - block.start) as usize);
        for slot in retained
            .fragments
            .get_mut(block.start as usize..block.end as usize)?
        {
            fragments.push(slot.take()?);
        }
        self.reused_any = true;
        Some(ReusedBlock {
            fragments,
            hash: block.hash,
        })
    }

    pub(crate) fn note_block(
        &mut self,
        node: NodeId,
        start: usize,
        fragments: usize,
        hash: u64,
        reusable: bool,
        derived: bool,
    ) {
        if derived {
            self.rebuilt_last_build += 1;
            self.first_rebuilt_last_build = Some(
                self.first_rebuilt_last_build
                    .map_or(start, |first| first.min(start)),
            );
            let end = start + fragments;
            self.last_rebuilt_end_last_build = Some(
                self.last_rebuilt_end_last_build
                    .map_or(end, |previous| previous.max(end)),
            );
        }
        if !self.pending_retainable {
            return;
        }
        self.pending_blocks.push(RetainedBlock {
            node,
            start: start as u32,
            end: (start + fragments) as u32,
            hash,
            reusable,
        });
    }

    pub(crate) fn discard_retention(&mut self) {
        self.retained_editing = None;
        self.retained_markup = None;
        self.reusing = None;
        self.pending_retainable = false;
        self.pending_blocks = Vec::new();
    }

    pub(crate) fn refuse_retention(&mut self) {
        self.pending_retainable = false;
        self.pending_blocks = Vec::new();
    }

    pub(crate) fn retain_galley(&mut self, galley: Vec<BlockFragment>, labels: u64) {
        let blocks = std::mem::take(&mut self.pending_blocks);
        let contiguous = blocks
            .last()
            .is_some_and(|last| last.end as usize == galley.len());
        let Some(width) = self.width else { return };
        if !self.pending_retainable || !contiguous {
            return;
        }
        let retained = RetainedGalley {
            width,
            labels,
            folds: self.building_folds,
            blocks,
            fragments: galley.into_iter().map(Some).collect(),
        };
        if self.building_markup {
            self.retained_markup = Some(retained);
        } else {
            self.retained_editing = Some(retained);
        }
    }

    pub(crate) fn end_build(&mut self) {
        self.reusing = None;
        if self.reused_any {
            self.live.clear();
            return;
        }
        let live = std::mem::take(&mut self.live);
        self.entries.retain(|id, _| live.contains(id));
        self.bytes = self.entries.values().map(|entry| entry.bytes).sum();
        self.evict_to_budget();
    }

    fn evict_to_budget(&mut self) {
        let Some(budget) = self.budget_bytes else {
            return;
        };
        if self.bytes <= budget {
            return;
        }
        let mut order: Vec<(u64, NodeId)> = self
            .entries
            .iter()
            .map(|(id, entry)| (entry.last_used, *id))
            .collect();
        order.sort_unstable();
        for (_, id) in order {
            if self.bytes <= budget {
                break;
            }
            if let Some(entry) = self.entries.remove(&id) {
                self.bytes -= entry.bytes;
                self.evicted_last_build += 1;
            }
        }
    }

    pub(crate) fn reusable(
        &mut self,
        id: NodeId,
        hash: u64,
        dirty: &DirtySet,
    ) -> Option<&BlockFragment> {
        if dirty.contains(id) {
            return None;
        }
        self.clock += 1;
        let clock = self.clock;
        let entry = self
            .entries
            .get_mut(&id)
            .filter(|entry| entry.hash == hash)?;
        entry.last_used = clock;
        self.live.insert(id);
        Some(&entry.fragment)
    }

    pub(crate) fn store(&mut self, id: NodeId, hash: u64, fragment: BlockFragment) {
        self.shaped_last_build += 1;
        self.live.insert(id);
        self.clock += 1;
        let bytes = fragment.paint_bytes();
        let entry = CachedParagraph {
            hash,
            fragment,
            bytes,
            last_used: self.clock,
        };
        if let Some(previous) = self.entries.insert(id, entry) {
            self.bytes = self.bytes.saturating_sub(previous.bytes);
        }
        self.bytes += bytes;
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PageRange {
    pub start: usize,
    pub end: usize,
}

impl PageRange {
    #[must_use]
    pub fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VisiblePage {
    pub y_offset: Twip,
    pub page: Page,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ViewportLayout {
    pub total_pages: usize,
    pub pages: Vec<VisiblePage>,
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use crate::docs::model::v1::{
        BlockNode, Definitions, Document, InlineNode, Paragraph, ParagraphProperties, Run,
        RunProperties,
    };

    use super::*;
    use crate::docs::layout::flow::{build_galley, build_galley_cached};
    use crate::docs::layout::model::ModelRange;
    use crate::docs::layout::text::{
        Line, LineBreak, LineConstraints, LineLayout, LineShaper, StyledRun,
    };

    struct SpyShaper {
        calls: Cell<usize>,
    }

    impl SpyShaper {
        fn new() -> Self {
            Self {
                calls: Cell::new(0),
            }
        }

        fn calls(&self) -> usize {
            self.calls.get()
        }
    }

    impl LineShaper for SpyShaper {
        fn shape_paragraph(
            &self,
            runs: &[StyledRun<'_>],
            _constraints: LineConstraints,
            range: ModelRange,
        ) -> LineLayout {
            self.calls.set(self.calls.get() + 1);
            let text_len: i32 = runs.iter().map(|r| r.text.len() as i32).sum();
            let height = Twip(240 + text_len * 10);
            LineLayout {
                lines: vec![Line {
                    runs: Vec::new(),
                    ascent: height,
                    descent: Twip::ZERO,
                    height,
                    clip: false,
                    range,
                    line_break: LineBreak::ParagraphEnd,
                    page_break_after: false,
                    bars: Vec::new(),
                    images: Vec::new(),
                    fields: Vec::new(),
                    notes: Vec::new(),
                    text_boxes: Vec::new(),
                    rules: Vec::new(),
                    tab_extents: Vec::new(),
                    charts: Vec::new(),
                }],
            }
        }
    }

    fn node(id: u64) -> NodeId {
        NodeId::from_parts(id, 1).unwrap()
    }

    fn doc(texts: &[&str]) -> Document {
        let body = texts
            .iter()
            .enumerate()
            .map(|(i, text)| {
                let id = i as u64 + 1;
                BlockNode::Paragraph(Paragraph {
                    id: node(id),
                    properties: ParagraphProperties::default().into(),
                    inlines: vec![InlineNode::Run(Run {
                        id: node(id + 1_000),
                        properties: RunProperties::default().into(),
                        text: (*text).to_owned(),
                    })],
                })
            })
            .collect();
        Document::new(node(9_000), body, Definitions::default()).unwrap()
    }

    const WIDTH: Twip = Twip(9_360);

    #[test]
    fn a_paragraph_that_leaves_the_document_leaves_the_cache() {
        let shaper = SpyShaper::new();
        let mut cache = GalleyCache::new();

        let four = doc(&["alpha", "bravo", "charlie", "delta"]);
        let _ = build_galley_cached(&four, &shaper, WIDTH, &mut cache, &DirtySet::everything());
        assert_eq!(cache.len(), 4, "all four are cached");

        let two = doc(&["alpha", "bravo"]);
        let _ = build_galley_cached(&two, &shaper, WIDTH, &mut cache, &DirtySet::new());
        assert_eq!(
            cache.len(),
            2,
            "the departed paragraphs' fragments are dropped, not kept forever"
        );

        let before = shaper.calls();
        let _ = build_galley_cached(&two, &shaper, WIDTH, &mut cache, &DirtySet::new());
        assert_eq!(
            shaper.calls(),
            before,
            "sweeping must not evict paragraphs that are still present"
        );
        assert_eq!(cache.len(), 2);
    }

    #[test]
    fn cache_reshapes_only_the_dirty_paragraph() {
        let shaper = SpyShaper::new();
        let mut cache = GalleyCache::new();

        let first = doc(&["alpha", "bravo", "charlie", "delta"]);
        let g1 = build_galley_cached(&first, &shaper, WIDTH, &mut cache, &DirtySet::everything());
        assert_eq!(shaper.calls(), 4, "the first build shapes every paragraph");
        assert_eq!(cache.shaped_last_build(), 4);
        assert_eq!(g1.len(), 4);

        let second = doc(&["alpha", "BRAVO-EDITED", "charlie", "delta"]);
        let dirty: DirtySet = [node(2)].into_iter().collect();
        let before = shaper.calls();
        let g2 = build_galley_cached(&second, &shaper, WIDTH, &mut cache, &dirty);

        assert_eq!(
            shaper.calls() - before,
            1,
            "only the dirty paragraph is re-shaped"
        );
        assert_eq!(cache.shaped_last_build(), 1);
        assert_eq!(g2[0], g1[0], "paragraph 1 reused");
        assert_eq!(g2[2], g1[2], "paragraph 3 reused");
        assert_eq!(g2[3], g1[3], "paragraph 4 reused");
        assert_ne!(g2[1], g1[1], "the dirty paragraph changed");
    }

    #[test]
    fn cache_rebuild_equals_a_fresh_uncached_galley() {
        let spy = SpyShaper::new();
        let mut cache = GalleyCache::new();
        let first = doc(&["one", "two", "three"]);
        let _ = build_galley_cached(&first, &spy, WIDTH, &mut cache, &DirtySet::everything());

        let second = doc(&["one", "TWO-CHANGED", "three"]);
        let dirty: DirtySet = [node(2)].into_iter().collect();
        let cached = build_galley_cached(&second, &spy, WIDTH, &mut cache, &dirty);

        let fresh_shaper = SpyShaper::new();
        let fresh = build_galley(&second, &fresh_shaper, WIDTH);
        assert_eq!(
            cached, fresh,
            "the cache never changes the galley's content"
        );
    }

    #[test]
    fn width_change_invalidates_the_whole_cache() {
        let shaper = SpyShaper::new();
        let mut cache = GalleyCache::new();
        let document = doc(&["one", "two", "three"]);
        let _ = build_galley_cached(
            &document,
            &shaper,
            WIDTH,
            &mut cache,
            &DirtySet::everything(),
        );
        let before = shaper.calls();
        let _ = build_galley_cached(
            &document,
            &shaper,
            Twip(5_000),
            &mut cache,
            &DirtySet::new(),
        );
        assert_eq!(
            shaper.calls() - before,
            3,
            "a width change re-shapes every paragraph"
        );
    }

    #[test]
    fn dirty_set_basics() {
        let mut set = DirtySet::new();
        assert!(set.is_empty());
        set.mark(node(1)).mark(node(2));
        assert!(!set.is_empty());
        assert_eq!(set.len(), 2);
        assert!(set.contains(node(1)));
        assert!(!set.contains(node(3)));

        let all = DirtySet::everything();
        assert!(all.is_all());
        assert!(all.contains(node(999)));
        assert!(!all.is_empty());
    }
}
