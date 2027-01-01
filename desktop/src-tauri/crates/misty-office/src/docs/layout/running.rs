use crate::docs::layout::block::BlockFragment;
use crate::docs::layout::page::{Page, PaginatedLayout, PlacedFragment};
use crate::docs::layout::paginate::PageConfig;
use crate::docs::layout::units::{Point, Rect, Size, Twip};

#[derive(Clone, Debug, Default)]
pub struct HeaderFooter {
    pub default: Vec<BlockFragment>,
    pub first: Vec<BlockFragment>,
    pub even: Vec<BlockFragment>,
}

impl HeaderFooter {
    #[must_use]
    pub fn band_height(&self, title_page: bool, even_and_odd: bool) -> Twip {
        let stacked = |frags: &[BlockFragment]| {
            frags
                .iter()
                .map(BlockFragment::height)
                .fold(Twip::ZERO, |a, h| a + h)
        };
        let mut height = stacked(&self.default);
        if title_page {
            height = height.max(stacked(&self.first));
        }
        if even_and_odd {
            height = height.max(stacked(&self.even));
        }
        height
    }

    #[must_use]
    pub fn select(
        &self,
        number: u32,
        is_section_first: bool,
        title_page: bool,
        even_and_odd: bool,
    ) -> &[BlockFragment] {
        if is_section_first && title_page {
            return &self.first;
        }
        if even_and_odd && number.is_multiple_of(2) {
            return &self.even;
        }
        &self.default
    }
}

#[derive(Clone, Debug, Default)]
pub struct RunningContent {
    pub header: HeaderFooter,
    pub footer: HeaderFooter,
    pub title_page: bool,
    pub even_and_odd: bool,
}

impl RunningContent {
    #[must_use]
    pub fn band_heights(&self) -> (Twip, Twip) {
        (
            self.header.band_height(self.title_page, self.even_and_odd),
            self.footer.band_height(self.title_page, self.even_and_odd),
        )
    }
}

pub fn place_running_content(
    layout: &mut PaginatedLayout,
    content: &RunningContent,
    config: &PageConfig,
) {
    let header_band = config.header_band();
    let footer_band = config.footer_band();
    for page in &mut layout.pages {
        place_page(page, content, header_band, footer_band, page.number == 1);
    }
}

pub(crate) fn place_running_content_on_page(
    page: &mut Page,
    content: &RunningContent,
    config: &PageConfig,
    section_page_number: u32,
) {
    place_page(
        page,
        content,
        config.header_band(),
        config.footer_band(),
        section_page_number == 1,
    );
}

fn place_page(
    page: &mut Page,
    content: &RunningContent,
    header_band: Rect,
    footer_band: Rect,
    is_section_first: bool,
) {
    let n = page.number;
    let header = content.header.select(
        n,
        is_section_first,
        content.title_page,
        content.even_and_odd,
    );
    let footer = content.footer.select(
        n,
        is_section_first,
        content.title_page,
        content.even_and_odd,
    );
    page.header = stack_in_band(header, header_band);
    page.footer = stack_in_band(footer, footer_band);
}

fn stack_in_band(fragments: &[BlockFragment], band: Rect) -> Vec<PlacedFragment> {
    let mut placed = Vec::with_capacity(fragments.len());
    let mut y = band.origin.y;
    for fragment in fragments {
        let height = fragment.height();
        let rect = Rect::new(
            Point::new(band.origin.x, y),
            Size::new(band.size.width, height),
        );
        placed.push(PlacedFragment {
            fragment: fragment.clone(),
            rect,
            section: None,
        });
        y = y + height;
    }
    placed
}
