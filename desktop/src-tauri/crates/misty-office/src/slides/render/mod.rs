pub mod deck;
mod diagram;
pub mod display;
mod emf;
mod images;
pub mod pdf;
pub mod raster;
pub mod scene;

pub use deck::Deck;
pub use display::{DisplayItem, DisplayList};
pub use images::{
    ImageReport, ImageSource, MAX_IMAGE_PIXELS, MAX_IMAGE_SIDE, NoImages, UndrawnImage,
    UndrawnReason,
};
pub use pdf::{PdfMetadata, write_pdf};
pub use raster::{BundledOutlines, GlyphOutlines, render_pixmap, render_png};
pub use scene::{
    MediaResolver, SceneReport, SceneText, SlideScene, TextBox, build_slide, build_slide_text,
};

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum RenderError {
    InvalidSize { width: u32, height: u32 },
    Encode,
    NoSuchSlide(usize),
    Open(&'static str),
}

impl RenderError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidSize { .. } => "SLIDES-RND-0001",
            Self::Encode => "SLIDES-RND-0002",
            Self::NoSuchSlide(_) => "SLIDES-RND-0003",
            Self::Open(code) => code,
        }
    }
}

impl core::fmt::Display for RenderError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::InvalidSize { width, height } => {
                write!(f, "[{}] invalid surface size {width}x{height}", self.code())
            }
            Self::Encode => write!(f, "[{}] PNG encoding failed", self.code()),
            Self::NoSuchSlide(i) => write!(f, "[{}] no slide at index {i}", self.code()),
            Self::Open(code) => write!(f, "[{code}] the deck could not be opened"),
        }
    }
}

impl std::error::Error for RenderError {}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RenderReport {
    pub images: ImageReport,
    pub glyph_runs_undrawn: u32,
    pub glyphs_undrawn: u32,
    pub scene: SceneReport,
}

impl RenderReport {
    pub fn lines(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.scene.text_bodies_undrawn > 0 {
            out.push(format!(
                "text: {} text bodies laid out to no glyphs",
                self.scene.text_bodies_undrawn
            ));
        }
        if self.glyph_runs_undrawn > 0 {
            out.push(format!(
                "text: {} glyph runs not drawn, no outlines supplied",
                self.glyph_runs_undrawn
            ));
        }
        if self.glyphs_undrawn > 0 {
            out.push(format!(
                "text: {} glyphs had no outline",
                self.glyphs_undrawn
            ));
        }
        for (feature, n) in &self.scene.features {
            out.push(format!("{feature}: {n}"));
        }
        for miss in &self.images.undrawn {
            out.push(format!(
                "{}: {} ({})",
                miss.reason.feature(),
                miss.part,
                miss.reason
            ));
        }
        out
    }
}
