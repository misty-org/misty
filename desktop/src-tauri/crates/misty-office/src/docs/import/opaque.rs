#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RelationshipOwner {
    Root,
    Document,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RetainedRels {
    pub part_name: String,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RetainedPart {
    pub part_name: String,
    pub content_type: Option<String>,
    pub bytes: Vec<u8>,
    pub rels: Option<RetainedRels>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RetainedRelationship {
    pub owner: RelationshipOwner,
    pub relationship_type: String,
    pub target: String,
    pub external: bool,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct RetainedParts {
    pub parts: Vec<RetainedPart>,
    pub relationships: Vec<RetainedRelationship>,
    pub theme: Option<RetainedTheme>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RetainedTheme {
    pub part_name: String,
    pub bytes: Vec<u8>,
    pub font_scheme: Option<crate::docs::model::v1::FontScheme>,
    pub color_scheme: Option<crate::docs::model::v1::ColorScheme>,
    pub format_scheme: Option<crate::docs::model::v1::FormatScheme>,
    pub format_scheme_xml: Option<String>,
    pub unmodeled: Vec<crate::docs::import::CompatibilityEntry>,
}

impl RetainedTheme {
    #[must_use]
    pub fn still_describes(&self, definitions: &crate::docs::model::v1::Definitions) -> bool {
        definitions.font_scheme == self.font_scheme
            && definitions.color_scheme == self.color_scheme
            && definitions.format_scheme == self.format_scheme
            && definitions.format_scheme_xml == self.format_scheme_xml
    }
}

impl RetainedParts {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }

    #[must_use]
    pub fn invalidated_by_edit(&self) -> (RetainedParts, Vec<InvalidatedPart>) {
        let mut stale: Vec<(String, &'static str)> = Vec::new();
        for relationship in &self.relationships {
            if relationship.external {
                continue;
            }
            if let Some(feature) = stale_relationship_feature(&relationship.relationship_type) {
                stale.push((
                    resolve_retained_target(relationship.owner, &relationship.target),
                    feature,
                ));
            }
        }
        for part in &self.parts {
            if part.content_type.as_deref() == Some(STYLES_WITH_EFFECTS_CONTENT_TYPE)
                && !stale.iter().any(|(name, _)| name == &part.part_name)
            {
                stale.push((part.part_name.clone(), STALE_STYLES_WITH_EFFECTS));
            }
        }
        let is_stale = |name: &str| stale.iter().any(|(stale_name, _)| stale_name == name);
        let mut invalidated: Vec<InvalidatedPart> = self
            .parts
            .iter()
            .filter(|part| is_stale(&part.part_name))
            .map(|part| InvalidatedPart {
                part_name: part.part_name.clone(),
                feature: stale
                    .iter()
                    .find(|(name, _)| name == &part.part_name)
                    .map_or(STALE_THUMBNAIL, |(_, feature)| feature),
            })
            .collect();
        invalidated.sort_by(|left, right| left.part_name.cmp(&right.part_name));
        let kept = RetainedParts {
            theme: self.theme.clone(),
            parts: self
                .parts
                .iter()
                .filter(|part| !is_stale(&part.part_name))
                .cloned()
                .collect(),
            relationships: self
                .relationships
                .iter()
                .filter(|relationship| {
                    relationship.external
                        || !is_stale(&resolve_retained_target(
                            relationship.owner,
                            &relationship.target,
                        ))
                })
                .cloned()
                .collect(),
        };
        (kept, invalidated)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InvalidatedPart {
    pub part_name: String,
    pub feature: &'static str,
}

pub const STALE_THUMBNAIL: &str = "docx.export.stale.thumbnail";

pub const STALE_STYLES_WITH_EFFECTS: &str = "docx.export.stale.styles_with_effects";

const STYLES_WITH_EFFECTS_CONTENT_TYPE: &str = "application/vnd.ms-word.stylesWithEffects+xml";

fn stale_relationship_feature(relationship_type: &str) -> Option<&'static str> {
    if relationship_type.ends_with("/metadata/thumbnail") {
        Some(STALE_THUMBNAIL)
    } else if relationship_type.ends_with("/stylesWithEffects") {
        Some(STALE_STYLES_WITH_EFFECTS)
    } else {
        None
    }
}

fn resolve_retained_target(owner: RelationshipOwner, target: &str) -> String {
    let (base, target) = match target.strip_prefix('/') {
        Some(absolute) => ("", absolute),
        None => match owner {
            RelationshipOwner::Root => ("", target),
            RelationshipOwner::Document => ("word/", target),
        },
    };
    let mut segments: Vec<&str> = base.split('/').filter(|s| !s.is_empty()).collect();
    for segment in target.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                segments.pop();
            }
            other => segments.push(other),
        }
    }
    segments.join("/")
}

pub(crate) fn is_signature_part(part_name: &str, content_type: Option<&str>) -> bool {
    part_name.starts_with("_xmlsignatures/")
        || content_type.is_some_and(|ct| ct.contains("digital-signature"))
}

pub(crate) fn is_signature_relationship(relationship_type: &str) -> bool {
    relationship_type.contains("/digital-signature/")
}

#[must_use]
pub(crate) fn custom_xml_kind(part_name: &str, bytes: &[u8]) -> Option<&'static str> {
    let lower = part_name.to_ascii_lowercase();
    let file = lower.strip_prefix("customxml/")?;
    let numbered = |stem: &str| {
        file.strip_prefix(stem)
            .and_then(|rest| rest.strip_suffix(".xml"))
            .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
    };
    if numbered("itemprops") {
        return Some("docx.customXml.storeIdentity");
    }
    if !numbered("item") {
        return None;
    }
    const BIBLIOGRAPHY: &[u8] =
        b"http://schemas.openxmlformats.org/officeDocument/2006/bibliography";
    const CONTENT_TYPE: &[u8] = b"http://schemas.microsoft.com/office/2006/metadata/contentType";
    const FORMS: &[u8] = b"http://schemas.microsoft.com/sharepoint/v3/contenttype/forms";
    const PROPERTIES: &[u8] = b"http://schemas.microsoft.com/office/2006/metadata/properties";
    const COVER_PAGE: &[u8] = b"http://schemas.microsoft.com/office/2006/coverPageProps";
    let mut reader = quick_xml::NsReader::from_reader(bytes);
    let mut buffer = Vec::new();
    let mut root: Option<&'static str> = None;
    loop {
        let event = reader.read_resolved_event_into(&mut buffer).ok()?;
        match event {
            (
                namespace,
                quick_xml::events::Event::Start(element) | quick_xml::events::Event::Empty(element),
            ) => {
                let uri = match namespace {
                    quick_xml::name::ResolveResult::Bound(uri) => uri.into_inner().to_vec(),
                    _ => Vec::new(),
                };
                let local = element.local_name();
                match root {
                    None => {
                        root = Some(match (uri.as_slice(), local.as_ref()) {
                            (BIBLIOGRAPHY, b"Sources") => "docx.customXml.bibliography.empty",
                            (CONTENT_TYPE, b"contentTypeSchema") => {
                                "docx.customXml.sharepoint.contentType"
                            }
                            (FORMS, b"FormTemplates") => "docx.customXml.sharepoint.forms",
                            (PROPERTIES, b"properties") => "docx.customXml.sharepoint.properties",
                            (COVER_PAGE, b"CoverPageProperties") => "docx.customXml.coverPage",
                            _ => return None,
                        });
                        if root != Some("docx.customXml.bibliography.empty") {
                            return root;
                        }
                    }
                    Some(_) if uri.as_slice() == BIBLIOGRAPHY && local.as_ref() == b"Source" => {
                        return Some("docx.customXml.bibliography");
                    }
                    Some(_) => {}
                }
            }
            (_, quick_xml::events::Event::Eof) => return root,
            _ => {}
        }
        buffer.clear();
    }
}
