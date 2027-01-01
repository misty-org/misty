mod css;
mod drawing;
mod import;
mod tabs;
mod writer;

use std::collections::BTreeMap;

use crate::docs::io::{
    AdapterError, CompatibilityEntry, CompatibilityReport, ExportArtifact, ExportMode,
    ExportRequest, FeatureLocation, FormatDescriptor, FormatExporter, FormatId, FormatProfile,
    ModelOutcome, RetentionOutcome, formats,
};
use crate::docs::io::{
    FormatImporter, ImportArtifact, ImportRequest, ProbeRequest, ProbeResult, RecoveryReport,
    SourceEnvelope,
};

pub const HTML_MIME: &str = "text/html";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HtmlLimits {
    pub max_output_bytes: usize,
    pub max_embedded_bytes: usize,
    pub max_nesting_depth: usize,
    pub max_input_bytes: usize,
    pub max_input_nesting_depth: usize,
}

impl HtmlLimits {
    pub const HARD_MAX_OUTPUT_BYTES: usize = 256 * 1024 * 1024;
    pub const HARD_MAX_EMBEDDED_BYTES: usize = 64 * 1024 * 1024;
    pub const HARD_MAX_NESTING_DEPTH: usize = 256;
    pub const HARD_MAX_INPUT_BYTES: usize = 256 * 1024 * 1024;
    pub const HARD_MAX_INPUT_NESTING_DEPTH: usize = 4096;

    fn validate(self) -> Result<(), AdapterError> {
        for (name, value, ceiling) in [
            (
                "html_output_bytes",
                self.max_output_bytes,
                Self::HARD_MAX_OUTPUT_BYTES,
            ),
            (
                "html_embedded_bytes",
                self.max_embedded_bytes,
                Self::HARD_MAX_EMBEDDED_BYTES,
            ),
            (
                "html_nesting_depth",
                self.max_nesting_depth,
                Self::HARD_MAX_NESTING_DEPTH,
            ),
            (
                "html_input_bytes",
                self.max_input_bytes,
                Self::HARD_MAX_INPUT_BYTES,
            ),
            (
                "html_input_nesting_depth",
                self.max_input_nesting_depth,
                Self::HARD_MAX_INPUT_NESTING_DEPTH,
            ),
        ] {
            if value > ceiling {
                return Err(AdapterError::new(format!(
                    "limit {name} value {value} exceeds hard ceiling {ceiling}"
                )));
            }
        }
        Ok(())
    }
}

impl Default for HtmlLimits {
    fn default() -> Self {
        Self {
            max_output_bytes: 64 * 1024 * 1024,
            max_embedded_bytes: 8 * 1024 * 1024,
            max_nesting_depth: 32,
            max_input_bytes: 16 * 1024 * 1024,
            max_input_nesting_depth: 512,
        }
    }
}

#[derive(Clone, Debug)]
pub struct HtmlAdapter {
    descriptor: FormatDescriptor,
    limits: HtmlLimits,
}

impl HtmlAdapter {
    #[must_use]
    pub fn new(limits: HtmlLimits) -> Self {
        Self {
            descriptor: FormatDescriptor {
                id: FormatId::new(formats::HTML).expect("built-in html id is valid"),
                display_name: "Web Page".to_owned(),
                mime_types: vec![HTML_MIME.to_owned()],
                extensions: vec!["html".to_owned(), "htm".to_owned()],
                can_import: true,
                can_export: true,
                exact_if_unchanged: false,
                preserve_when_safe: false,
            },
            limits,
        }
    }
}

impl Default for HtmlAdapter {
    fn default() -> Self {
        Self::new(HtmlLimits::default())
    }
}

#[derive(Debug)]
struct HtmlSourceState;

impl HtmlAdapter {
    fn source<'a>(
        &self,
        bytes: &'a [u8],
    ) -> Result<(std::borrow::Cow<'a, str>, bool), AdapterError> {
        enforce("html_input_bytes", bytes.len(), self.limits.max_input_bytes)?;
        let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
        match std::str::from_utf8(bytes) {
            Ok(text) => Ok((std::borrow::Cow::Borrowed(text), false)),
            Err(_) => Ok((
                std::borrow::Cow::Owned(bytes.iter().map(|&byte| windows_1252(byte)).collect()),
                true,
            )),
        }
    }
}

fn windows_1252(byte: u8) -> char {
    const HIGH: [char; 32] = [
        '\u{20ac}', '\u{fffd}', '\u{201a}', '\u{192}', '\u{201e}', '\u{2026}', '\u{2020}',
        '\u{2021}', '\u{2c6}', '\u{2030}', '\u{160}', '\u{2039}', '\u{152}', '\u{fffd}', '\u{17d}',
        '\u{fffd}', '\u{fffd}', '\u{2018}', '\u{2019}', '\u{201c}', '\u{201d}', '\u{2022}',
        '\u{2013}', '\u{2014}', '\u{2dc}', '\u{2122}', '\u{161}', '\u{203a}', '\u{153}',
        '\u{fffd}', '\u{17e}', '\u{178}',
    ];
    match byte {
        0x80..=0x9f => HIGH[usize::from(byte - 0x80)],
        _ => char::from(byte),
    }
}

impl FormatImporter for HtmlAdapter {
    fn descriptor(&self) -> &FormatDescriptor {
        &self.descriptor
    }

    fn probe(&self, request: ProbeRequest<'_>) -> ProbeResult {
        if self.limits.validate().is_ok() && request.bytes.len() <= self.limits.max_input_bytes {
            ProbeResult::name_only("html.text")
        } else {
            ProbeResult::no_match("html.over-limit")
        }
    }

    fn import(&self, request: ImportRequest<'_>) -> Result<ImportArtifact, AdapterError> {
        self.limits.validate()?;
        let (text, fallback) = self.source(request.bytes)?;
        let (document, resources, mut findings) = import::import_html(
            &text,
            self.limits,
            crate::docs::io::flow_builder::namespace_of(request.bytes),
        )?;
        if fallback {
            findings.record(
                "html.import.decoded_as_windows_1252",
                ModelOutcome::Degraded,
            );
        }
        Ok(ImportArtifact {
            document,
            resources,
            source: SourceEnvelope::new(
                self.descriptor.id.clone(),
                env!("CARGO_PKG_VERSION").to_owned(),
                HtmlSourceState,
            ),
            report: findings.finish(),
            recovery: RecoveryReport::default(),
            format: FormatProfile {
                format: self.descriptor.id.clone(),
                version: Some("html5".to_owned()),
            },
        })
    }
}

impl FormatExporter for HtmlAdapter {
    fn descriptor(&self) -> &FormatDescriptor {
        &self.descriptor
    }

    fn export(&self, request: ExportRequest<'_>) -> Result<ExportArtifact, AdapterError> {
        self.limits.validate()?;
        request
            .document
            .validate()
            .map_err(|error| AdapterError::new(format!("normalized model: {error}")))?;
        if request.mode == ExportMode::ExactIfUnchanged {
            return Err(AdapterError::new(
                "html round-trips through the model, not byte for byte, so there are no \
                 retained source bytes to return exactly; ask for the semantic mode",
            ));
        }

        let (bytes, mut losses) =
            writer::Writer::new(request.document, request.resources, self.limits).write()?;
        if request.source.is_some() {
            losses.record("html.source_envelope", ModelOutcome::Omitted);
        }

        Ok(ExportArtifact {
            bytes,
            report: losses.finish(),
            format: FormatProfile {
                format: self.descriptor.id.clone(),
                version: Some("html5".to_owned()),
            },
            mime_type: HTML_MIME.to_owned(),
            suggested_extension: "html".to_owned(),
        })
    }
}

fn enforce(name: &'static str, observed: usize, allowed: usize) -> Result<(), AdapterError> {
    if observed > allowed {
        return Err(AdapterError::new(format!(
            "limit {name} observed {observed} exceeds allowed {allowed}"
        )));
    }
    Ok(())
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = chunk.get(1).copied().map_or(0, u32::from);
        let b2 = chunk.get(2).copied().map_or(0, u32::from);
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(ALPHABET[((triple >> 18) & 0x3f) as usize] as char);
        out.push(ALPHABET[((triple >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(ALPHABET[((triple >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(ALPHABET[(triple & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn escape_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(character),
        }
    }
    out
}

fn escape_attribute(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(character),
        }
    }
    out
}

#[cfg(test)]
const FEATURES: &[&str] = &[
    "html.alt_chunk",
    "html.anchor_position",
    "html.break_within_paragraph",
    "html.content_control",
    "html.dangling_bookmark",
    "html.dangling_note",
    "html.drawing_line_end",
    "html.document_author",
    "html.embedded_object",
    "html.embedded_object_as_picture",
    "html.field_instruction",
    "html.group_shape",
    "html.header_footer_once",
    "html.math_markup",
    "html.picture_bytes_absent",
    "html.picture_over_embedding_limit",
    "html.range_or_comment_marker",
    "html.section_layout",
    "html.source_envelope",
    "html.symbol_font",
    "html.tab_stop",
    "html.table_float_position",
    "html.text_box",
    "html.watermark",
];

#[derive(Debug, Default)]
struct Losses {
    entries: BTreeMap<&'static str, (u32, ModelOutcome)>,
}

impl Losses {
    fn record(&mut self, feature: &'static str, outcome: ModelOutcome) {
        let count = 1;
        self.entries
            .entry(feature)
            .and_modify(|entry| entry.0 = entry.0.saturating_add(count))
            .or_insert((count, outcome));
    }

    fn finish(self) -> CompatibilityReport {
        let mut report = CompatibilityReport {
            entries: self
                .entries
                .into_iter()
                .map(
                    |(feature, (occurrences, model_outcome))| CompatibilityEntry {
                        feature: feature.to_owned(),
                        occurrences,
                        location: FeatureLocation {
                            local_name: Some(feature.to_owned()),
                            ..FeatureLocation::default()
                        },
                        model_outcome,
                        retention_outcome: RetentionOutcome::NotRetained,
                    },
                )
                .collect(),
        };
        report.sort();
        report
    }
}

#[cfg(test)]
mod tests;
