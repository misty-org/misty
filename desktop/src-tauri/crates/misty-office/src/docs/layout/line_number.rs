use std::collections::{BTreeMap, BTreeSet};

use crate::docs::model::NodeId;
use crate::docs::model::v1::{BlockNode, Document, LineNumberRestart, LineNumbering, SectionId};

use crate::docs::layout::block::BlockFragment;
use crate::docs::layout::cascade::StyleCascade;
use crate::docs::layout::page::{PaginatedLayout, PlacedLineNumber};
use crate::docs::layout::text::{Decoration, FieldStyle, FontId, LineShaper};
use crate::docs::layout::units::{Point, Twip};

const AUTO_DISTANCE: Twip = Twip(360);

const FALLBACK_SIZE: Twip = Twip(200);

pub(crate) fn place_line_numbers(
    layout: &mut PaginatedLayout,
    document: &Document,
    shaper: &dyn LineShaper,
) {
    let sections = &document.definitions().sections;
    let numbering: BTreeMap<SectionId, LineNumbering> = sections
        .iter()
        .filter(|section| !section.line_numbering.is_empty())
        .map(|section| (section.id, section.line_numbering))
        .collect();
    if numbering.is_empty() {
        return;
    }
    let suppressed = suppressed_paragraphs(document);

    let mut counter: Option<u32> = None;
    let mut previous_section: Option<SectionId> = None;
    for page in &mut layout.pages {
        let Some(rule) = numbering.get(&page.section) else {
            previous_section = Some(page.section);
            continue;
        };
        let start = rule.start.unwrap_or(1).clamp(0, 32_767) as u32;
        let count_by = rule.count_by.unwrap_or(1).clamp(1, 32_767) as u32;
        let distance = rule.distance.map_or(AUTO_DISTANCE, |d| Twip(d.max(0)));
        let restart = rule.restart.unwrap_or(LineNumberRestart::NewPage);
        let new_section = previous_section != Some(page.section);
        previous_section = Some(page.section);
        let reset = match restart {
            LineNumberRestart::NewPage => true,
            LineNumberRestart::NewSection => new_section,
            LineNumberRestart::Continuous => counter.is_none(),
        };
        if reset {
            counter = Some(start);
        }
        let mut next = counter.unwrap_or(start);

        let mut stamps: Vec<PlacedLineNumber> = Vec::new();
        for placed in &page.placed {
            let BlockFragment::Paragraph {
                id,
                lines,
                box_metrics,
                ..
            } = &placed.fragment
            else {
                continue;
            };
            if suppressed.contains(id) {
                continue;
            }
            let right_edge = Twip(placed.rect.origin.x.raw() - distance.raw());
            let content_top = placed.rect.origin.y + box_metrics.space_before;
            let mut line_top = Twip::ZERO;
            for line in &lines.lines {
                let number = next;
                next = next.saturating_add(1);
                let baseline = line
                    .runs
                    .first()
                    .map_or(line_top + line.ascent, |run| run.origin.y);
                line_top = line_top + line.height;
                if !number.is_multiple_of(count_by) {
                    continue;
                }
                let (font, size) = line
                    .runs
                    .iter()
                    .find(|run| !run.is_marker && !run.is_leader && !run.glyphs.is_empty())
                    .map_or((FontId(0), FALLBACK_SIZE), |run| (run.font, run.size));
                let style = FieldStyle {
                    font,
                    size,
                    character_scale_percent: 100,
                    color: [0, 0, 0, 255],
                    bold: false,
                    italic: false,
                    letter_spacing: Twip::ZERO,
                    decoration: Decoration::default(),
                };
                let shaped = crate::docs::layout::flow::shape_field_run(
                    shaper,
                    &number.to_string(),
                    style,
                    Point::new(Twip::ZERO, Twip::ZERO),
                    crate::docs::layout::flow::FieldAnchor::atomic(0),
                );
                let mut run = shaped.run;
                run.origin = Point::new(
                    Twip(right_edge.raw() - shaped.advance.raw()),
                    content_top + baseline,
                );
                stamps.push(PlacedLineNumber { number, run });
            }
        }
        counter = Some(next);
        page.line_numbers = stamps;
    }
}

fn suppressed_paragraphs(document: &Document) -> BTreeSet<NodeId> {
    let cascade = StyleCascade::new(document.definitions());
    document
        .body()
        .iter()
        .filter_map(|block| match block {
            BlockNode::Paragraph(paragraph) => cascade
                .resolve_paragraph(&paragraph.properties)
                .suppress_line_numbers
                .unwrap_or(false)
                .then_some(paragraph.id),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_absent_attribute_defaults_are_words() {
        let rule = LineNumbering {
            count_by: Some(1),
            ..LineNumbering::default()
        };
        assert_eq!(rule.start.unwrap_or(1), 1, "numbering starts at line 1");
        assert_eq!(rule.count_by.unwrap_or(1), 1, "every line is numbered");
        assert_eq!(
            rule.distance.map_or(AUTO_DISTANCE, Twip),
            AUTO_DISTANCE,
            "`auto` distance"
        );
        assert_eq!(AUTO_DISTANCE, Twip(360), "0.25 inch");
        assert!(
            matches!(
                rule.restart.unwrap_or(LineNumberRestart::NewPage),
                LineNumberRestart::NewPage
            ),
            "the schema default for `@w:restart` is `newPage`"
        );
    }

    #[test]
    fn a_bare_ln_num_type_is_indistinguishable_from_no_line_numbering() {
        assert!(LineNumbering::default().is_empty());
    }
}
