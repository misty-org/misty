// SPDX-License-Identifier: Apache-2.0

mod cluster;
mod content;
mod font;
mod picture;
mod subset;
mod writer;

use std::collections::BTreeMap;
use std::fmt;

use crate::docs::layout::compose::compose_page;
use crate::docs::layout::document_layout::paginate_document;
use crate::docs::layout::font_registry::DynFace;
use crate::docs::layout::font_registry::FontRegistry;
use crate::docs::layout::shape::ParleyShaper;
use crate::docs::layout::text::FontId;
use crate::docs::model::v1::Document;

pub use cluster::DocumentText;
pub use cluster::NoTextSource;
pub use cluster::PdfTextSource;
pub use content::PdfPage;
pub use font::EmbeddedFace;
pub use font::PdfFontSource;
pub use picture::NoMediaSource;
pub use picture::PdfMediaSource;

use cluster::ClusterText;
use content::MULTIPLY_GS_NAME;
use content::Transcriber;
use font::FontError;
use writer::Writer;
use writer::text_string;

pub const MAX_EXPORT_PAGES: usize = 20_000;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PdfExportOptions {
    pub include_metadata: bool,
    pub producer: Option<String>,
}

impl PdfExportOptions {
    #[must_use]
    pub fn with_metadata() -> Self {
        Self {
            include_metadata: true,
            producer: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum PdfSeverity {
    Note,
    Degraded,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PdfFinding {
    pub code: String,
    pub occurrences: usize,
    pub severity: PdfSeverity,
    pub detail: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PdfExport {
    pub bytes: Vec<u8>,
    pub pages: usize,
    pub faces: Vec<EmbeddedFace>,
    pub findings: Vec<PdfFinding>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PdfError {
    TooManyPages { pages: usize },
    Font(String),
}

impl fmt::Display for PdfError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooManyPages { pages } => write!(
                formatter,
                "the document lays out to {pages} pages, past the {MAX_EXPORT_PAGES}-page export limit"
            ),
            Self::Font(detail) => formatter.write_str(detail),
        }
    }
}

impl std::error::Error for PdfError {}

impl From<FontError> for PdfError {
    fn from(error: FontError) -> Self {
        Self::Font(error.to_string())
    }
}

#[derive(Clone, Debug, Default)]
pub struct RegistryFontSource {
    dynamic: BTreeMap<u32, DynFace>,
}

impl RegistryFontSource {
    #[must_use]
    pub fn new(registry: &FontRegistry) -> Self {
        Self {
            dynamic: registry
                .snapshot()
                .into_iter()
                .map(|(id, face)| (id.0, face))
                .collect(),
        }
    }
}

impl PdfFontSource for RegistryFontSource {
    fn font_data(&self, font: FontId) -> Option<&[u8]> {
        if let Some(face) = self.dynamic.get(&font.0) {
            Some(face.bytes.as_slice())
        } else {
            Some(crate::docs::layout::fonts::face_bytes(font))
        }
    }

    fn face_index(&self, font: FontId) -> u32 {
        self.dynamic.get(&font.0).map_or(0, |face| face.index)
    }
}

pub fn export_document_with_shaper(
    document: &Document,
    shaper: &ParleyShaper,
    media: &dyn PdfMediaSource,
    options: &PdfExportOptions,
) -> Result<PdfExport, PdfError> {
    let laid_out = paginate_document(document, shaper);
    if laid_out.pages.len() > MAX_EXPORT_PAGES {
        return Err(PdfError::TooManyPages {
            pages: laid_out.pages.len(),
        });
    }
    let lists: Vec<_> = laid_out
        .pages
        .iter()
        .map(|page| (page.page_size, compose_page(page)))
        .collect();
    let pages: Vec<PdfPage<'_>> = lists
        .iter()
        .map(|(size, list)| PdfPage {
            width: size.width,
            height: size.height,
            list,
        })
        .collect();
    let fonts = RegistryFontSource::new(&shaper.registry());
    let metadata = options
        .include_metadata
        .then(|| document.properties().map(info_entries))
        .flatten()
        .unwrap_or_default();
    let text = DocumentText::new(document);
    write_pdf_with_metadata(&pages, &fonts, media, options, &metadata, &text)
}

fn write_pdf_with_metadata(
    pages: &[PdfPage<'_>],
    fonts: &dyn PdfFontSource,
    media: &dyn PdfMediaSource,
    options: &PdfExportOptions,
    metadata: &[(&'static str, String)],
    text: &dyn PdfTextSource,
) -> Result<PdfExport, PdfError> {
    if pages.len() > MAX_EXPORT_PAGES {
        return Err(PdfError::TooManyPages { pages: pages.len() });
    }
    let mut writer = Writer::new();
    let catalog = writer.reserve();
    let page_tree = writer.reserve();
    let resources = writer.reserve();

    let clusters = ClusterText::build(pages, text);
    let mut transcriber = Transcriber::with_clusters(fonts, media, &clusters);
    let mut page_objects = Vec::with_capacity(pages.len());
    for page in pages {
        let stream = transcriber.page(&mut writer, *page)?;
        let content = writer.reserve();
        writer.stream(content, "", &stream, true);
        let object = writer.reserve();
        writer.object(
            object,
            &format!(
                "<</Type/Page/Parent {}/MediaBox[0 0 {} {}]/Resources {}/Contents {}>>",
                page_tree.reference(),
                writer::num(points(page.width)),
                writer::num(points(page.height)),
                resources.reference(),
                content.reference(),
            ),
        );
        page_objects.push(object);
    }

    let (findings, faces) = write_resources(&mut writer, transcriber, fonts, &clusters, resources)?;

    let kids: Vec<String> = page_objects
        .iter()
        .map(|object| object.reference())
        .collect();
    writer.object(
        page_tree,
        &format!(
            "<</Type/Pages/Count {}/Kids[{}]>>",
            page_objects.len(),
            kids.join(" ")
        ),
    );

    let info = if metadata.is_empty() && options.producer.is_none() {
        None
    } else {
        let object = writer.reserve();
        let producer = options
            .producer
            .clone()
            .unwrap_or_else(|| "Misty Docs".to_owned());
        let mut body = format!("<</Producer {}", text_string(&producer));
        for (key, value) in metadata {
            body.push_str(&format!("/{key} {}", text_string(value)));
        }
        body.push_str(">>");
        writer.object(object, &body);
        Some(object)
    };

    writer.object(
        catalog,
        &format!("<</Type/Catalog/Pages {}>>", page_tree.reference()),
    );

    Ok(PdfExport {
        bytes: writer.finish(catalog, info),
        pages: pages.len(),
        faces,
        findings,
    })
}

fn write_resources(
    writer: &mut Writer,
    transcriber: Transcriber<'_>,
    fonts: &dyn PdfFontSource,
    clusters: &ClusterText,
    resources: writer::Ref,
) -> Result<(Vec<PdfFinding>, Vec<EmbeddedFace>), PdfError> {
    let mut shading_entries = String::new();
    for (name, dictionary) in transcriber.shadings().to_vec() {
        let object = writer.reserve();
        writer.object(object, &dictionary);
        shading_entries.push_str(&writer::name(&name));
        shading_entries.push(' ');
        shading_entries.push_str(&object.reference());
    }
    let mut alpha_entries = String::new();
    for (name, alpha) in transcriber.alphas() {
        alpha_entries.push_str(&writer::name(name));
        alpha_entries.push_str(&format!(
            "<</Type/ExtGState/ca {}/CA {}>>",
            writer::num(alpha),
            writer::num(alpha)
        ));
    }
    if transcriber.uses_multiply_blend() {
        alpha_entries.push_str(&writer::name(MULTIPLY_GS_NAME));
        alpha_entries.push_str("<</Type/ExtGState/BM/Multiply>>");
    }

    let mut findings = Vec::new();
    for (code, occurrences) in transcriber.gaps() {
        findings.push(PdfFinding {
            code: (*code).to_owned(),
            occurrences: *occurrences,
            severity: PdfSeverity::Degraded,
            detail: gap_detail(code),
        });
    }
    for media_key in transcriber.images.unresolved() {
        findings.push(PdfFinding {
            code: "pdf.image.missing_bytes".to_owned(),
            occurrences: 1,
            severity: PdfSeverity::Degraded,
            detail: format!(
                "the host served no usable bytes for `{media_key}`, so that picture is absent from the PDF"
            ),
        });
    }

    let font_entries = transcriber.fonts.resource_dictionary();
    let image_entries = transcriber.images.resource_dictionary();
    let has_fonts = !transcriber.fonts.is_empty();
    let has_images = !transcriber.images.is_empty();
    let faces = transcriber.fonts.write(writer, fonts, clusters)?;
    transcriber.images.write(writer);

    for face in &faces {
        if !face.subset {
            findings.push(PdfFinding {
                code: "pdf.font.not_subsetted".to_owned(),
                occurrences: 1,
                severity: PdfSeverity::Note,
                detail: format!(
                    "`{}` was embedded whole ({} bytes): its outlines are CFF, or the face forbids subsetting",
                    face.base_font, face.embedded_bytes
                ),
            });
        }
        if face.unmapped_glyphs > 0 {
            findings.push(PdfFinding {
                code: "pdf.font.unmapped_glyphs".to_owned(),
                occurrences: face.unmapped_glyphs,
                severity: PdfSeverity::Degraded,
                detail: format!(
                    "{} glyphs of `{}` have no character mapping, so copying them out of the PDF yields nothing",
                    face.unmapped_glyphs, face.base_font
                ),
            });
        }
    }

    let mut resource_body = String::from("<<");
    if has_fonts {
        resource_body.push_str(&format!("/Font<<{font_entries}>>"));
    }
    if has_images {
        resource_body.push_str(&format!("/XObject<<{image_entries}>>"));
    }
    if !shading_entries.is_empty() {
        resource_body.push_str(&format!("/Shading<<{shading_entries}>>"));
    }
    if !alpha_entries.is_empty() {
        resource_body.push_str(&format!("/ExtGState<<{alpha_entries}>>"));
    }
    resource_body.push_str("/ProcSet[/PDF/Text/ImageB/ImageC/ImageI]>>");
    writer.object(resources, &resource_body);
    Ok((findings, faces))
}

fn info_entries(
    properties: &crate::docs::model::v1::DocumentProperties,
) -> Vec<(&'static str, String)> {
    let core = &properties.core;
    [
        ("Title", core.title.as_ref()),
        ("Author", core.creator.as_ref()),
        ("Subject", core.subject.as_ref()),
        ("Keywords", core.keywords.as_ref()),
        ("CreationDate", core.created.as_ref()),
        ("ModDate", core.modified.as_ref()),
    ]
    .into_iter()
    .filter_map(|(key, value)| value.map(|value| (key, value.clone())))
    .collect()
}

fn gap_detail(code: &str) -> String {
    match code {
        "pdf.image.unresolved" => {
            "a picture could not be embedded and is absent from the page".to_owned()
        }
        "pdf.shape.gradient" => {
            "a gradient fill had no representable geometry and was not painted".to_owned()
        }
        "pdf.font.skipped" => "a face could not be embedded (too large to copy whole, or \
             without outline tables), so the text it drew is absent from the PDF"
            .to_owned(),
        "pdf.font.colour_glyphs" => "colour glyphs (emoji) are drawn from their face's \
             outline glyphs, which carry no colour: the characters are in the PDF, their \
             colour pictures are not"
            .to_owned(),
        other => format!("`{other}` could not be represented in the PDF"),
    }
}

fn points(value: crate::docs::layout::units::Twip) -> f32 {
    value.raw() as f32 / 20.0
}
