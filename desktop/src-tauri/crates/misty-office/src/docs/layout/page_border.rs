use crate::docs::model::v1::{BorderEdge, PageBorderDisplay, PageBorderOffset, PageBorders};

use crate::docs::layout::flow::{ResolvedPalette, resolve_edge};
use crate::docs::layout::page::ResolvedPageBorders;
use crate::docs::layout::units::{Point, Rect, Size, Twip};

fn space_twips(edge: Option<&BorderEdge>) -> i32 {
    edge.and_then(|e| e.space_points).unwrap_or(0) as i32 * 20
}

pub(crate) fn resolve_page_borders(
    borders: &PageBorders,
    section_page_number: u32,
    page_size: Size,
    content_area: Rect,
    palette: Option<&ResolvedPalette>,
) -> Option<ResolvedPageBorders> {
    let shown = match borders.display.unwrap_or(PageBorderDisplay::AllPages) {
        PageBorderDisplay::AllPages => true,
        PageBorderDisplay::FirstPage => section_page_number == 1,
        PageBorderDisplay::NotFirstPage => section_page_number != 1,
    };
    if !shown {
        return None;
    }

    let top = resolve_edge(&[borders.top.as_ref()], palette);
    let bottom = resolve_edge(&[borders.bottom.as_ref()], palette);
    let start = resolve_edge(&[borders.start.as_ref()], palette);
    let end = resolve_edge(&[borders.end.as_ref()], palette);
    if top.is_none() && bottom.is_none() && start.is_none() && end.is_none() {
        return None;
    }

    let (reference, sign) = match borders.offset_from.unwrap_or(PageBorderOffset::Page) {
        PageBorderOffset::Page => (Rect::new(Point::new(Twip::ZERO, Twip::ZERO), page_size), 1),
        PageBorderOffset::Text => (content_area, -1),
    };
    let left = reference.origin.x.raw() + sign * space_twips(borders.start.as_ref());
    let top_y = reference.origin.y.raw() + sign * space_twips(borders.top.as_ref());
    let right = reference.right().raw() - sign * space_twips(borders.end.as_ref());
    let bottom_y = reference.bottom().raw() - sign * space_twips(borders.bottom.as_ref());
    if right <= left || bottom_y <= top_y {
        return None;
    }
    let rect = Rect::new(
        Point::new(Twip(left), Twip(top_y)),
        Size::new(Twip(right - left), Twip(bottom_y - top_y)),
    );
    Some(ResolvedPageBorders {
        rect,
        top,
        bottom,
        start,
        end,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docs::model::v1::RgbColor;

    fn edge(size: u32, space: u32) -> BorderEdge {
        BorderEdge {
            style: "single".to_owned(),
            size_eighth_points: Some(size),
            color: Some(RgbColor { r: 0, g: 0, b: 0 }),
            space_points: Some(space),
            theme_color: None,
        }
    }

    fn all_edges(
        display: Option<PageBorderDisplay>,
        offset: Option<PageBorderOffset>,
    ) -> PageBorders {
        PageBorders {
            display,
            offset_from: offset,
            top: Some(edge(24, 24)),
            bottom: Some(edge(24, 24)),
            start: Some(edge(24, 24)),
            end: Some(edge(24, 24)),
        }
    }

    fn page_size() -> Size {
        Size::new(Twip(12240), Twip(15840))
    }
    fn content_area() -> Rect {
        Rect::new(
            Point::new(Twip(1440), Twip(1440)),
            Size::new(Twip(9360), Twip(12960)),
        )
    }

    #[test]
    fn all_pages_offset_from_page_insets_the_frame_from_the_page_edge() {
        let resolved = resolve_page_borders(
            &all_edges(
                Some(PageBorderDisplay::AllPages),
                Some(PageBorderOffset::Page),
            ),
            1,
            page_size(),
            content_area(),
            None,
        )
        .expect("a border on every page");
        assert_eq!(resolved.rect.origin.x, Twip(480));
        assert_eq!(resolved.rect.origin.y, Twip(480));
        assert_eq!(resolved.rect.right(), Twip(12240 - 480));
        assert_eq!(resolved.rect.bottom(), Twip(15840 - 480));
        assert!(resolved.top.is_some() && resolved.bottom.is_some());
        assert!(resolved.start.is_some() && resolved.end.is_some());
    }

    #[test]
    fn offset_from_text_tracks_the_content_area_outward() {
        let resolved = resolve_page_borders(
            &all_edges(None, Some(PageBorderOffset::Text)),
            1,
            page_size(),
            content_area(),
            None,
        )
        .expect("a border measured from text");
        assert_eq!(resolved.rect.origin.x, Twip(1440 - 480));
        assert_eq!(resolved.rect.right(), Twip(10800 + 480));
    }

    #[test]
    fn first_page_policy_shows_only_on_the_sections_first_page() {
        let borders = all_edges(
            Some(PageBorderDisplay::FirstPage),
            Some(PageBorderOffset::Page),
        );
        assert!(resolve_page_borders(&borders, 1, page_size(), content_area(), None).is_some());
        assert!(resolve_page_borders(&borders, 2, page_size(), content_area(), None).is_none());
    }

    #[test]
    fn not_first_page_policy_is_absent_on_the_first_page() {
        let borders = all_edges(
            Some(PageBorderDisplay::NotFirstPage),
            Some(PageBorderOffset::Page),
        );
        assert!(resolve_page_borders(&borders, 1, page_size(), content_area(), None).is_none());
        assert!(resolve_page_borders(&borders, 2, page_size(), content_area(), None).is_some());
    }

    #[test]
    fn a_none_edge_is_suppressed_and_an_all_none_border_resolves_to_nothing() {
        let mut borders = all_edges(None, None);
        borders.top = Some(BorderEdge {
            style: "none".to_owned(),
            size_eighth_points: None,
            color: None,
            space_points: None,
            theme_color: None,
        });
        let resolved = resolve_page_borders(&borders, 1, page_size(), content_area(), None)
            .expect("others remain");
        assert!(resolved.top.is_none(), "the none edge is suppressed");
        assert!(resolved.bottom.is_some());

        let empty = PageBorders::default();
        assert!(resolve_page_borders(&empty, 1, page_size(), content_area(), None).is_none());
    }
}
