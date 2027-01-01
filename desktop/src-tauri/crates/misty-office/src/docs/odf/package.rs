use crate::docs::model::IdGenerator;
use crate::docs::model::v1::{
    BlockNode, Break, BreakKind, DocGrid, Document, HeaderFooter, HeaderFooterId, HeaderFooterKind,
    HeaderFooterRef, InlineNode, LineNumbering, MediaId, MediaReference, NoteProperties,
    PageBorders, PageNumbering, PaperSource, Paragraph, ParagraphProperties, Run, RunProperties,
    SectionBoundary, SectionColumns, SectionId, Tab,
};

use crate::docs::model::v1::{Style, StyleId};
use crate::docs::odf::master_page::{HeaderFooterInline, HeaderFooterRegion, MasterPageContent};
use crate::docs::package::{
    BoundedPackage, CancellationToken, PackageEntry, PackageLimits, PartCompression,
};
use std::collections::BTreeMap;

use crate::docs::odf::manifest::{Manifest, enforce, parse_manifest};
use crate::docs::odf::{ManifestEntry, OdfError, OdfImportLimits, OdtImport};

pub const MIMETYPE_PART: &str = "mimetype";
pub const MANIFEST_PART: &str = "META-INF/manifest.xml";
pub const CONTENT_PART: &str = "content.xml";
pub const STYLES_PART: &str = "styles.xml";
pub const META_PART: &str = "meta.xml";
pub const ODT_MIME: &str = "application/vnd.oasis.opendocument.text";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RetainedPart {
    pub media_type: String,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct OdfRetainedParts {
    pub parts: std::collections::BTreeMap<String, RetainedPart>,
    pub unknown: std::collections::BTreeMap<String, RetainedPart>,
}

impl OdfRetainedParts {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.parts.is_empty() && self.unknown.is_empty()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.parts.len() + self.unknown.len()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OdfVersion {
    V1_2,
    V1_3,
    V1_4,
}

impl OdfVersion {
    pub(crate) fn parse(value: &str) -> Result<Self, OdfError> {
        match value {
            "1.2" => Ok(Self::V1_2),
            "1.3" => Ok(Self::V1_3),
            "1.4" => Ok(Self::V1_4),
            _ => Err(OdfError::UnsupportedVersion),
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::V1_2 => "1.2",
            Self::V1_3 => "1.3",
            Self::V1_4 => "1.4",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OdfPackageLimits {
    pub package: PackageLimits,
    pub max_manifest_bytes: usize,
    pub max_xml_depth: usize,
    pub max_xml_elements: usize,
    pub max_xml_attributes: usize,
    pub max_xml_attribute_bytes: usize,
}

impl OdfPackageLimits {
    pub const HARD_MAX_MANIFEST_BYTES: usize = 64 * 1024 * 1024;
    pub const HARD_MAX_XML_DEPTH: usize = 256;
    pub const HARD_MAX_XML_ELEMENTS: usize = 2_000_000;
    pub const HARD_MAX_XML_ATTRIBUTES: usize = 8_000_000;
    pub const HARD_MAX_XML_ATTRIBUTE_BYTES: usize = 256 * 1024 * 1024;

    fn validate(self) -> Result<(), OdfError> {
        for (limit, value, hard_ceiling) in [
            (
                "odf_manifest_bytes",
                self.max_manifest_bytes,
                Self::HARD_MAX_MANIFEST_BYTES,
            ),
            (
                "odf_xml_depth",
                self.max_xml_depth,
                Self::HARD_MAX_XML_DEPTH,
            ),
            (
                "odf_xml_elements",
                self.max_xml_elements,
                Self::HARD_MAX_XML_ELEMENTS,
            ),
            (
                "odf_xml_attributes",
                self.max_xml_attributes,
                Self::HARD_MAX_XML_ATTRIBUTES,
            ),
            (
                "odf_xml_attribute_bytes",
                self.max_xml_attribute_bytes,
                Self::HARD_MAX_XML_ATTRIBUTE_BYTES,
            ),
        ] {
            if value > hard_ceiling {
                return Err(OdfError::InvalidLimitConfiguration {
                    limit,
                    value,
                    hard_ceiling,
                });
            }
        }
        Ok(())
    }
}

impl Default for OdfPackageLimits {
    fn default() -> Self {
        Self {
            package: PackageLimits::default(),
            max_manifest_bytes: 8 * 1024 * 1024,
            max_xml_depth: 64,
            max_xml_elements: 100_000,
            max_xml_attributes: 400_000,
            max_xml_attribute_bytes: 16 * 1024 * 1024,
        }
    }
}

#[derive(Debug)]
pub struct OdtPackage<'a> {
    package: BoundedPackage<'a>,
    version: OdfVersion,
    manifest_entries: Vec<ManifestEntry>,
    has_signatures: bool,
}

impl<'a> OdtPackage<'a> {
    pub fn open(bytes: &'a [u8], limits: OdfPackageLimits) -> Result<Self, OdfError> {
        Self::open_with_cancellation(bytes, limits, &CancellationToken::default())
    }

    pub fn open_with_cancellation(
        bytes: &'a [u8],
        limits: OdfPackageLimits,
        cancellation: &CancellationToken,
    ) -> Result<Self, OdfError> {
        limits.validate()?;
        let mut package =
            BoundedPackage::open_with_cancellation(bytes, limits.package, cancellation)?;
        for required in [MIMETYPE_PART, MANIFEST_PART, CONTENT_PART] {
            if !package.contains_part(required) {
                return Err(OdfError::MissingRequiredPart { part: required });
            }
        }

        let mimetype_entry = package
            .entries()
            .iter()
            .find(|entry| entry.part_name == MIMETYPE_PART)
            .ok_or(OdfError::MissingRequiredPart {
                part: MIMETYPE_PART,
            })?;
        if package.source_order(MIMETYPE_PART) != Some(0) {
            return Err(OdfError::MimetypeNotFirst);
        }
        if mimetype_entry.compression != PartCompression::Stored {
            return Err(OdfError::MimetypeCompressed);
        }
        if mimetype_entry.local_extra_bytes != 0 {
            return Err(OdfError::MimetypeExtraField);
        }
        if package.read_part_with_cancellation(MIMETYPE_PART, cancellation)? != ODT_MIME.as_bytes()
        {
            return Err(OdfError::InvalidMimetype);
        }

        let manifest_bytes = package.read_part_with_cancellation(MANIFEST_PART, cancellation)?;
        enforce(
            "odf_manifest_bytes",
            manifest_bytes.len(),
            limits.max_manifest_bytes,
        )?;
        let manifest = parse_manifest(&manifest_bytes, limits, cancellation)?;
        validate_manifest(&package, &manifest)?;
        if manifest.entries.values().any(|entry| entry.encrypted) {
            return Err(OdfError::EncryptedDocument);
        }
        if package
            .entries()
            .iter()
            .any(|entry| is_active_content_path(&entry.part_name))
        {
            return Err(OdfError::ActiveContent);
        }

        let has_signatures = package.entries().iter().any(|entry| {
            let lower = entry.part_name.to_ascii_lowercase();
            lower.starts_with("meta-inf/") && lower.ends_with("signatures.xml")
        });
        Ok(Self {
            package,
            version: manifest.version,
            manifest_entries: manifest.entries.into_values().collect(),
            has_signatures,
        })
    }

    #[must_use]
    pub const fn version(&self) -> OdfVersion {
        self.version
    }

    #[must_use]
    pub fn manifest_entries(&self) -> &[ManifestEntry] {
        &self.manifest_entries
    }

    #[must_use]
    pub const fn has_signatures(&self) -> bool {
        self.has_signatures
    }

    #[must_use]
    pub fn entries(&self) -> &[PackageEntry] {
        self.package.entries()
    }

    pub fn read_part(&mut self, part_name: &str) -> Result<Vec<u8>, OdfError> {
        self.package.read_part(part_name).map_err(OdfError::from)
    }

    pub fn read_part_with_cancellation(
        &mut self,
        part_name: &str,
        cancellation: &CancellationToken,
    ) -> Result<Vec<u8>, OdfError> {
        self.package
            .read_part_with_cancellation(part_name, cancellation)
            .map_err(OdfError::from)
    }

    pub fn import_document(&mut self, limits: OdfImportLimits) -> Result<OdtImport, OdfError> {
        self.import_document_with_cancellation(limits, &CancellationToken::default())
    }

    pub fn import_document_with_cancellation(
        &mut self,
        limits: OdfImportLimits,
        cancellation: &CancellationToken,
    ) -> Result<OdtImport, OdfError> {
        let content = self.read_part_with_cancellation(CONTENT_PART, cancellation)?;
        let styles = if self
            .package
            .entries()
            .iter()
            .any(|entry| entry.part_name == STYLES_PART)
        {
            Some(self.read_part_with_cancellation(STYLES_PART, cancellation)?)
        } else {
            None
        };
        let mut imported =
            crate::docs::odf::content::import_content_xml_with_styles_and_cancellation(
                &content,
                styles.as_deref(),
                self.version,
                limits,
                cancellation,
            )?;
        if self
            .package
            .entries()
            .iter()
            .any(|entry| entry.part_name == META_PART)
        {
            let metadata = self.read_part_with_cancellation(META_PART, cancellation)?;
            let (properties, findings) =
                crate::docs::odf::metadata::parse_metadata(&metadata, limits)?;
            if !properties.is_empty() {
                imported.document = imported
                    .document
                    .with_properties(properties)
                    .map_err(|_| OdfError::InvalidModel)?;
            }
            imported.report.entries.extend(findings.into_iter().map(
                |(feature, model_outcome, retention_outcome)| {
                    crate::docs::odf::CompatibilityEntry {
                        feature,
                        occurrences: 1,
                        model_outcome,
                        retention_outcome,
                    }
                },
            ));
            imported.report.entries.sort_by(|a, b| {
                a.feature
                    .cmp(&b.feature)
                    .then(a.model_outcome.cmp(&b.model_outcome))
                    .then(a.retention_outcome.cmp(&b.retention_outcome))
            });
        }
        if let Some(mut geometry) = styles
            .as_deref()
            .and_then(crate::docs::odf::page_style::parse_page_layout)
        {
            let mut seed = 0x4f44_544c_4159_4f55_u64;
            for byte in geometry
                .size
                .width_twips
                .to_le_bytes()
                .into_iter()
                .chain(geometry.size.height_twips.to_le_bytes())
            {
                seed = seed.wrapping_mul(33).wrapping_add(byte as u64);
            }
            let mut ids = IdGenerator::new(seed);
            let section_id = SectionId::new(ids.next_id().map_err(|_| OdfError::InvalidModel)?);

            let master = match styles.as_deref() {
                Some(bytes) => crate::docs::odf::master_page::parse_master_page(bytes, limits)?,
                None => MasterPageContent::default(),
            };
            let mut header_defs: Vec<(HeaderFooterId, HeaderFooter)> = Vec::new();
            let mut footer_defs: Vec<(HeaderFooterId, HeaderFooter)> = Vec::new();
            let mut header_refs: Vec<HeaderFooterRef> = Vec::new();
            let mut footer_refs: Vec<HeaderFooterRef> = Vec::new();
            let mut even_present = false;
            let regions = [
                (
                    master.default_header,
                    HeaderFooterKind::Default,
                    true,
                    b"header".as_slice(),
                ),
                (
                    master.even_header,
                    HeaderFooterKind::Even,
                    true,
                    b"header-left".as_slice(),
                ),
                (
                    master.default_footer,
                    HeaderFooterKind::Default,
                    false,
                    b"footer".as_slice(),
                ),
                (
                    master.even_footer,
                    HeaderFooterKind::Even,
                    false,
                    b"footer-left".as_slice(),
                ),
            ];
            let mut region_entries: Vec<crate::docs::odf::CompatibilityEntry> = Vec::new();
            let mut fell_back = false;
            for (region, kind, is_header, salt) in regions {
                let Some(region) = region else {
                    continue;
                };
                if region.paragraphs.is_empty() {
                    continue;
                }
                if matches!(kind, HeaderFooterKind::Even) {
                    even_present = true;
                }
                let reference =
                    HeaderFooterId::new(ids.next_id().map_err(|_| OdfError::InvalidModel)?);
                let lifted = match (styles.as_deref(), region.source) {
                    (Some(styles_bytes), Some(range)) => match lift_region(
                        styles_bytes,
                        range,
                        salt,
                        self.version,
                        limits,
                        cancellation,
                    ) {
                        Ok(lifted) => Some(lifted),
                        Err(
                            error @ (OdfError::LimitExceeded { .. }
                            | OdfError::Cancelled
                            | OdfError::ActiveContent
                            | OdfError::EncryptedDocument),
                        ) => return Err(error),
                        Err(_) => {
                            fell_back = true;
                            None
                        }
                    },
                    _ => None,
                };
                let blocks = match lifted {
                    Some(lifted) => {
                        let mut blocks = lifted.document.body().to_vec();
                        merge_region_definitions(
                            &mut imported.document,
                            &lifted.document,
                            &mut blocks,
                        );
                        region_entries.extend(lifted.report.entries);
                        blocks
                    }
                    None => {
                        if region.source.is_some() {
                            fell_back = true;
                        }
                        build_header_footer_blocks(&region, &mut ids)?
                    }
                };
                if is_header {
                    header_defs.push((reference, HeaderFooter { blocks }));
                    header_refs.push(HeaderFooterRef { kind, reference });
                } else {
                    footer_defs.push((reference, HeaderFooter { blocks }));
                    footer_refs.push(HeaderFooterRef { kind, reference });
                }
            }
            let original = geometry;
            geometry.size.width_twips = geometry.size.width_twips.clamp(1, 31_680);
            geometry.size.height_twips = geometry.size.height_twips.clamp(1, 31_680);
            geometry.margins.top_twips = geometry.margins.top_twips.clamp(0, 31_680);
            geometry.margins.bottom_twips = geometry.margins.bottom_twips.clamp(0, 31_680);
            geometry.margins.start_twips = geometry.margins.start_twips.clamp(0, 31_680);
            geometry.margins.end_twips = geometry.margins.end_twips.clamp(0, 31_680);
            geometry.columns = geometry.columns.clamp(1, 64);
            geometry.column_gap_twips = geometry.column_gap_twips.map(|gap| gap.clamp(0, 31_680));
            let geometry_clamped = geometry != original;

            {
                let definitions = imported.document.definitions_mut();
                for (id, header_footer) in header_defs {
                    definitions.headers.insert(id, header_footer);
                }
                for (id, header_footer) in footer_defs {
                    definitions.footers.insert(id, header_footer);
                }
                if even_present {
                    definitions.settings.even_and_odd_headers = true;
                }
                definitions.sections.push(SectionBoundary {
                    id: section_id,
                    page_size: geometry.size,
                    page_margins: geometry.margins,
                    columns: SectionColumns {
                        count: geometry.columns,
                        space_twips: geometry.column_gap_twips,
                        separator: geometry.column_separator,
                        equal_width: None,
                        columns: Vec::new(),
                    },
                    headers: header_refs,
                    footers: footer_refs,
                    section_type: None,
                    title_page: None,
                    vertical_alignment: None,
                    page_numbering: PageNumbering::default(),
                    doc_grid: DocGrid::default(),
                    orientation: geometry.orientation,
                    paper_source: PaperSource::default(),
                    page_borders: PageBorders::default(),
                    line_numbering: LineNumbering::default(),
                    watermark: None,
                    footnote_props: NoteProperties::default(),
                    endnote_props: NoteProperties::default(),
                    text_direction: geometry.text_direction,
                    bidi: false,
                    section_change: None,
                });
            }

            let mut findings: Vec<_> = master
                .findings
                .into_iter()
                .filter(|(feature, ..)| {
                    fell_back
                        || matches!(
                            feature.as_str(),
                            "odf.master-page.first-page-region"
                                | "odf.master-page.multiple"
                                | "odf.master-page.duplicate-region"
                        )
                })
                .collect();
            if fell_back {
                findings.push((
                    "odf.master-page.bounded-fallback".to_owned(),
                    crate::docs::odf::ModelOutcome::Degraded,
                    crate::docs::odf::RetentionOutcome::NotRetained,
                ));
            }
            for entry in region_entries {
                let known = imported.report.entries.iter().any(|existing| {
                    existing.feature == entry.feature
                        && existing.model_outcome == entry.model_outcome
                        && existing.retention_outcome == entry.retention_outcome
                });
                if !known {
                    imported.report.entries.push(entry);
                }
            }
            imported.report.entries.sort_by(|a, b| {
                a.feature
                    .cmp(&b.feature)
                    .then(a.model_outcome.cmp(&b.model_outcome))
                    .then(a.retention_outcome.cmp(&b.retention_outcome))
            });
            if geometry_clamped {
                findings.push((
                    "odf.page-layout.out-of-range".to_owned(),
                    crate::docs::odf::ModelOutcome::Degraded,
                    crate::docs::odf::RetentionOutcome::NotRetained,
                ));
            }
            if !findings.is_empty() {
                imported.report.entries.extend(findings.into_iter().map(
                    |(feature, model_outcome, retention_outcome)| {
                        crate::docs::odf::CompatibilityEntry {
                            feature,
                            occurrences: 1,
                            model_outcome,
                            retention_outcome,
                        }
                    },
                ));
                imported.report.entries.sort_by(|a, b| {
                    a.feature
                        .cmp(&b.feature)
                        .then(a.model_outcome.cmp(&b.model_outcome))
                        .then(a.retention_outcome.cmp(&b.retention_outcome))
                });
            }

            imported
                .document
                .validate()
                .map_err(|_| OdfError::InvalidModel)?;
        }

        if !imported.document.definitions().media.is_empty() {
            let mut corrections: Vec<(MediaId, MediaReference)> = Vec::new();
            let mut missing = false;
            for (id, media) in imported.document.definitions().media.iter() {
                let target = normalized_part_path(&media.part_name);
                let entry = self
                    .manifest_entries
                    .iter()
                    .find(|entry| normalized_part_path(&entry.full_path) == target);
                if entry.is_none() {
                    missing = true;
                }
                if let Some(entry) = entry
                    && !entry.media_type.is_empty()
                    && entry.media_type.len() <= 255
                    && entry.media_type != media.media_type
                {
                    corrections.push((
                        *id,
                        MediaReference {
                            relationship_id: media.relationship_id.clone(),
                            media_type: entry.media_type.clone(),
                            part_name: media.part_name.clone(),
                        },
                    ));
                }
            }
            if !corrections.is_empty() {
                let definitions = imported.document.definitions_mut();
                for (id, media) in corrections {
                    definitions.media.insert(id, media);
                }
                imported
                    .document
                    .validate()
                    .map_err(|_| OdfError::InvalidModel)?;
            }
            if missing {
                imported
                    .report
                    .entries
                    .push(crate::docs::odf::CompatibilityEntry {
                        feature: "odf.draw.image-missing-part".to_owned(),
                        occurrences: 1,
                        model_outcome: crate::docs::odf::ModelOutcome::Degraded,
                        retention_outcome: crate::docs::odf::RetentionOutcome::NotApplicable,
                    });
                imported.report.entries.sort_by(|a, b| {
                    a.feature
                        .cmp(&b.feature)
                        .then(a.model_outcome.cmp(&b.model_outcome))
                        .then(a.retention_outcome.cmp(&b.retention_outcome))
                });
            }
        }
        Ok(imported)
    }

    pub fn retained_media_parts(
        &mut self,
        document: &Document,
        limits: OdfImportLimits,
    ) -> Result<OdfRetainedParts, OdfError> {
        let mut wanted: std::collections::BTreeMap<String, String> =
            std::collections::BTreeMap::new();
        for (_, media) in document.definitions().media.iter() {
            wanted
                .entry(normalized_part_path(&media.part_name))
                .or_insert_with(|| media.media_type.clone());
        }
        let media_names: std::collections::BTreeSet<String> = wanted.keys().cloned().collect();
        let mut retained = OdfRetainedParts::default();
        let mut total = 0_usize;
        for (name, media_type) in wanted {
            if retained.len() >= limits.max_retained_parts {
                break;
            }
            if is_unsafe_retained_name(&name) {
                continue;
            }
            let Some(full_path) = self
                .manifest_entries
                .iter()
                .find(|entry| normalized_part_path(&entry.full_path) == name)
                .map(|entry| entry.full_path.clone())
            else {
                continue;
            };
            let Ok(bytes) = self.read_part(&full_path) else {
                continue;
            };
            if bytes.len() > limits.max_retained_part_bytes {
                continue;
            }
            let Some(next_total) = total.checked_add(bytes.len()) else {
                break;
            };
            if next_total > limits.max_retained_total_bytes {
                break;
            }
            total = next_total;
            retained
                .parts
                .insert(name, RetainedPart { media_type, bytes });
        }

        let entries: Vec<(String, String)> = self
            .manifest_entries
            .iter()
            .map(|entry| (entry.full_path.clone(), entry.media_type.clone()))
            .collect();
        for (full_path, media_type) in entries {
            if retained.len() >= limits.max_retained_parts {
                break;
            }
            let name = normalized_part_path(&full_path);
            if is_unsafe_retained_name(&name)
                || media_names.contains(&name)
                || retained.unknown.contains_key(&name)
            {
                continue;
            }
            let Ok(bytes) = self.read_part(&full_path) else {
                continue;
            };
            if bytes.len() > limits.max_retained_part_bytes {
                continue;
            }
            let Some(next_total) = total.checked_add(bytes.len()) else {
                break;
            };
            if next_total > limits.max_retained_total_bytes {
                break;
            }
            total = next_total;
            retained
                .unknown
                .insert(name, RetainedPart { media_type, bytes });
        }
        Ok(retained)
    }
}

fn lift_region(
    styles: &[u8],
    range: (usize, usize),
    salt: &[u8],
    version: crate::docs::odf::OdfVersion,
    limits: OdfImportLimits,
    cancellation: &CancellationToken,
) -> Result<OdtImport, OdfError> {
    let children = styles
        .get(range.0..range.1)
        .ok_or(OdfError::MalformedContent)?;
    let namespaces = root_namespace_declarations(styles)?;
    let mut synthetic = Vec::with_capacity(children.len() + namespaces.len() + 160);
    synthetic.extend_from_slice(b"<office:document-content");
    synthetic.extend_from_slice(namespaces.as_bytes());
    synthetic.extend_from_slice(b" office:version=\"");
    synthetic.extend_from_slice(version.as_str().as_bytes());
    synthetic.extend_from_slice(b"\"><office:body><office:text>");
    synthetic.extend_from_slice(children);
    synthetic.extend_from_slice(b"</office:text></office:body></office:document-content>");
    crate::docs::odf::content::import_region_flow(
        &synthetic,
        styles,
        version,
        limits,
        cancellation,
        salt,
    )
}

fn root_namespace_declarations(styles: &[u8]) -> Result<String, OdfError> {
    let mut reader = quick_xml::Reader::from_reader(styles);
    let mut buffer = Vec::new();
    loop {
        match reader
            .read_event_into(&mut buffer)
            .map_err(|_| OdfError::MalformedContent)?
        {
            quick_xml::events::Event::Start(start) | quick_xml::events::Event::Empty(start) => {
                let mut out = String::new();
                for attribute in start.attributes() {
                    let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
                    let key = attribute.key.as_ref();
                    if key == b"xmlns" || key.starts_with(b"xmlns:") {
                        out.push(' ');
                        out.push_str(
                            core::str::from_utf8(key).map_err(|_| OdfError::MalformedContent)?,
                        );
                        out.push_str("=\"");
                        out.push_str(
                            core::str::from_utf8(attribute.value.as_ref())
                                .map_err(|_| OdfError::MalformedContent)?,
                        );
                        out.push('"');
                    }
                }
                return Ok(out);
            }
            quick_xml::events::Event::Eof => return Err(OdfError::MalformedContent),
            _ => {}
        }
        buffer.clear();
    }
}

fn merge_region_definitions(target: &mut Document, region: &Document, blocks: &mut [BlockNode]) {
    let source = region.definitions();
    let existing: Vec<(StyleId, Style)> = target
        .definitions()
        .styles
        .iter()
        .map(|(id, style)| (*id, style.clone()))
        .collect();
    let mut remap: BTreeMap<StyleId, StyleId> = BTreeMap::new();
    let definitions = target.definitions_mut();
    for (id, style) in source.styles.iter() {
        if let Some((same, _)) = existing.iter().find(|(_, known)| known == style) {
            remap.insert(*id, *same);
        } else {
            definitions.styles.insert(*id, style.clone());
        }
    }
    for (id, value) in source.media.iter() {
        definitions.media.insert(*id, value.clone());
    }
    for (id, value) in source.abstract_numbering.iter() {
        definitions.abstract_numbering.insert(*id, value.clone());
    }
    for (id, value) in source.numbering.iter() {
        definitions.numbering.insert(*id, value.clone());
    }
    for (id, value) in source.bookmarks.iter() {
        definitions.bookmarks.insert(*id, value.clone());
    }
    for (id, value) in source.comments.iter() {
        definitions.comments.insert(*id, value.clone());
    }
    for (id, value) in source.field_ranges.iter() {
        definitions.field_ranges.insert(*id, value.clone());
    }
    for (id, value) in source.charts.iter() {
        definitions.charts.insert(*id, value.clone());
    }
    if !remap.is_empty() {
        remap_style_refs(blocks, &remap);
    }
}

fn remap_style_refs(blocks: &mut [BlockNode], remap: &BTreeMap<StyleId, StyleId>) {
    fn inlines(nodes: &mut [InlineNode], remap: &BTreeMap<StyleId, StyleId>) {
        for node in nodes {
            match node {
                InlineNode::Run(run) => {
                    if let Some(to) = run.properties.style_ref.and_then(|from| remap.get(&from)) {
                        run.properties.make_mut().style_ref = Some(*to);
                    }
                }
                InlineNode::Hyperlink(link) => inlines(&mut link.inlines, remap),
                _ => {}
            }
        }
    }
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) => {
                if let Some(to) = paragraph
                    .properties
                    .style_ref
                    .and_then(|from| remap.get(&from))
                {
                    paragraph.properties.make_mut().style_ref = Some(*to);
                }
                inlines(&mut paragraph.inlines, remap);
            }
            BlockNode::Table(table) => {
                for row in &mut table.rows {
                    for cell in &mut row.cells {
                        remap_style_refs(&mut cell.blocks, remap);
                    }
                }
            }
            BlockNode::Sdt(sdt) => remap_style_refs(&mut sdt.blocks, remap),
            BlockNode::AltChunk(_) => {}
        }
    }
}

fn build_header_footer_blocks(
    region: &HeaderFooterRegion,
    ids: &mut IdGenerator,
) -> Result<Vec<BlockNode>, OdfError> {
    let mut blocks = Vec::with_capacity(region.paragraphs.len());
    for paragraph in &region.paragraphs {
        let id = ids.next_id().map_err(|_| OdfError::InvalidModel)?;
        let mut inlines = Vec::with_capacity(paragraph.inlines.len());
        for inline in &paragraph.inlines {
            let inline_id = ids.next_id().map_err(|_| OdfError::InvalidModel)?;
            inlines.push(match inline {
                HeaderFooterInline::Text(text) => InlineNode::Run(Run {
                    id: inline_id,
                    properties: RunProperties::default().into(),
                    text: text.clone(),
                }),
                HeaderFooterInline::Tab => InlineNode::Tab(Tab { id: inline_id }),
                HeaderFooterInline::LineBreak => InlineNode::Break(Break {
                    id: inline_id,
                    kind: BreakKind::Line,
                }),
                HeaderFooterInline::Field(kind) => {
                    InlineNode::Field(Box::new(crate::docs::model::v1::Field {
                        id: inline_id,
                        instruction: crate::docs::odf::content::field_instruction(kind),
                        kind: kind.clone(),
                        inlines: Vec::new(),
                        form: None,
                        update: crate::docs::model::v1::FieldUpdateState::default(),
                    }))
                }
            });
        }
        blocks.push(BlockNode::Paragraph(Paragraph {
            id,
            properties: ParagraphProperties::default().into(),
            inlines,
        }));
    }
    Ok(blocks)
}

fn is_reserved_part_name(name: &str) -> bool {
    matches!(name, MIMETYPE_PART | CONTENT_PART | STYLES_PART | META_PART)
        || name.starts_with("META-INF/")
        || name == "/"
        || name.ends_with('/')
}

pub(crate) fn is_unsafe_retained_name(name: &str) -> bool {
    !is_safe_manifest_path(name) || is_reserved_part_name(name) || is_active_content_path(name)
}

pub(crate) fn normalized_part_path(path: &str) -> String {
    let bytes = path.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%'
            && index + 2 < bytes.len()
            && bytes[index + 1].is_ascii_hexdigit()
            && bytes[index + 2].is_ascii_hexdigit()
        {
            out.push(b'%');
            out.push(bytes[index + 1].to_ascii_uppercase());
            out.push(bytes[index + 2].to_ascii_uppercase());
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| path.to_owned())
}

fn validate_manifest(package: &BoundedPackage<'_>, manifest: &Manifest) -> Result<(), OdfError> {
    let root = manifest
        .entries
        .get("/")
        .ok_or(OdfError::ManifestMismatch)?;
    if root.media_type != ODT_MIME {
        return Err(OdfError::ManifestMismatch);
    }
    if let Some(version) = &root.version
        && OdfVersion::parse(version)? != manifest.version
    {
        return Err(OdfError::ManifestMismatch);
    }
    for forbidden in [MIMETYPE_PART, MANIFEST_PART] {
        if manifest.entries.contains_key(forbidden) {
            return Err(OdfError::ManifestMismatch);
        }
    }
    for entry in package.entries() {
        if entry.part_name == MIMETYPE_PART || entry.part_name.starts_with("META-INF/") {
            continue;
        }
        if !manifest.entries.contains_key(&entry.part_name) {
            return Err(OdfError::ManifestMismatch);
        }
    }
    for entry in manifest.entries.values() {
        if !is_safe_manifest_path(&entry.full_path) {
            return Err(OdfError::ManifestMismatch);
        }
        if entry.full_path == "/" || entry.full_path.ends_with('/') {
            continue;
        }
        if !package.contains_part(&entry.full_path) {
            return Err(OdfError::ManifestMismatch);
        }
    }
    if !manifest.entries.contains_key(CONTENT_PART) {
        return Err(OdfError::ManifestMismatch);
    }
    if manifest
        .entries
        .values()
        .any(|entry| is_active_content_media_type(&entry.media_type))
    {
        return Err(OdfError::ActiveContent);
    }
    Ok(())
}

fn is_safe_manifest_path(path: &str) -> bool {
    if path == "/" {
        return true;
    }
    if path.is_empty() || path.starts_with('/') || path.contains(['\\', '\0']) {
        return false;
    }
    let body = path.strip_suffix('/').unwrap_or(path);
    if body.is_empty() {
        return false;
    }
    for (index, segment) in body.split('/').enumerate() {
        if segment.is_empty() || segment == "." || segment == ".." {
            return false;
        }
        if index == 0 {
            let bytes = segment.as_bytes();
            if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
                return false;
            }
        }
        if has_ambiguous_percent_encoding(segment) {
            return false;
        }
    }
    true
}

fn has_ambiguous_percent_encoding(segment: &str) -> bool {
    let bytes = segment.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] != b'%' {
            index += 1;
            continue;
        }
        let Some(high) = bytes.get(index + 1).and_then(|byte| hex_value(*byte)) else {
            return true;
        };
        let Some(low) = bytes.get(index + 2).and_then(|byte| hex_value(*byte)) else {
            return true;
        };
        let value = (high << 4) | low;
        if value == 0
            || value == b'/'
            || value == b'\\'
            || value == b'.'
            || value.is_ascii_alphanumeric()
            || matches!(value, b'-' | b'_' | b'~')
        {
            return true;
        }
        index += 3;
    }
    false
}

const fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn is_active_content_path(part_name: &str) -> bool {
    let lower = part_name.to_ascii_lowercase();
    lower.starts_with("basic/")
        || lower.starts_with("scripts/")
        || lower == "meta-inf/scripts.xml"
        || lower.ends_with("/script-lb.xml")
        || lower.ends_with("/script-lc.xml")
}

fn is_active_content_media_type(media_type: &str) -> bool {
    matches!(
        media_type.to_ascii_lowercase().as_str(),
        "application/vnd.sun.star.basic-library" | "application/x-vnd.sun.star.script"
    )
}
