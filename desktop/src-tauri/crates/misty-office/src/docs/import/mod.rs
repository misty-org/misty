// SPDX-License-Identifier: Apache-2.0

mod body;
mod chart;
mod comments_ext;
mod config;
mod error;
mod font_table;
mod math;
mod media;
mod metadata;
mod noop;
mod numbering;
mod opaque;
mod picture_bullets;
mod properties;
mod recovery;
mod report;
mod retain;
mod settings;
mod styles;
mod tables;
mod theme;
mod vml;
mod vml_map;
mod vml_path;
mod vml_retain;
mod watermark;
mod xml_repair;

pub use config::{ImportConfig, ImportMode};
pub use error::ImportError;
pub use opaque::RetainedTheme;
pub use opaque::{InvalidatedPart, STALE_STYLES_WITH_EFFECTS, STALE_THUMBNAIL};
pub use opaque::{
    RelationshipOwner, RetainedPart, RetainedParts, RetainedRelationship, RetainedRels,
};
pub use recovery::{
    MAX_DETAIL_BYTES, MAX_REPAIRS, PartRole, RecoveryReport, Repair, RepairKind, Severity,
};
pub use report::{
    CompatibilityEntry, CompatibilityReport, Disposition, DispositionViolation, FeatureLocation,
    LedgerId, LedgerRecord, ModelOutcome, PartDisposition, PreservationKind, PreservationLedger,
    RSID_CLASS_FEATURE, RetentionOutcome, WATERMARK_CLASS_FEATURE,
};
pub use retain::RetainedSource;
pub use vml::{
    VmlArrow, VmlDash, VmlGeometry, VmlGroupBox, VmlPathCommand, VmlPict, VmlShapetypes,
    VmlSubpath, VmlWrapSide, parse_vml,
};
pub use vml::{
    VmlColor, VmlDrawing, VmlFill, VmlHorizontalAlign, VmlHr, VmlHrAlign, VmlImageEffects,
    VmlPosition, VmlRelFrame, VmlShapeKind, VmlStroke, VmlTextAnchor, VmlTextPath, VmlTextbox,
    VmlVerticalAlign, VmlWrap, VmlWrapMode, parse_vml_pict,
};

use crate::docs::model::IdGenerator;
use crate::docs::model::v1::{
    BlockNode, Comment, CommentId, DefinitionMap, Definitions, Document, DocumentSettings,
    HeaderFooter, HeaderFooterId, MediaId, Note, NoteId, Paragraph, ParagraphProperties, Person,
};
use crate::docs::ooxml::DocxPackage;

use crate::docs::import::body::EmbeddedRel;
use crate::docs::import::media::MediaSource;
use crate::docs::import::numbering::Numbering;
use crate::docs::import::report::{Reporter, SourceRetention, WholePartDisposition};
use crate::docs::import::styles::Styles;

fn decode_xml_reference(
    reference: &quick_xml::events::BytesRef<'_>,
) -> Result<String, ImportError> {
    let name = reference.decode().map_err(|_| ImportError::MalformedXml)?;
    let mut encoded = String::with_capacity(name.len() + 2);
    encoded.push('&');
    encoded.push_str(&name);
    encoded.push(';');
    Ok(quick_xml::escape::unescape(&encoded)
        .map_err(|_| ImportError::MalformedXml)?
        .into_owned())
}

const EMPTY_MAIN_DOCUMENT: &[u8] = br#"<?xml version="1.0" encoding="UTF-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body/></w:document>"#;

fn recover_part<T>(
    outcome: Result<T, ImportError>,
    reporter: &mut Reporter,
    role: PartRole,
    fallback: impl FnOnce() -> T,
) -> Result<T, ImportError> {
    match outcome {
        Ok(value) => Ok(value),
        Err(error) if reporter.may_recover() && is_damage(&error) => {
            reporter.repair(Repair::in_role(RepairKind::PartUnparsable, role));
            Ok(fallback())
        }
        Err(error) => Err(error),
    }
}

const fn is_damage(error: &ImportError) -> bool {
    match error {
        ImportError::MalformedXml | ImportError::Package(_) => true,
        ImportError::InvalidConfig
        | ImportError::LimitExceeded { .. }
        | ImportError::Model(_)
        | ImportError::Disposition(_) => false,
    }
}

fn repair_part(bytes: &mut Vec<u8>, role: PartRole, repairs: &mut Vec<Repair>) {
    let Some((repaired, found)) = xml_repair::repair(bytes) else {
        return;
    };
    repairs.extend(found.into_iter().map(|repair| Repair {
        role: Some(role),
        ..repair
    }));
    *bytes = repaired;
}

fn recover_read(
    package: &mut DocxPackage<'_>,
    part: &str,
    role: PartRole,
    recover: bool,
    repairs: &mut Vec<Repair>,
) -> Result<Option<Vec<u8>>, ImportError> {
    match package.read_part(part) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if recover => {
            let _ = error;
            repairs.push(Repair::in_part(RepairKind::PartMissing, role, part));
            Ok(None)
        }
        Err(error) => Err(ImportError::Package(error)),
    }
}

fn recover_sources(
    package: &mut DocxPackage<'_>,
    part: &str,
    role: PartRole,
    recover: bool,
    repairs: &mut Vec<Repair>,
) -> Result<Option<PartSources>, ImportError> {
    match resolve_part_sources(package, part) {
        Ok(sources) => Ok(Some(sources)),
        Err(error) if recover && is_damage(&error) => {
            repairs.push(Repair::in_part(RepairKind::PartMissing, role, part));
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Import {
    pub document: Document,
    pub report: CompatibilityReport,
    pub ledger: PreservationLedger,
    pub recovery: RecoveryReport,
    pub retained_source: Option<RetainedSource>,
    pub retained_parts: RetainedParts,
    pub(crate) embedded_part_names: std::collections::BTreeSet<String>,
    pub(crate) chart_parts: Vec<crate::docs::import::chart::ChartPartOutcome>,
}

pub fn import_package(
    package: &mut DocxPackage<'_>,
    config: ImportConfig,
) -> Result<Import, ImportError> {
    let recover = config.recover;
    let mut repairs: Vec<Repair> = Vec::new();

    let main_part = package.main_document_part().to_owned();
    let related_part = |suffix: &str| {
        package
            .main_document_relationships()
            .iter()
            .find(|relationship| relationship.relationship_type.ends_with(suffix))
            .and_then(|relationship| relationship.resolved_part.clone())
    };
    let styles_part = related_part("/styles");
    let numbering_part = related_part("/numbering");
    let font_table_part = related_part("/fontTable");
    let theme_part = related_part("/theme");
    let settings_part = related_part("/settings");
    let footnotes_part = related_part("/footnotes");
    let endnotes_part = related_part("/endnotes");
    let comments_part = related_part("/comments");

    let mut consumed: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    consumed.insert(main_part.clone());
    for part in [
        styles_part.as_ref(),
        numbering_part.as_ref(),
        font_table_part.as_ref(),
        theme_part.as_ref(),
        settings_part.as_ref(),
        footnotes_part.as_ref(),
        endnotes_part.as_ref(),
        comments_part.as_ref(),
    ]
    .into_iter()
    .flatten()
    {
        consumed.insert(part.clone());
    }

    let media_sources: Vec<MediaSource> = package
        .main_document_relationships()
        .iter()
        .filter(|relationship| relationship.relationship_type.ends_with("/image"))
        .filter_map(|relationship| {
            let part = relationship.resolved_part.clone()?;
            let media_type = package
                .content_type(&part)
                .map(str::to_owned)
                .unwrap_or_else(|| "application/octet-stream".to_owned());
            Some(MediaSource {
                relationship_id: relationship.id.clone(),
                media_type,
                part_name: part,
            })
        })
        .collect();
    for source in &media_sources {
        consumed.insert(source.part_name.clone());
    }
    let numbering_images = match numbering_part.as_deref() {
        Some(part) => package
            .part_relationships(part)
            .map_err(ImportError::Package)?
            .into_iter()
            .filter(|rel| rel.relationship_type.ends_with("/image"))
            .filter_map(|rel| {
                let part_name = rel.resolved_part?;
                let media_type = package
                    .content_type(&part_name)
                    .unwrap_or("application/octet-stream")
                    .to_owned();
                Some(MediaSource {
                    relationship_id: rel.id,
                    media_type,
                    part_name,
                })
            })
            .collect::<Vec<_>>(),
        None => Vec::new(),
    };
    for source in &numbering_images {
        consumed.insert(source.part_name.clone());
    }

    if recover {
        let admitted: std::collections::BTreeSet<&str> = package
            .entries()
            .iter()
            .map(|entry| entry.part_name.as_str())
            .collect();
        for source in media_sources.iter().chain(&numbering_images) {
            if !admitted.contains(source.part_name.as_str()) {
                repairs.push(Repair::in_part(
                    RepairKind::PartMissing,
                    PartRole::Media,
                    &source.part_name,
                ));
            }
        }
    }

    let mut document_bytes = match recover_read(
        package,
        &main_part,
        PartRole::MainDocument,
        recover,
        &mut repairs,
    )? {
        Some(bytes) => bytes,
        None => {
            repairs.push(Repair::in_role(
                RepairKind::BodyUnreadable,
                PartRole::MainDocument,
            ));
            EMPTY_MAIN_DOCUMENT.to_vec()
        }
    };
    let styles_bytes = match &styles_part {
        Some(part) => recover_read(package, part, PartRole::Styles, recover, &mut repairs)?,
        None => None,
    };
    let numbering_bytes = match &numbering_part {
        Some(part) => recover_read(package, part, PartRole::Numbering, recover, &mut repairs)?,
        None => None,
    };
    let (font_table_bytes, font_table_rels) = match &font_table_part {
        Some(part) => {
            match recover_read(package, part, PartRole::FontTable, recover, &mut repairs)? {
                None => (None, std::collections::BTreeMap::new()),
                Some(bytes) => {
                    let relationships = match package.part_relationships(part) {
                        Ok(relationships) => relationships,
                        Err(error) if recover => {
                            let _ = error;
                            repairs.push(Repair::in_part(
                                RepairKind::PartUnparsable,
                                PartRole::FontTable,
                                part,
                            ));
                            Vec::new()
                        }
                        Err(error) => return Err(ImportError::Package(error)),
                    };
                    let font_rels: std::collections::BTreeMap<String, String> = relationships
                        .iter()
                        .filter(|relationship| relationship.relationship_type.ends_with("/font"))
                        .filter_map(|relationship| {
                            Some((relationship.id.clone(), relationship.resolved_part.clone()?))
                        })
                        .collect();
                    (Some(bytes), font_rels)
                }
            }
        }
        None => (None, std::collections::BTreeMap::new()),
    };
    for part in font_table_rels.values() {
        consumed.insert(part.clone());
    }
    let theme_bytes = match &theme_part {
        Some(part) => recover_read(package, part, PartRole::Theme, recover, &mut repairs)?,
        None => None,
    };
    let settings_bytes = match &settings_part {
        Some(part) => recover_read(package, part, PartRole::Settings, recover, &mut repairs)?,
        None => None,
    };
    let settings_templates: std::collections::BTreeMap<String, String> = settings_part
        .as_ref()
        .filter(|_| settings_bytes.is_some())
        .and_then(|part| package.part_relationships(part).ok())
        .unwrap_or_default()
        .into_iter()
        .filter(|relationship| {
            relationship
                .relationship_type
                .ends_with("/attachedTemplate")
                && relationship.target_mode == crate::docs::ooxml::TargetMode::External
        })
        .map(|relationship| (relationship.id, relationship.target))
        .collect();
    let mut footnotes = match footnotes_part {
        Some(part) => recover_sources(package, &part, PartRole::Footnotes, recover, &mut repairs)?,
        None => None,
    };
    let mut endnotes = match endnotes_part {
        Some(part) => recover_sources(package, &part, PartRole::Endnotes, recover, &mut repairs)?,
        None => None,
    };
    let mut comments = match comments_part {
        Some(part) => {
            let sources =
                recover_sources(package, &part, PartRole::Comments, recover, &mut repairs)?;
            let extended_part =
                related_or_wellknown(package, "/commentsExtended", "word/commentsExtended.xml");
            let ids_part = related_or_wellknown(package, "/commentsIds", "word/commentsIds.xml");
            let people_part = related_or_wellknown(package, "/people", "word/people.xml");
            for companion in [
                extended_part.as_ref(),
                ids_part.as_ref(),
                people_part.as_ref(),
            ]
            .into_iter()
            .flatten()
            {
                consumed.insert(companion.clone());
            }
            let mut sources = sources;
            if let (Some(sources), Some(companion)) = (sources.as_mut(), extended_part) {
                sources.comments_extended = recover_read(
                    package,
                    &companion,
                    PartRole::Comments,
                    recover,
                    &mut repairs,
                )?;
            }
            if let (Some(sources), Some(companion)) = (sources.as_mut(), ids_part) {
                sources.comments_ids = recover_read(
                    package,
                    &companion,
                    PartRole::Comments,
                    recover,
                    &mut repairs,
                )?;
            }
            if let (Some(sources), Some(companion)) = (sources.as_mut(), people_part) {
                sources.people = recover_read(
                    package,
                    &companion,
                    PartRole::Comments,
                    recover,
                    &mut repairs,
                )?;
            }
            sources
        }
        None => None,
    };
    let header_refs: Vec<(String, String)> = package
        .main_document_relationships()
        .iter()
        .filter(|relationship| relationship.relationship_type.ends_with("/header"))
        .filter_map(|relationship| {
            Some((relationship.id.clone(), relationship.resolved_part.clone()?))
        })
        .collect();
    let footer_refs: Vec<(String, String)> = package
        .main_document_relationships()
        .iter()
        .filter(|relationship| relationship.relationship_type.ends_with("/footer"))
        .filter_map(|relationship| {
            Some((relationship.id.clone(), relationship.resolved_part.clone()?))
        })
        .collect();
    let mut header_parts = Vec::new();
    for (relationship_id, part) in header_refs {
        consumed.insert(part.clone());
        if let Some(sources) =
            recover_sources(package, &part, PartRole::Header, recover, &mut repairs)?
        {
            header_parts.push((relationship_id, sources));
        }
    }
    let mut footer_parts = Vec::new();
    for (relationship_id, part) in footer_refs {
        consumed.insert(part.clone());
        if let Some(sources) =
            recover_sources(package, &part, PartRole::Footer, recover, &mut repairs)?
        {
            footer_parts.push((relationship_id, sources));
        }
    }
    for part in [footnotes.as_ref(), endnotes.as_ref(), comments.as_ref()]
        .into_iter()
        .flatten()
    {
        for image in &part.images {
            consumed.insert(image.part_name.clone());
        }
    }
    for (_, part) in header_parts.iter().chain(footer_parts.iter()) {
        for image in &part.images {
            consumed.insert(image.part_name.clone());
        }
    }
    let hyperlink_rels: std::collections::BTreeMap<String, String> = package
        .main_document_relationships()
        .iter()
        .filter(|relationship| relationship.relationship_type.ends_with("/hyperlink"))
        .filter(|relationship| {
            relationship.target_mode == crate::docs::ooxml::TargetMode::External
                && !relationship.id.is_empty()
        })
        .map(|relationship| (relationship.id.clone(), relationship.target.clone()))
        .collect();

    let embedded_index = embedded_relationships(package.main_document_relationships());

    let mut chart_part_sources: std::collections::BTreeMap<
        String,
        crate::docs::import::chart::ChartPartSource,
    > = std::collections::BTreeMap::new();
    let running_parts = footnotes
        .iter()
        .chain(endnotes.iter())
        .chain(comments.iter())
        .chain(header_parts.iter().map(|(_, part)| part))
        .chain(footer_parts.iter().map(|(_, part)| part));
    let chart_part_names: Vec<String> = embedded_index
        .values()
        .chain(running_parts.flat_map(|part| part.embedded.values()))
        .filter(|rel| rel.relationship_type.ends_with("/chart"))
        .map(|rel| rel.part_name.clone())
        .collect();
    for part_name in chart_part_names {
        if chart_part_sources.contains_key(&part_name) {
            continue;
        }
        let Some(bytes) =
            recover_read(package, &part_name, PartRole::Chart, recover, &mut repairs)?
        else {
            continue;
        };
        let rels = match package.part_relationships(&part_name) {
            Ok(relationships) => relationships,
            Err(error) if recover => {
                let _ = error;
                repairs.push(Repair::in_part(
                    RepairKind::PartUnparsable,
                    PartRole::Chart,
                    &part_name,
                ));
                Vec::new()
            }
            Err(error) => return Err(ImportError::Package(error)),
        }
        .iter()
        .filter(|relationship| !relationship.id.is_empty())
        .filter_map(|relationship| {
            let part = relationship.resolved_part.clone()?;
            Some((
                relationship.id.clone(),
                EmbeddedRel {
                    relationship_type: relationship.relationship_type.clone(),
                    part_name: part,
                },
            ))
        })
        .collect();
        chart_part_sources.insert(
            part_name,
            crate::docs::import::chart::ChartPartSource { bytes, rels },
        );
    }

    if recover {
        match xml_repair::main_document_shape(&document_bytes) {
            xml_repair::MainDocumentShape::Wordprocessing => {}
            xml_repair::MainDocumentShape::NoBody => repairs.push(Repair::in_role(
                RepairKind::BodyMissing,
                PartRole::MainDocument,
            )),
            xml_repair::MainDocumentShape::NotWordprocessing(root) => repairs.push(
                Repair::in_role(RepairKind::NotWordprocessingMl, PartRole::MainDocument)
                    .with_detail(&format!("its root element is <{root}>")),
            ),
            xml_repair::MainDocumentShape::Empty => repairs.push(Repair::in_role(
                RepairKind::BodyUnreadable,
                PartRole::MainDocument,
            )),
        }
    }

    let retain_theme = theme_part.as_ref().is_some_and(|part| {
        let rels = relationship_part_name(part);
        !package
            .entries()
            .iter()
            .any(|entry| entry.part_name == rels)
    });
    let part_names = DefinitionPartNames {
        main: Some(&main_part),
        styles: styles_part.as_deref(),
        numbering: numbering_part.as_deref(),
        numbering_images: Some(&numbering_images),
        font_table: font_table_part.as_deref(),
        theme: theme_part.as_deref(),
        settings: settings_part.as_deref(),
        settings_templates: Some(&settings_templates),
        retain_theme,
    };
    let mut import = match import_with_named_sources(
        &document_bytes,
        styles_bytes.as_deref(),
        numbering_bytes.as_deref(),
        font_table_bytes.as_deref(),
        &font_table_rels,
        theme_bytes.as_deref(),
        settings_bytes.as_deref(),
        footnotes.as_ref(),
        endnotes.as_ref(),
        &header_parts,
        &footer_parts,
        comments.as_ref(),
        &media_sources,
        &hyperlink_rels,
        &embedded_index,
        &chart_part_sources,
        part_names,
        ImportConfig {
            recover: false,
            ..config
        },
    ) {
        Ok(import) => import,
        Err(error) if recover && is_damage(&error) => {
            repair_part(&mut document_bytes, PartRole::MainDocument, &mut repairs);
            if let Some(part) = footnotes.as_mut() {
                repair_part(&mut part.xml, PartRole::Footnotes, &mut repairs);
            }
            if let Some(part) = endnotes.as_mut() {
                repair_part(&mut part.xml, PartRole::Endnotes, &mut repairs);
            }
            if let Some(part) = comments.as_mut() {
                repair_part(&mut part.xml, PartRole::Comments, &mut repairs);
            }
            for (_, part) in &mut header_parts {
                repair_part(&mut part.xml, PartRole::Header, &mut repairs);
            }
            for (_, part) in &mut footer_parts {
                repair_part(&mut part.xml, PartRole::Footer, &mut repairs);
            }
            match import_with_named_sources(
                &document_bytes,
                styles_bytes.as_deref(),
                numbering_bytes.as_deref(),
                font_table_bytes.as_deref(),
                &font_table_rels,
                theme_bytes.as_deref(),
                settings_bytes.as_deref(),
                footnotes.as_ref(),
                endnotes.as_ref(),
                &header_parts,
                &footer_parts,
                comments.as_ref(),
                &media_sources,
                &hyperlink_rels,
                &embedded_index,
                &chart_part_sources,
                part_names,
                config,
            ) {
                Ok(import) => import,
                Err(inner) if is_damage(&inner) => {
                    repairs.push(Repair::in_role(
                        RepairKind::BodyUnreadable,
                        PartRole::MainDocument,
                    ));
                    document_bytes = EMPTY_MAIN_DOCUMENT.to_vec();
                    import_with_named_sources(
                        &document_bytes,
                        styles_bytes.as_deref(),
                        numbering_bytes.as_deref(),
                        font_table_bytes.as_deref(),
                        &font_table_rels,
                        theme_bytes.as_deref(),
                        settings_bytes.as_deref(),
                        footnotes.as_ref(),
                        endnotes.as_ref(),
                        &header_parts,
                        &footer_parts,
                        comments.as_ref(),
                        &media_sources,
                        &hyperlink_rels,
                        &embedded_index,
                        &chart_part_sources,
                        part_names,
                        config,
                    )?
                }
                Err(inner) => return Err(inner),
            }
        }
        Err(error) => return Err(error),
    };

    if let Some(retained) = import.retained_source.as_mut() {
        let names: Vec<String> = package
            .entries()
            .iter()
            .map(|entry| entry.part_name.clone())
            .collect();
        let mut total = 0_usize;
        for name in names {
            let Some(bytes) = recover_read(
                package,
                &name,
                PartRole::RetainedPart,
                recover,
                &mut repairs,
            )?
            else {
                continue;
            };
            total = total.saturating_add(bytes.len());
            if total > config.max_text_bytes {
                return Err(ImportError::LimitExceeded {
                    limit: "retained_bytes",
                });
            }
            retained.parts.insert(name, bytes);
        }
        import.ledger.restate_source_snapshot(total);
    }

    let (sources, docprop_parts) = discover_docprops(package, recover, &mut repairs)?;
    for part in docprop_parts {
        consumed.insert(part);
    }
    if !sources.is_empty() {
        let retention = match config.mode {
            ImportMode::Retention => SourceRetention::Snapshot,
            ImportMode::Semantic => SourceRetention::Regenerated,
        };
        let mut reporter = if recover {
            Reporter::recovering(retention)
        } else {
            Reporter::new(retention)
        };
        let parsed = recover_part(
            metadata::parse(&sources, config, &mut reporter),
            &mut reporter,
            PartRole::DocumentProperties,
            || None,
        )?;
        if let Some(properties) = parsed {
            import.document = import
                .document
                .with_properties(properties)
                .map_err(ImportError::Model)?;
        }
        repairs.extend(reporter.take_repairs());
        let docprops = reporter.into_report(&mut import.ledger);
        import.report.merge(docprops);
    }

    let projected_chart_parts: std::collections::BTreeSet<String> = import
        .chart_parts
        .iter()
        .filter(|outcome| outcome.projected)
        .map(|outcome| outcome.part_name.clone())
        .collect();
    let (retained_parts, dispositions) = build_retained_parts(
        package,
        &consumed,
        &import.embedded_part_names,
        &projected_chart_parts,
        config,
        &mut import.ledger,
    )?;
    import.retained_parts = retained_parts;
    if let (Some(part), Some(bytes)) = (theme_part.as_deref(), theme_bytes)
        && import.ledger.opaque_part_record(part).is_some()
    {
        let definitions = import.document.definitions();
        import.retained_parts.theme = Some(RetainedTheme {
            part_name: part.to_owned(),
            bytes,
            font_scheme: definitions.font_scheme.clone(),
            color_scheme: definitions.color_scheme.clone(),
            format_scheme: definitions.format_scheme.clone(),
            format_scheme_xml: definitions.format_scheme_xml.clone(),
            unmodeled: import
                .report
                .entries
                .iter()
                .filter(|entry| entry.location.part_name.as_deref() == Some(part))
                .cloned()
                .collect(),
        });
    }
    let chart_constructs = chart_construct_dispositions(&import.chart_parts, &import.ledger);
    import.report.add_part_dispositions(dispositions);
    import.report.add_chart_constructs(chart_constructs);
    import
        .report
        .validate(&import.ledger)
        .map_err(ImportError::Disposition)?;
    import
        .recovery
        .absorb(RecoveryReport::from_repairs(repairs));

    Ok(import)
}

fn build_retained_parts(
    package: &mut DocxPackage<'_>,
    consumed: &std::collections::BTreeSet<String>,
    embedded_part_names: &std::collections::BTreeSet<String>,
    projected_chart_parts: &std::collections::BTreeSet<String>,
    config: ImportConfig,
    ledger: &mut PreservationLedger,
) -> Result<(RetainedParts, Vec<WholePartDisposition>), ImportError> {
    let admitted: std::collections::BTreeSet<String> = package
        .entries()
        .iter()
        .map(|entry| entry.part_name.clone())
        .collect();
    let unconsumed: Vec<String> = package
        .entries()
        .iter()
        .map(|entry| entry.part_name.clone())
        .filter(|name| !is_package_plumbing(name) && !consumed.contains(name))
        .collect();

    let preserved_names: std::collections::BTreeSet<String> = unconsumed
        .iter()
        .filter(|name| !opaque::is_signature_part(name, package.content_type(name)))
        .filter(|name| !embedded_part_names.contains(name.as_str()))
        .cloned()
        .collect();

    let mut parts = Vec::new();
    let mut dispositions = Vec::new();
    let mut total = 0_usize;
    for name in &unconsumed {
        let content_type = package.content_type(name).map(str::to_owned);
        let is_signature = opaque::is_signature_part(name, content_type.as_deref());
        let part = PartDisposition {
            part_name: name.clone(),
            content_type: content_type.clone(),
            kind: None,
        };
        if is_signature {
            let (disposition, ledger_id) = match ledger.source_snapshot() {
                Some(snapshot) => (Disposition::OmittedPreserved, Some(snapshot)),
                None => (Disposition::OmittedBlocked, None),
            };
            dispositions.push((part, disposition, ledger_id));
            continue;
        }
        let bytes = package.read_part(name).map_err(ImportError::Package)?;
        let rels_name = relationship_part_name(name);
        let rels = if admitted.contains(&rels_name) {
            let rels_bytes = package
                .read_part(&rels_name)
                .map_err(ImportError::Package)?;
            Some(RetainedRels {
                part_name: rels_name,
                bytes: rels_bytes,
            })
        } else {
            None
        };
        total = total
            .saturating_add(bytes.len())
            .saturating_add(rels.as_ref().map_or(0, |rels| rels.bytes.len()));
        if total > config.max_text_bytes {
            return Err(ImportError::LimitExceeded {
                limit: "retained_bytes",
            });
        }
        let retained_bytes = bytes
            .len()
            .saturating_add(rels.as_ref().map_or(0, |rels| rels.bytes.len()));
        let ledger_id = ledger.record_opaque_part(name, retained_bytes);
        if !projected_chart_parts.contains(name) {
            let part = PartDisposition {
                kind: opaque::custom_xml_kind(name, &bytes),
                ..part
            };
            dispositions.push((part, Disposition::OmittedPreserved, Some(ledger_id)));
        }
        parts.push(RetainedPart {
            part_name: name.clone(),
            content_type,
            bytes,
            rels,
        });
    }

    let mut relationships = Vec::new();
    let root_rels = match package.part_relationships("") {
        Ok(relationships) => relationships,
        Err(error) if config.recover => {
            let _ = error;
            Vec::new()
        }
        Err(error) => return Err(ImportError::Package(error)),
    };
    collect_referencing_rels(
        &root_rels,
        opaque::RelationshipOwner::Root,
        &preserved_names,
        &mut relationships,
    );
    let document_rels: Vec<crate::docs::ooxml::DocumentRelationship> =
        package.main_document_relationships().to_vec();
    collect_referencing_rels(
        &document_rels,
        opaque::RelationshipOwner::Document,
        &preserved_names,
        &mut relationships,
    );
    relationships.sort_by(|left, right| {
        (
            owner_rank(left.owner),
            &left.relationship_type,
            &left.target,
        )
            .cmp(&(
                owner_rank(right.owner),
                &right.relationship_type,
                &right.target,
            ))
    });

    Ok((
        RetainedParts {
            parts,
            relationships,
            theme: None,
        },
        dispositions,
    ))
}

fn chart_construct_dispositions(
    outcomes: &[crate::docs::import::chart::ChartPartOutcome],
    ledger: &PreservationLedger,
) -> Vec<(PartDisposition, String, Disposition, Option<LedgerId>)> {
    let mut entries = Vec::new();
    for outcome in outcomes {
        let ledger_id = ledger.opaque_part_record(&outcome.part_name);
        let (degraded, omitted) = match ledger_id {
            Some(_) => (
                Disposition::DegradedPreserved,
                Disposition::OmittedPreserved,
            ),
            None => (
                Disposition::DegradedNotRetained,
                Disposition::OmittedNotRetained,
            ),
        };
        let part = || PartDisposition {
            part_name: outcome.part_name.clone(),
            content_type: None,
            kind: None,
        };
        if !outcome.projected {
            if let Some(family) = &outcome.out_of_scope_family {
                entries.push((part(), family.clone(), omitted, ledger_id));
            }
            continue;
        }
        for construct in &outcome.unconsumed {
            entries.push((part(), construct.clone(), degraded, ledger_id));
        }
    }
    entries
}

fn collect_referencing_rels(
    relationships: &[crate::docs::ooxml::DocumentRelationship],
    owner: opaque::RelationshipOwner,
    preserved_names: &std::collections::BTreeSet<String>,
    out: &mut Vec<RetainedRelationship>,
) {
    for relationship in relationships {
        if opaque::is_signature_relationship(&relationship.relationship_type) {
            continue;
        }
        let Some(resolved) = &relationship.resolved_part else {
            continue;
        };
        if preserved_names.contains(resolved) {
            out.push(RetainedRelationship {
                owner,
                relationship_type: relationship.relationship_type.clone(),
                target: relationship.target.clone(),
                external: relationship.target_mode == crate::docs::ooxml::TargetMode::External,
            });
        }
    }
}

const fn owner_rank(owner: opaque::RelationshipOwner) -> u8 {
    match owner {
        opaque::RelationshipOwner::Root => 0,
        opaque::RelationshipOwner::Document => 1,
    }
}

fn relationship_part_name(part_name: &str) -> String {
    match part_name.rsplit_once('/') {
        Some((directory, file)) => format!("{directory}/_rels/{file}.rels"),
        None => format!("_rels/{part_name}.rels"),
    }
}

fn is_package_plumbing(part_name: &str) -> bool {
    part_name == "[Content_Types].xml"
        || part_name.starts_with("_rels/")
        || part_name.contains("/_rels/")
}

fn is_embedded_object_rel(relationship_type: &str) -> bool {
    matches!(
        relationship_type.rsplit('/').next(),
        Some(
            "chart"
                | "diagramData"
                | "diagramLayout"
                | "diagramQuickStyle"
                | "diagramColors"
                | "oleObject"
                | "package"
        )
    )
}

fn is_alt_chunk_rel(relationship_type: &str) -> bool {
    matches!(relationship_type.rsplit('/').next(), Some("aFChunk"))
}

fn discover_docprops(
    package: &mut DocxPackage<'_>,
    recover: bool,
    repairs: &mut Vec<Repair>,
) -> Result<(metadata::DocPropsSources, Vec<String>), ImportError> {
    let root_relationships = match package.part_relationships("") {
        Ok(relationships) => relationships,
        Err(error) if recover => {
            let _ = error;
            repairs.push(Repair::in_part(
                RepairKind::PartUnparsable,
                PartRole::DocumentProperties,
                "_rels/.rels",
            ));
            Vec::new()
        }
        Err(error) => return Err(ImportError::Package(error)),
    };
    let admitted: std::collections::BTreeSet<String> = package
        .entries()
        .iter()
        .map(|entry| entry.part_name.clone())
        .collect();
    let resolve = |suffix: &str, fallback: &str| -> Option<String> {
        root_relationships
            .iter()
            .find(|relationship| relationship.relationship_type.ends_with(suffix))
            .and_then(|relationship| relationship.resolved_part.clone())
            .or_else(|| admitted.contains(fallback).then(|| fallback.to_owned()))
            .filter(|part| admitted.contains(part))
    };
    let core_part = resolve("/core-properties", "docProps/core.xml");
    let app_part = resolve("/extended-properties", "docProps/app.xml");
    let custom_part = resolve("/custom-properties", "docProps/custom.xml");
    let mut consumed = Vec::new();
    let mut sources = metadata::DocPropsSources::default();
    for (part, slot) in [
        (core_part, &mut sources.core),
        (app_part, &mut sources.app),
        (custom_part, &mut sources.custom),
    ] {
        if let Some(part) = part {
            *slot = recover_read(
                package,
                &part,
                PartRole::DocumentProperties,
                recover,
                repairs,
            )?;
            consumed.push(part);
        }
    }
    Ok((sources, consumed))
}

pub fn import_main_document_xml(xml: &[u8], config: ImportConfig) -> Result<Import, ImportError> {
    import_with_sources(
        xml,
        None,
        None,
        None,
        &std::collections::BTreeMap::new(),
        None,
        None,
        None,
        None,
        &[],
        &[],
        None,
        &[],
        &std::collections::BTreeMap::new(),
        &std::collections::BTreeMap::new(),
        &std::collections::BTreeMap::new(),
        config,
    )
}

fn related_or_wellknown(package: &DocxPackage<'_>, suffix: &str, fallback: &str) -> Option<String> {
    let admitted = |name: &str| {
        package
            .entries()
            .iter()
            .any(|entry| entry.part_name == name)
    };
    package
        .main_document_relationships()
        .iter()
        .find(|relationship| relationship.relationship_type.ends_with(suffix))
        .and_then(|relationship| relationship.resolved_part.clone())
        .or_else(|| admitted(fallback).then(|| fallback.to_owned()))
        .filter(|part| admitted(part))
}

fn embedded_relationships(
    relationships: &[crate::docs::ooxml::DocumentRelationship],
) -> std::collections::BTreeMap<String, EmbeddedRel> {
    relationships
        .iter()
        .filter(|relationship| {
            is_embedded_object_rel(&relationship.relationship_type)
                || is_alt_chunk_rel(&relationship.relationship_type)
        })
        .filter(|relationship| !relationship.id.is_empty())
        .filter_map(|relationship| {
            let part = relationship.resolved_part.clone()?;
            Some((
                relationship.id.clone(),
                EmbeddedRel {
                    relationship_type: relationship.relationship_type.clone(),
                    part_name: part,
                },
            ))
        })
        .collect()
}

fn resolve_part_sources(
    package: &mut DocxPackage<'_>,
    part_name: &str,
) -> Result<PartSources, ImportError> {
    let xml = package.read_part(part_name).map_err(ImportError::Package)?;
    let relationships = package
        .part_relationships(part_name)
        .map_err(ImportError::Package)?;
    let mut images = Vec::new();
    for relationship in &relationships {
        if relationship.relationship_type.ends_with("/image")
            && let Some(part) = relationship.resolved_part.clone()
        {
            let media_type = package
                .content_type(&part)
                .map(str::to_owned)
                .unwrap_or_else(|| "application/octet-stream".to_owned());
            images.push(MediaSource {
                relationship_id: relationship.id.clone(),
                media_type,
                part_name: part,
            });
        }
    }
    let hyperlinks = relationships
        .iter()
        .filter(|relationship| relationship.relationship_type.ends_with("/hyperlink"))
        .filter(|relationship| {
            relationship.target_mode == crate::docs::ooxml::TargetMode::External
                && !relationship.id.is_empty()
        })
        .map(|relationship| (relationship.id.clone(), relationship.target.clone()))
        .collect();
    let embedded = embedded_relationships(&relationships);
    Ok(PartSources {
        part_name: Some(part_name.to_owned()),
        xml,
        images,
        hyperlinks,
        embedded,
        ..PartSources::default()
    })
}

type BuiltNotes = (
    DefinitionMap<NoteId, Note>,
    std::collections::BTreeMap<String, NoteId>,
);

#[allow(clippy::too_many_arguments)]
fn build_notes(
    part: Option<&PartSources>,
    container: &'static [u8],
    shared: &SharedTables<'_>,
    media: &mut DefinitionMap<MediaId, crate::docs::model::v1::MediaReference>,
    parsed_defs: &mut body::ParsedDefinitions,
    embedded_part_names: &mut std::collections::BTreeSet<String>,
    ids: &mut IdGenerator,
    reporter: &mut Reporter,
    config: ImportConfig,
) -> Result<BuiltNotes, ImportError> {
    let mut map = DefinitionMap::default();
    let mut index = std::collections::BTreeMap::new();
    if let Some(part) = part {
        reporter.set_part(part.part_name.as_deref());
        let media_index = media::build_into(&part.images, media, ids, reporter)?;
        let parsed = body::parse_notes(
            &part.xml,
            ids,
            reporter,
            &shared.running_part(&media_index, part),
            parsed_defs,
            container,
            config,
        )?;
        embedded_part_names.extend(parsed.embedded_part_names);
        for (source_id, note_id, blocks) in parsed.notes {
            index.insert(source_id, note_id);
            map.insert(note_id, Note { blocks });
        }
    }
    Ok((map, index))
}

type BuiltComments = (
    DefinitionMap<CommentId, Comment>,
    std::collections::BTreeMap<String, CommentId>,
    Vec<Person>,
);

#[allow(clippy::too_many_arguments)]
fn build_comments(
    part: Option<&PartSources>,
    shared: &SharedTables<'_>,
    media: &mut DefinitionMap<MediaId, crate::docs::model::v1::MediaReference>,
    parsed_defs: &mut body::ParsedDefinitions,
    embedded_part_names: &mut std::collections::BTreeSet<String>,
    ids: &mut IdGenerator,
    reporter: &mut Reporter,
    config: ImportConfig,
) -> Result<BuiltComments, ImportError> {
    let mut map = DefinitionMap::default();
    let mut index = std::collections::BTreeMap::new();
    let mut people = Vec::new();
    if let Some(part) = part {
        reporter.set_part(part.part_name.as_deref());
        let media_index = media::build_into(&part.images, media, ids, reporter)?;
        let parsed = body::parse_comments(
            &part.xml,
            ids,
            reporter,
            &shared.running_part(&media_index, part),
            parsed_defs,
            config,
        )?;
        embedded_part_names.extend(parsed.embedded_part_names);
        let comments = parsed.comments;
        let para_ids = comments_ext::scan_comment_para_ids(&part.xml, config)?;
        let extended = match &part.comments_extended {
            Some(xml) => comments_ext::parse_comments_extended(xml, reporter, config)?,
            None => std::collections::BTreeMap::new(),
        };
        let durable = match &part.comments_ids {
            Some(xml) => comments_ext::parse_comments_ids(xml, reporter, config)?,
            None => std::collections::BTreeMap::new(),
        };
        if let Some(xml) = &part.people {
            people = comments_ext::parse_people(xml, reporter, config)?;
        }
        for (source_id, comment_id, mut comment) in comments {
            if let Some(para_id) = para_ids.get(&source_id) {
                if let Some(entry) = extended.get(para_id) {
                    comment.parent_para_id = entry.parent_para_id.clone();
                    comment.done = entry.done;
                }
                if let Some(durable_id) = durable.get(para_id) {
                    comment.durable_id = Some(durable_id.clone());
                }
                comment.para_id = Some(para_id.clone());
            }
            if let Some(author) = &comment.author
                && people.iter().any(|person| &person.author == author)
            {
                comment.person = Some(author.clone());
            }
            index.insert(source_id, comment_id);
            map.insert(comment_id, comment);
        }
    }
    Ok((map, index, people))
}

type BuiltHeaderFooters = (
    DefinitionMap<HeaderFooterId, HeaderFooter>,
    std::collections::BTreeMap<String, HeaderFooterId>,
    std::collections::BTreeMap<HeaderFooterId, crate::docs::model::v1::Watermark>,
);

#[allow(clippy::too_many_arguments)]
fn build_header_footers(
    parts: &[(String, PartSources)],
    root: &'static [u8],
    shared: &SharedTables<'_>,
    media: &mut DefinitionMap<MediaId, crate::docs::model::v1::MediaReference>,
    parsed_defs: &mut body::ParsedDefinitions,
    embedded_part_names: &mut std::collections::BTreeSet<String>,
    ids: &mut IdGenerator,
    reporter: &mut Reporter,
    config: ImportConfig,
) -> Result<BuiltHeaderFooters, ImportError> {
    let mut map = DefinitionMap::default();
    let mut index = std::collections::BTreeMap::new();
    let mut watermarks = std::collections::BTreeMap::new();
    for (relationship_id, part) in parts {
        let node = ids
            .next_id()
            .map_err(|_| ImportError::LimitExceeded { limit: "node_ids" })?;
        let hf_id = HeaderFooterId::new(node);
        reporter.set_part(part.part_name.as_deref());
        let media_index = media::build_into(&part.images, media, ids, reporter)?;
        let parsed = body::parse_header_footer(
            &part.xml,
            ids,
            reporter,
            &shared.running_part(&media_index, part),
            parsed_defs,
            root,
            config,
        )?;
        embedded_part_names.extend(parsed.embedded_part_names);
        index.insert(relationship_id.clone(), hf_id);
        if let Some(watermark) = parsed.watermark {
            watermarks.insert(hf_id, watermark);
        }
        map.insert(
            hf_id,
            HeaderFooter {
                blocks: parsed.blocks,
            },
        );
    }
    Ok((map, index, watermarks))
}

#[derive(Default)]
pub(crate) struct PartSources {
    pub part_name: Option<String>,
    pub xml: Vec<u8>,
    pub images: Vec<MediaSource>,
    pub hyperlinks: std::collections::BTreeMap<String, String>,
    pub embedded: std::collections::BTreeMap<String, EmbeddedRel>,
    pub comments_extended: Option<Vec<u8>>,
    pub comments_ids: Option<Vec<u8>>,
    pub people: Option<Vec<u8>>,
}

struct SharedTables<'a> {
    styles: &'a Styles,
    numbering: &'a Numbering,
    color_scheme: Option<&'a crate::docs::model::v1::ColorScheme>,
}

impl<'a> SharedTables<'a> {
    fn running_part<'b>(
        &self,
        media_index: &'b std::collections::BTreeMap<String, MediaId>,
        part: &'b PartSources,
    ) -> body::RunningPartInputs<'b>
    where
        'a: 'b,
    {
        body::RunningPartInputs {
            styles: self.styles,
            numbering: self.numbering,
            color_scheme: self.color_scheme,
            media_index,
            hyperlink_rels: &part.hyperlinks,
            embedded_index: &part.embedded,
        }
    }
}

static NO_TEMPLATES: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();

#[derive(Clone, Copy, Default)]
pub(crate) struct DefinitionPartNames<'a> {
    pub main: Option<&'a str>,
    pub styles: Option<&'a str>,
    pub numbering: Option<&'a str>,
    pub numbering_images: Option<&'a [MediaSource]>,
    pub font_table: Option<&'a str>,
    pub theme: Option<&'a str>,
    pub settings: Option<&'a str>,
    pub settings_templates: Option<&'a std::collections::BTreeMap<String, String>>,
    pub retain_theme: bool,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn import_with_sources(
    document_xml: &[u8],
    styles_xml: Option<&[u8]>,
    numbering_xml: Option<&[u8]>,
    font_table_xml: Option<&[u8]>,
    font_table_rels: &std::collections::BTreeMap<String, String>,
    theme_xml: Option<&[u8]>,
    settings_xml: Option<&[u8]>,
    footnotes: Option<&PartSources>,
    endnotes: Option<&PartSources>,
    header_parts: &[(String, PartSources)],
    footer_parts: &[(String, PartSources)],
    comments: Option<&PartSources>,
    media_sources: &[MediaSource],
    hyperlink_rels: &std::collections::BTreeMap<String, String>,
    embedded_index: &std::collections::BTreeMap<String, EmbeddedRel>,
    chart_parts: &std::collections::BTreeMap<String, crate::docs::import::chart::ChartPartSource>,
    config: ImportConfig,
) -> Result<Import, ImportError> {
    import_with_named_sources(
        document_xml,
        styles_xml,
        numbering_xml,
        font_table_xml,
        font_table_rels,
        theme_xml,
        settings_xml,
        footnotes,
        endnotes,
        header_parts,
        footer_parts,
        comments,
        media_sources,
        hyperlink_rels,
        embedded_index,
        chart_parts,
        DefinitionPartNames::default(),
        config,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn import_with_named_sources(
    document_xml: &[u8],
    styles_xml: Option<&[u8]>,
    numbering_xml: Option<&[u8]>,
    font_table_xml: Option<&[u8]>,
    font_table_rels: &std::collections::BTreeMap<String, String>,
    theme_xml: Option<&[u8]>,
    settings_xml: Option<&[u8]>,
    footnotes: Option<&PartSources>,
    endnotes: Option<&PartSources>,
    header_parts: &[(String, PartSources)],
    footer_parts: &[(String, PartSources)],
    comments: Option<&PartSources>,
    media_sources: &[MediaSource],
    hyperlink_rels: &std::collections::BTreeMap<String, String>,
    embedded_index: &std::collections::BTreeMap<String, EmbeddedRel>,
    chart_parts: &std::collections::BTreeMap<String, crate::docs::import::chart::ChartPartSource>,
    names: DefinitionPartNames<'_>,
    config: ImportConfig,
) -> Result<Import, ImportError> {
    config.validate()?;

    let retained_source = match config.mode {
        ImportMode::Retention => {
            if document_xml.len() > config.max_text_bytes {
                return Err(ImportError::LimitExceeded {
                    limit: "retained_bytes",
                });
            }
            Some(RetainedSource {
                main_document: document_xml.to_vec(),
                parts: std::collections::BTreeMap::new(),
            })
        }
        ImportMode::Semantic => None,
    };
    let (source_retention, mut ledger) = match retained_source.as_ref() {
        Some(retained) => (
            SourceRetention::Snapshot,
            PreservationLedger::with_source_snapshot(retained.main_document.len()),
        ),
        None => (SourceRetention::Regenerated, PreservationLedger::default()),
    };

    let mut ids = IdGenerator::new(config.id_namespace);
    let document_id = ids
        .next_id()
        .map_err(|_| ImportError::LimitExceeded { limit: "node_ids" })?;
    let mut reporter = if config.recover {
        Reporter::recovering(source_retention)
    } else {
        Reporter::new(source_retention)
    };

    reporter.set_part(names.styles);
    let styles = match styles_xml {
        Some(xml) => recover_part(
            styles::parse(xml, &mut ids, &mut reporter, config),
            &mut reporter,
            PartRole::Styles,
            Styles::default,
        )?,
        None => Styles::default(),
    };
    reporter.set_part(names.numbering);
    let mut media = DefinitionMap::default();
    let picture_media = media::build_into(
        names.numbering_images.unwrap_or(&[]),
        &mut media,
        &mut ids,
        &mut reporter,
    )?;
    let picture_bullets = match numbering_xml {
        Some(xml) => recover_part(
            picture_bullets::parse(xml, &picture_media, config, &mut reporter),
            &mut reporter,
            PartRole::Numbering,
            std::collections::BTreeMap::new,
        )?,
        None => std::collections::BTreeMap::new(),
    };
    let numbering = match numbering_xml {
        Some(xml) => recover_part(
            numbering::parse(
                xml,
                &mut ids,
                &mut reporter,
                config,
                &styles,
                &picture_bullets,
            ),
            &mut reporter,
            PartRole::Numbering,
            Numbering::default,
        )?,
        None => Numbering::default(),
    };
    let mut styles = styles;
    reporter.set_part(names.styles);
    styles.resolve_numbering(&numbering, &mut reporter);
    reporter.set_part(names.font_table);
    let font_table = match font_table_xml {
        Some(xml) => recover_part(
            font_table::parse(xml, font_table_rels, config, &mut reporter),
            &mut reporter,
            PartRole::FontTable,
            Vec::new,
        )?,
        None => Vec::new(),
    };
    reporter.set_part(names.theme);
    let theme = match theme_xml {
        Some(xml) => {
            let parsed = theme::parse(xml, &mut reporter, config);
            if parsed.is_ok()
                && names.retain_theme
                && let Some(part) = names.theme
            {
                let record = ledger.record_opaque_part(part, xml.len());
                reporter.retain_part(part, record);
            }
            recover_part(
                parsed,
                &mut reporter,
                PartRole::Theme,
                theme::ParsedTheme::default,
            )?
        }
        None => theme::ParsedTheme::default(),
    };
    reporter.set_part(names.settings);
    let settings = match settings_xml {
        Some(xml) => recover_part(
            settings::parse(
                xml,
                names.settings_templates.unwrap_or(&NO_TEMPLATES),
                &mut reporter,
                config,
            ),
            &mut reporter,
            PartRole::Settings,
            DocumentSettings::default,
        )?,
        None => DocumentSettings::default(),
    };
    reporter.set_part(names.main);
    let media_index = media::build_into(media_sources, &mut media, &mut ids, &mut reporter)?;

    let mut parsed_defs = body::ParsedDefinitions::new();
    let mut embedded_part_names = std::collections::BTreeSet::new();
    let shared = SharedTables {
        styles: &styles,
        numbering: &numbering,
        color_scheme: theme.color_scheme.as_ref(),
    };

    let (footnotes_map, footnote_ids) = build_notes(
        footnotes,
        b"footnote",
        &shared,
        &mut media,
        &mut parsed_defs,
        &mut embedded_part_names,
        &mut ids,
        &mut reporter,
        config,
    )?;
    let (endnotes_map, endnote_ids) = build_notes(
        endnotes,
        b"endnote",
        &shared,
        &mut media,
        &mut parsed_defs,
        &mut embedded_part_names,
        &mut ids,
        &mut reporter,
        config,
    )?;
    let (headers, header_ids, header_watermarks) = build_header_footers(
        header_parts,
        b"hdr",
        &shared,
        &mut media,
        &mut parsed_defs,
        &mut embedded_part_names,
        &mut ids,
        &mut reporter,
        config,
    )?;
    let (footers, footer_ids, _) = build_header_footers(
        footer_parts,
        b"ftr",
        &shared,
        &mut media,
        &mut parsed_defs,
        &mut embedded_part_names,
        &mut ids,
        &mut reporter,
        config,
    )?;
    let (comments_map, comment_ids, people) = build_comments(
        comments,
        &shared,
        &mut media,
        &mut parsed_defs,
        &mut embedded_part_names,
        &mut ids,
        &mut reporter,
        config,
    )?;

    reporter.set_part(names.main);
    let body::BodyParse {
        blocks: mut body,
        mut sections,
        embedded_part_names: body_embedded_part_names,
        page_background,
    } = body::parse(
        document_xml,
        &mut ids,
        &mut reporter,
        body::ParseInputs {
            styles: &styles,
            numbering: &numbering,
            media_index: &media_index,
            hyperlink_rels,
            embedded_index,
            footnote_ids: &footnote_ids,
            endnote_ids: &endnote_ids,
            header_ids: &header_ids,
            footer_ids: &footer_ids,
            comment_ids: &comment_ids,
            color_scheme: theme.color_scheme.as_ref(),
        },
        &mut parsed_defs,
        config,
    )?;
    reporter.set_part(None);
    watermark::lift_header_watermarks(&mut sections, &header_watermarks);
    embedded_part_names.extend(body_embedded_part_names);

    let chart_containers = std::iter::once(body.as_slice())
        .chain(
            footnotes_map
                .iter()
                .chain(endnotes_map.iter())
                .map(|(_, note)| note.blocks.as_slice()),
        )
        .chain(
            headers
                .iter()
                .chain(footers.iter())
                .map(|(_, running)| running.blocks.as_slice()),
        )
        .chain(
            comments_map
                .iter()
                .map(|(_, comment)| comment.blocks.as_slice()),
        );
    let projected_charts = chart::build_charts(chart_containers, chart_parts, &mut ids, config)?;

    if body.is_empty() {
        let id = ids
            .next_id()
            .map_err(|_| ImportError::LimitExceeded { limit: "node_ids" })?;
        body.push(BlockNode::Paragraph(Paragraph {
            id,
            properties: ParagraphProperties::default().into(),
            inlines: Vec::new(),
        }));
    }

    let (abstract_numbering, numbering_instances) = numbering.into_definitions();
    let document_defaults = styles.document_defaults();
    let latent_styles = styles.latent_styles();
    let definitions = Definitions {
        styles: styles.into_definitions(),
        abstract_numbering,
        numbering: numbering_instances,
        sections,
        media,
        footnotes: footnotes_map,
        endnotes: endnotes_map,
        headers,
        footers,
        comments: comments_map,
        bookmarks: parsed_defs.bookmarks,
        field_ranges: parsed_defs.field_ranges,
        charts: projected_charts.charts,
        document_defaults,
        latent_styles,
        font_table,
        font_programs: Vec::new(),
        font_scheme: theme.font_scheme,
        color_scheme: theme.color_scheme,
        format_scheme: theme.format_scheme,
        format_scheme_xml: theme.format_scheme_xml,
        shape_styles: parsed_defs.shape_styles,
        object_names: parsed_defs.object_names,
        form_protection: parsed_defs.form_protection,
        legacy_vml: parsed_defs.legacy_vml,
        settings,
        people,
    };
    let mut document = Document::new(document_id, body, definitions).map_err(ImportError::Model)?;
    if let Some(color) = page_background {
        document = document
            .with_background(color)
            .map_err(ImportError::Model)?;
    }
    let recovery = RecoveryReport::from_repairs(reporter.take_repairs());
    let report = reporter.into_report(&mut ledger);
    report.validate(&ledger).map_err(ImportError::Disposition)?;
    Ok(Import {
        document,
        report,
        ledger,
        recovery,
        retained_source,
        retained_parts: RetainedParts::default(),
        embedded_part_names,
        chart_parts: projected_charts.parts,
    })
}

#[cfg(test)]
mod tests;
