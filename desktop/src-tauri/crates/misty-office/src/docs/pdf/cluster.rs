use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::collections::HashMap;

use crate::docs::edit::ParagraphIndex;
use crate::docs::layout::display::PaintItem;
use crate::docs::layout::flow::node_plain_text;
use crate::docs::layout::text::FontId;
use crate::docs::layout::text::GlyphRun;
use crate::docs::model::NodeId;
use crate::docs::model::v1::Document;

use crate::docs::pdf::content::PdfPage;

pub trait PdfTextSource {
    fn node_text(&self, node: NodeId) -> Option<String>;
}

#[derive(Clone, Copy, Debug, Default)]
pub struct NoTextSource;

impl PdfTextSource for NoTextSource {
    fn node_text(&self, _node: NodeId) -> Option<String> {
        None
    }
}

#[derive(Debug)]
pub struct DocumentText<'a> {
    by_id: ParagraphIndex<'a>,
}

impl<'a> DocumentText<'a> {
    #[must_use]
    pub fn new(document: &'a Document) -> Self {
        Self {
            by_id: ParagraphIndex::build(document),
        }
    }
}

impl PdfTextSource for DocumentText<'_> {
    fn node_text(&self, node: NodeId) -> Option<String> {
        self.by_id
            .paragraph(node)
            .map(|paragraph| node_plain_text(&paragraph.inlines))
    }
}

#[derive(Debug, Default)]
pub(crate) struct ClusterText {
    by_face: BTreeMap<u32, BTreeMap<u16, String>>,
    spans: HashMap<(NodeId, u32), String>,
}

impl ClusterText {
    pub(crate) fn build(pages: &[PdfPage<'_>], source: &dyn PdfTextSource) -> Self {
        let mut boundaries: HashMap<NodeId, BTreeSet<u32>> = HashMap::new();
        let mut drawn: HashMap<(NodeId, u32), usize> = HashMap::new();
        for_each_run(pages, |run| {
            if let Some(node) = run.node {
                let offsets = boundaries.entry(node).or_default();
                for glyph in &run.glyphs {
                    offsets.insert(glyph.cluster);
                    *drawn.entry((node, glyph.cluster)).or_default() += 1;
                }
            }
        });

        let texts: HashMap<NodeId, String> = boundaries
            .keys()
            .filter_map(|node| source.node_text(*node).map(|text| (*node, text)))
            .collect();

        let mut out = Self::default();
        for_each_run(pages, |run| {
            let Some(node) = run.node else { return };
            let (Some(text), Some(offsets)) = (texts.get(&node), boundaries.get(&node)) else {
                return;
            };
            for ((cluster, glyph), whitespace) in
                solitary_clusters(run).zip(solitary_whitespace(run))
            {
                if let Some(slice) = cluster_slice(text, offsets, cluster)
                    && plausible(slice, whitespace)
                {
                    out.offer(run.font, glyph, slice);
                }
            }
            for (cluster, count) in shared_clusters(run) {
                if drawn.get(&(node, cluster)) == Some(&count)
                    && let Some(slice) = cluster_slice(text, offsets, cluster)
                    && plausible(slice, false)
                {
                    out.spans.insert((node, cluster), slice.to_owned());
                }
            }
        });
        out
    }

    pub(crate) fn span(&self, node: NodeId, cluster: u32) -> Option<&str> {
        self.spans.get(&(node, cluster)).map(String::as_str)
    }

    pub(crate) fn face(&self, font: FontId) -> Option<&BTreeMap<u16, String>> {
        self.by_face.get(&font.0)
    }

    fn offer(&mut self, font: FontId, glyph: u16, text: &str) {
        let face = self.by_face.entry(font.0).or_default();
        let better_already = face.get(&glyph).is_some_and(|held| {
            let (held_chars, candidate_chars) = (held.chars().count(), text.chars().count());
            held_chars > candidate_chars || (held_chars == candidate_chars && held.as_str() <= text)
        });
        if !better_already {
            face.insert(glyph, text.to_owned());
        }
    }
}

fn for_each_run(pages: &[PdfPage<'_>], mut visit: impl FnMut(&GlyphRun)) {
    for page in pages {
        for item in &page.list.items {
            if let PaintItem::Glyphs { run } = item
                && !run.glyphs.is_empty()
            {
                visit(run);
            }
        }
    }
}

fn solitary_clusters(run: &GlyphRun) -> impl Iterator<Item = (u32, u16)> + '_ {
    run.glyphs
        .iter()
        .enumerate()
        .filter(|(index, glyph)| {
            let before = index
                .checked_sub(1)
                .and_then(|before| run.glyphs.get(before));
            let after = run.glyphs.get(index + 1);
            before.is_none_or(|other| other.cluster != glyph.cluster)
                && after.is_none_or(|other| other.cluster != glyph.cluster)
        })
        .filter_map(|(_, glyph)| u16::try_from(glyph.id).ok().map(|id| (glyph.cluster, id)))
}

fn shared_clusters(run: &GlyphRun) -> impl Iterator<Item = (u32, usize)> + '_ {
    run.glyphs
        .chunk_by(|a, b| a.cluster == b.cluster)
        .filter(|group| group.len() > 1)
        .map(|group| (group[0].cluster, group.len()))
}

fn solitary_whitespace(run: &GlyphRun) -> impl Iterator<Item = bool> + '_ {
    run.glyphs
        .iter()
        .enumerate()
        .filter(|(index, glyph)| {
            let before = index
                .checked_sub(1)
                .and_then(|before| run.glyphs.get(before));
            let after = run.glyphs.get(index + 1);
            before.is_none_or(|other| other.cluster != glyph.cluster)
                && after.is_none_or(|other| other.cluster != glyph.cluster)
        })
        .filter(|(_, glyph)| u16::try_from(glyph.id).is_ok())
        .map(|(_, glyph)| glyph.is_whitespace)
}

fn plausible(slice: &str, whitespace: bool) -> bool {
    if whitespace {
        slice.chars().all(char::is_whitespace)
    } else {
        !slice.chars().any(char::is_whitespace)
    }
}

fn cluster_slice<'a>(text: &'a str, offsets: &BTreeSet<u32>, cluster: u32) -> Option<&'a str> {
    let start = usize::try_from(cluster).ok()?;
    let end = offsets
        .range((cluster + 1)..)
        .next()
        .and_then(|next| usize::try_from(*next).ok())
        .unwrap_or(text.len())
        .min(text.len());
    if start >= end {
        return None;
    }
    text.get(start..end).filter(|slice| !slice.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_glyph_is_only_named_after_text_it_could_have_drawn() {
        assert!(plausible(" ", true));
        assert!(plausible("\u{a0}", true));
        assert!(!plausible(" 14", true));
        assert!(plausible("fi", false));
        assert!(!plausible("f i", false));
        assert!(!plausible(" ", false));
    }
    use crate::docs::layout::text::Decoration;
    use crate::docs::layout::text::Glyph;
    use crate::docs::layout::units::Point;
    use crate::docs::layout::units::Twip;

    fn node(id: u64) -> NodeId {
        NodeId::from_parts(id, 1).expect("a valid node id")
    }

    fn run_of(node: Option<NodeId>, glyphs: &[(u32, u32)]) -> GlyphRun {
        GlyphRun {
            node,
            font: FontId(0),
            size: Twip(240),
            ascent: Twip::ZERO,
            descent: Twip::ZERO,
            character_scale_percent: 100,
            color: [0, 0, 0, 255],
            origin: Point::new(Twip::ZERO, Twip::ZERO),
            bidi_level: 0,
            decoration: Decoration::default(),
            highlight: None,
            shading: None,
            is_marker: false,
            is_leader: false,
            glyphs: glyphs
                .iter()
                .map(|(id, cluster)| Glyph {
                    id: *id,
                    advance: Twip(100),
                    cluster: *cluster,
                    is_whitespace: false,
                })
                .collect(),
        }
    }

    #[test]
    fn a_ligature_glyph_claims_every_character_of_its_cluster() {
        let run = run_of(Some(node(7)), &[(1834, 0), (93, 2), (89, 3)]);
        let offsets: BTreeSet<u32> = [0, 2, 3].into_iter().collect();
        let mut solitary = solitary_clusters(&run);
        assert_eq!(solitary.next(), Some((0, 1834)));
        assert_eq!(cluster_slice("fixt", &offsets, 0), Some("fi"));
        assert_eq!(cluster_slice("fixt", &offsets, 2), Some("x"));
        assert_eq!(cluster_slice("fixt", &offsets, 3), Some("t"));
    }

    #[test]
    fn a_cluster_drawn_by_several_glyphs_claims_nothing() {
        let run = run_of(Some(node(7)), &[(40, 0), (41, 0), (42, 3)]);
        let solitary: Vec<_> = solitary_clusters(&run).collect();
        assert_eq!(
            solitary,
            vec![(3, 42)],
            "only the lone glyph claims a cluster"
        );
    }

    #[test]
    fn a_cluster_drawn_by_several_glyphs_of_one_run_reads_as_its_text() {
        let text = "\u{0939}\u{093F}\u{0902}\u{0926}";
        let run = run_of(Some(node(7)), &[(80, 0), (12, 0), (31, 0), (44, 9)]);
        let list = crate::docs::layout::display::DisplayList {
            items: vec![PaintItem::Glyphs { run }],
        };
        let pages = [PdfPage {
            width: Twip(12240),
            height: Twip(15840),
            list: &list,
        }];
        struct One(&'static str);
        impl PdfTextSource for One {
            fn node_text(&self, _node: NodeId) -> Option<String> {
                Some(self.0.to_owned())
            }
        }
        let clusters = ClusterText::build(&pages, &One(text));
        assert_eq!(clusters.span(node(7), 0), Some("\u{0939}\u{093F}\u{0902}"));
        assert_eq!(
            clusters.span(node(7), 9),
            None,
            "a lone glyph is named by ToUnicode"
        );
    }

    #[test]
    fn a_cluster_split_between_runs_gets_no_span() {
        let first = run_of(Some(node(7)), &[(80, 0), (12, 0)]);
        let second = run_of(Some(node(7)), &[(5, 0)]);
        let list = crate::docs::layout::display::DisplayList {
            items: vec![
                PaintItem::Glyphs { run: first },
                PaintItem::Glyphs { run: second },
            ],
        };
        let pages = [PdfPage {
            width: Twip(12240),
            height: Twip(15840),
            list: &list,
        }];
        struct One;
        impl PdfTextSource for One {
            fn node_text(&self, _node: NodeId) -> Option<String> {
                Some("\u{0939}\u{093F}\u{0902}".to_owned())
            }
        }
        let clusters = ClusterText::build(&pages, &One);
        assert_eq!(clusters.span(node(7), 0), None);
    }

    #[test]
    fn an_offset_outside_the_nodes_text_resolves_to_nothing() {
        let offsets: BTreeSet<u32> = [0, 9].into_iter().collect();
        assert_eq!(cluster_slice("abc", &offsets, 9), None, "past the end");
        let offsets: BTreeSet<u32> = [1].into_iter().collect();
        assert_eq!(cluster_slice("é", &offsets, 1), None);
    }

    #[test]
    fn the_longer_reading_of_one_glyph_wins_and_ties_go_to_the_lower_code_point() {
        let mut text = ClusterText::default();
        text.offer(FontId(0), 5, "f");
        text.offer(FontId(0), 5, "fi");
        text.offer(FontId(0), 5, "f");
        assert_eq!(
            text.face(FontId(0)).and_then(|face| face.get(&5)),
            Some(&"fi".to_owned()),
            "the ligature reading survives a later single-character one"
        );
        text.offer(FontId(0), 6, "\u{a0}");
        text.offer(FontId(0), 6, " ");
        assert_eq!(
            text.face(FontId(0)).and_then(|face| face.get(&6)),
            Some(&" ".to_owned())
        );
    }

    #[test]
    fn a_run_with_no_anchor_contributes_nothing() {
        let run = run_of(None, &[(1834, 0)]);
        assert!(run.node.is_none());
        let list = crate::docs::layout::display::DisplayList {
            items: vec![PaintItem::Glyphs { run }],
        };
        let pages = [PdfPage {
            width: Twip(12240),
            height: Twip(15840),
            list: &list,
        }];
        let text = ClusterText::build(&pages, &NoTextSource);
        assert!(text.face(FontId(0)).is_none());
    }
}
