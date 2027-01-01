use crate::docs::layout::incremental::PageRange;
use crate::docs::layout::page::Page;
use crate::docs::layout::page::PaginatedLayout;
use crate::docs::layout::shape::ParleyShaper;
use crate::docs::layout::units::Size;
use crate::docs::layout::windowed::DocumentMeasures;
use crate::docs::layout::windowed::NotWindowable;
use crate::docs::layout::windowed::WindowPolicy;
use crate::docs::layout::windowed::extend_measures;
use crate::docs::layout::windowed::measure_document_prefix;
use crate::docs::layout::windowed::window_of;
use crate::docs::model::v1::Document;

#[derive(Debug)]
pub(crate) enum BodyLayout {
    Whole(PaginatedLayout),
    Windowed(Box<WindowedBody>),
}

impl BodyLayout {
    pub(crate) fn page_count(&self) -> usize {
        match self {
            Self::Whole(layout) => layout.page_count(),
            Self::Windowed(body) => body.measures.page_count(),
        }
    }

    pub(crate) fn page_count_is_exact(&self) -> bool {
        match self {
            Self::Whole(_) => true,
            Self::Windowed(body) => body.measures.is_complete(),
        }
    }

    pub(crate) fn estimated_page_count(&self) -> usize {
        match self {
            Self::Whole(layout) => layout.page_count(),
            Self::Windowed(body) => body.measures.estimated_page_count(),
        }
    }

    pub(crate) fn extend(
        &mut self,
        document: &Document,
        shaper: &ParleyShaper,
        block_budget: usize,
    ) -> bool {
        match self {
            Self::Whole(_) => true,
            Self::Windowed(body) => {
                extend_measures(&mut body.measures, document, shaper, block_budget)
            }
        }
    }

    pub(crate) fn resident(&self) -> &PaginatedLayout {
        match self {
            Self::Whole(layout) => layout,
            Self::Windowed(body) => &body.resident,
        }
    }

    pub(crate) fn page_box_at(&self, index: usize) -> Option<Size> {
        match self {
            Self::Whole(layout) => layout.pages.get(index).map(|page| page.page_size),
            Self::Windowed(body) => body.measures.pages.get(index).map(|page| page.page_size),
        }
    }

    pub(crate) fn page_at(&self, index: usize) -> Option<&Page> {
        match self {
            Self::Whole(layout) => layout.pages.get(index),
            Self::Windowed(body) => body.page_at(index),
        }
    }

    pub(crate) fn ensure_resident(
        &mut self,
        document: &Document,
        shaper: &ParleyShaper,
        index: usize,
    ) -> bool {
        match self {
            Self::Whole(_) => false,
            Self::Windowed(body) => body.ensure(document, shaper, index),
        }
    }

    pub(crate) const fn is_windowed(&self) -> bool {
        matches!(self, Self::Windowed(_))
    }

    #[cfg(test)]
    pub(crate) fn windowed(&self) -> Option<&WindowedBody> {
        match self {
            Self::Whole(_) => None,
            Self::Windowed(body) => Some(body),
        }
    }

    pub(crate) fn remeasure(&mut self, document: &Document, shaper: &ParleyShaper) {
        let Self::Windowed(body) = self else {
            return;
        };
        let Ok(measures) = measure_document_prefix(document, shaper, OPEN_BLOCK_BUDGET) else {
            return;
        };
        let at = body.range.start;
        body.measures = measures;
        body.build(document, shaper, at);
    }
}

const OPEN_BLOCK_BUDGET: usize = 20_000;

#[derive(Debug)]
pub(crate) struct WindowedBody {
    measures: DocumentMeasures,
    policy: WindowPolicy,
    resident: PaginatedLayout,
    range: PageRange,
}

impl WindowedBody {
    pub(crate) fn open(document: &Document, shaper: &ParleyShaper) -> Result<Self, NotWindowable> {
        let measures = measure_document_prefix(document, shaper, OPEN_BLOCK_BUDGET)?;
        let mut body = Self {
            measures,
            policy: WindowPolicy::default(),
            resident: PaginatedLayout { pages: Vec::new() },
            range: PageRange::new(0, 0),
        };
        body.build(document, shaper, 0);
        Ok(body)
    }

    #[cfg(test)]
    pub(crate) const fn range(&self) -> PageRange {
        self.range
    }

    fn page_at(&self, index: usize) -> Option<&Page> {
        if index < self.range.start || index >= self.range.end {
            return None;
        }
        self.resident.pages.get(index - self.range.start)
    }

    fn ensure(&mut self, document: &Document, shaper: &ParleyShaper, index: usize) -> bool {
        if index >= self.range.start && index < self.range.end {
            return false;
        }
        self.build(document, shaper, index);
        true
    }

    fn build(&mut self, document: &Document, shaper: &ParleyShaper, index: usize) {
        let total = self.measures.page_count();
        let start = index.min(total.saturating_sub(1));
        let visible = PageRange::new(start, (start + 1).min(total));
        let window = window_of(document, shaper, &self.measures, visible, self.policy);
        self.range = window.range;
        self.resident = PaginatedLayout {
            pages: window
                .viewport
                .pages
                .into_iter()
                .map(|visible_page| visible_page.page)
                .collect(),
        };
    }
}
