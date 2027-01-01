use std::collections::BTreeMap;
use std::collections::BTreeSet;

use crate::docs::model::v1::Document;
use serde::Serialize;
use serde_json::Value;

use crate::docs::diff::record::{
    ChangeSpec, DiffAnchor, DiffChange, DiffFamily, DiffKind, FindingCode, FindingSet, Story,
};

pub const MAX_FIELD_PATHS: usize = 24;

pub const OPAQUE_CONSTRUCTS: &[&str] = &[
    "formatSchemeXml",
    "abstractNumbering",
    "numbering",
    "fieldRanges",
    "shapeStyles",
    "objectNames",
    "formProtection",
    "legacyVml",
    "charts",
];

pub type MediaDigests = BTreeMap<String, u128>;

#[must_use]
pub fn differing_field_paths<T: Serialize>(left: &T, right: &T) -> (Vec<String>, bool) {
    let left = serde_json::to_value(left).unwrap_or(Value::Null);
    let right = serde_json::to_value(right).unwrap_or(Value::Null);
    let mut paths = Vec::new();
    walk(&left, &right, &mut String::new(), &mut paths);
    let truncated = paths.len() > MAX_FIELD_PATHS;
    paths.truncate(MAX_FIELD_PATHS);
    (paths, truncated)
}

fn walk(left: &Value, right: &Value, prefix: &mut String, out: &mut Vec<String>) {
    if left == right {
        return;
    }
    match (left, right) {
        (Value::Object(left_map), Value::Object(right_map)) => {
            let keys: BTreeSet<&String> = left_map.keys().chain(right_map.keys()).collect();
            for key in keys {
                let base = prefix.len();
                if !prefix.is_empty() {
                    prefix.push('.');
                }
                prefix.push_str(key);
                let null = Value::Null;
                walk(
                    left_map.get(key).unwrap_or(&null),
                    right_map.get(key).unwrap_or(&null),
                    prefix,
                    out,
                );
                prefix.truncate(base);
            }
        }
        (Value::Null, Value::Object(_)) | (Value::Object(_), Value::Null) => {
            let empty = Value::Object(serde_json::Map::new());
            let (left, right) = if left.is_null() {
                (&empty, right)
            } else {
                (left, &empty)
            };
            walk(left, right, prefix, out);
        }
        (Value::Array(left_items), Value::Array(right_items))
            if left_items.len() == right_items.len() =>
        {
            for (index, (left_item, right_item)) in
                left_items.iter().zip(right_items.iter()).enumerate()
            {
                let base = prefix.len();
                prefix.push_str(&format!("[{index}]"));
                walk(left_item, right_item, prefix, out);
                prefix.truncate(base);
            }
        }
        _ => out.push(if prefix.is_empty() {
            "value".to_owned()
        } else {
            prefix.clone()
        }),
    }
}

fn definitions_anchor() -> DiffAnchor {
    DiffAnchor {
        story: Story::Definitions,
        path: Vec::new(),
        node: None,
        start: 0,
        end: 0,
    }
}

fn definition_change(
    family: DiffFamily,
    kind: DiffKind,
    name: &str,
    fields: Vec<String>,
    present_left: bool,
    present_right: bool,
) -> DiffChange {
    let mut fields = fields;
    fields.insert(0, name.to_owned());
    ChangeSpec {
        family: Some(family),
        kind: Some(kind),
        left: present_left.then(definitions_anchor),
        right: present_right.then(definitions_anchor),
        fields,
        ..ChangeSpec::default()
    }
    .build()
}

pub fn compare_definitions(
    left: &Document,
    right: &Document,
    digests: Option<(&MediaDigests, &MediaDigests)>,
    findings: &mut FindingSet,
) -> Vec<DiffChange> {
    let mut changes = Vec::new();
    let (left_definitions, right_definitions) = (left.definitions(), right.definitions());

    let left_styles = style_index(left);
    let right_styles = style_index(right);
    for (key, style) in &left_styles {
        match right_styles.get(key) {
            None => changes.push(definition_change(
                DiffFamily::Definition,
                DiffKind::Deletion,
                &format!("styles.{key}"),
                Vec::new(),
                true,
                false,
            )),
            Some(other) => {
                let (fields, truncated) = differing_field_paths(style, other);
                if !fields.is_empty() {
                    if truncated {
                        findings.note(FindingCode::Truncated, "styleFields");
                    }
                    changes.push(definition_change(
                        DiffFamily::Definition,
                        DiffKind::Property,
                        &format!("styles.{key}"),
                        fields,
                        true,
                        true,
                    ));
                }
            }
        }
    }
    for key in right_styles.keys() {
        if !left_styles.contains_key(key) {
            changes.push(definition_change(
                DiffFamily::Definition,
                DiffKind::Insertion,
                &format!("styles.{key}"),
                Vec::new(),
                false,
                true,
            ));
        }
    }

    let left_sections = &left_definitions.sections;
    let right_sections = &right_definitions.sections;
    for index in 0..left_sections.len().max(right_sections.len()) {
        match (left_sections.get(index), right_sections.get(index)) {
            (Some(left_section), Some(right_section)) => {
                let (fields, truncated) = differing_field_paths(left_section, right_section);
                if !fields.is_empty() {
                    if truncated {
                        findings.note(FindingCode::Truncated, "sectionFields");
                    }
                    changes.push(definition_change(
                        DiffFamily::Section,
                        DiffKind::Property,
                        &format!("sections[{index}]"),
                        fields,
                        true,
                        true,
                    ));
                }
            }
            (Some(_), None) => changes.push(definition_change(
                DiffFamily::Section,
                DiffKind::Deletion,
                &format!("sections[{index}]"),
                Vec::new(),
                true,
                false,
            )),
            (None, Some(_)) => changes.push(definition_change(
                DiffFamily::Section,
                DiffKind::Insertion,
                &format!("sections[{index}]"),
                Vec::new(),
                false,
                true,
            )),
            (None, None) => {}
        }
    }

    let left_media = media_index(left);
    let right_media = media_index(right);
    let mut digest_gap_reported = false;
    for (part, reference) in &left_media {
        match right_media.get(part) {
            None => changes.push(definition_change(
                DiffFamily::Resource,
                DiffKind::Deletion,
                &format!("media.{part}"),
                Vec::new(),
                true,
                false,
            )),
            Some(other) => {
                let (mut fields, _) = differing_field_paths(reference, other);
                match digests {
                    Some((left_digests, right_digests)) => {
                        if left_digests.get(*part) != right_digests.get(*part) {
                            fields.push("bytes".to_owned());
                        }
                    }
                    None if !digest_gap_reported => {
                        findings.note(FindingCode::MissingResource, "mediaBytes");
                        digest_gap_reported = true;
                    }
                    None => {}
                }
                if !fields.is_empty() {
                    changes.push(definition_change(
                        DiffFamily::Resource,
                        DiffKind::Property,
                        &format!("media.{part}"),
                        fields,
                        true,
                        true,
                    ));
                }
            }
        }
    }
    for part in right_media.keys() {
        if !left_media.contains_key(part) {
            changes.push(definition_change(
                DiffFamily::Resource,
                DiffKind::Insertion,
                &format!("media.{part}"),
                Vec::new(),
                false,
                true,
            ));
        }
    }

    let left_bookmarks: BTreeSet<&str> = left_definitions
        .bookmarks
        .iter()
        .map(|(_, bookmark)| bookmark.name.as_str())
        .collect();
    let right_bookmarks: BTreeSet<&str> = right_definitions
        .bookmarks
        .iter()
        .map(|(_, bookmark)| bookmark.name.as_str())
        .collect();
    for name in left_bookmarks.difference(&right_bookmarks) {
        changes.push(definition_change(
            DiffFamily::Definition,
            DiffKind::Deletion,
            &format!("bookmarks.{name}"),
            Vec::new(),
            true,
            false,
        ));
    }
    for name in right_bookmarks.difference(&left_bookmarks) {
        changes.push(definition_change(
            DiffFamily::Definition,
            DiffKind::Insertion,
            &format!("bookmarks.{name}"),
            Vec::new(),
            false,
            true,
        ));
    }

    compare_field(
        "abstractNumbering",
        &left_definitions.abstract_numbering,
        &right_definitions.abstract_numbering,
        DiffFamily::Definition,
        &mut changes,
        findings,
    );
    compare_field(
        "numbering",
        &left_definitions.numbering,
        &right_definitions.numbering,
        DiffFamily::Definition,
        &mut changes,
        findings,
    );
    compare_field(
        "fieldRanges",
        &left_definitions.field_ranges,
        &right_definitions.field_ranges,
        DiffFamily::Definition,
        &mut changes,
        findings,
    );
    compare_field(
        "charts",
        &left_definitions.charts,
        &right_definitions.charts,
        DiffFamily::Definition,
        &mut changes,
        findings,
    );
    compare_field(
        "shapeStyles",
        &left_definitions.shape_styles,
        &right_definitions.shape_styles,
        DiffFamily::Definition,
        &mut changes,
        findings,
    );
    compare_field(
        "objectNames",
        &left_definitions.object_names,
        &right_definitions.object_names,
        DiffFamily::Definition,
        &mut changes,
        findings,
    );
    compare_field(
        "formProtection",
        &left_definitions.form_protection,
        &right_definitions.form_protection,
        DiffFamily::Definition,
        &mut changes,
        findings,
    );
    compare_field(
        "legacyVml",
        &left_definitions.legacy_vml,
        &right_definitions.legacy_vml,
        DiffFamily::Definition,
        &mut changes,
        findings,
    );
    compare_field(
        "documentDefaults",
        &left_definitions.document_defaults,
        &right_definitions.document_defaults,
        DiffFamily::Formatting,
        &mut changes,
        findings,
    );
    compare_field(
        "latentStyles",
        &left_definitions.latent_styles,
        &right_definitions.latent_styles,
        DiffFamily::Definition,
        &mut changes,
        findings,
    );
    compare_field(
        "fontTable",
        &left_definitions.font_table,
        &right_definitions.font_table,
        DiffFamily::Definition,
        &mut changes,
        findings,
    );
    compare_field(
        "fontPrograms",
        &left_definitions.font_programs,
        &right_definitions.font_programs,
        DiffFamily::Definition,
        &mut changes,
        findings,
    );
    compare_field(
        "fontScheme",
        &left_definitions.font_scheme,
        &right_definitions.font_scheme,
        DiffFamily::Definition,
        &mut changes,
        findings,
    );
    compare_field(
        "colorScheme",
        &left_definitions.color_scheme,
        &right_definitions.color_scheme,
        DiffFamily::Definition,
        &mut changes,
        findings,
    );
    compare_field(
        "formatSchemeXml",
        &left_definitions.format_scheme_xml,
        &right_definitions.format_scheme_xml,
        DiffFamily::Definition,
        &mut changes,
        findings,
    );
    compare_field(
        "settings",
        &left_definitions.settings,
        &right_definitions.settings,
        DiffFamily::Definition,
        &mut changes,
        findings,
    );
    compare_field(
        "people",
        &left_definitions.people,
        &right_definitions.people,
        DiffFamily::Definition,
        &mut changes,
        findings,
    );

    compare_field(
        "properties",
        &left.properties(),
        &right.properties(),
        DiffFamily::Metadata,
        &mut changes,
        findings,
    );
    compare_field(
        "background",
        &left.background(),
        &right.background(),
        DiffFamily::Formatting,
        &mut changes,
        findings,
    );

    changes
}

fn compare_field<T: PartialEq + Serialize>(
    name: &str,
    left: &T,
    right: &T,
    family: DiffFamily,
    changes: &mut Vec<DiffChange>,
    findings: &mut FindingSet,
) {
    if left == right {
        return;
    }
    let (fields, truncated) = differing_field_paths(left, right);
    if truncated {
        findings.note(FindingCode::Truncated, name);
    }
    if OPAQUE_CONSTRUCTS.contains(&name) {
        findings.note(FindingCode::NotCompared, name);
    }
    changes.push(definition_change(
        family,
        DiffKind::Property,
        name,
        fields,
        true,
        true,
    ));
}

pub(crate) fn style_index(document: &Document) -> BTreeMap<String, &crate::docs::model::v1::Style> {
    document
        .definitions()
        .styles
        .iter()
        .enumerate()
        .map(|(ordinal, (_, style))| {
            let name = style.name.clone().unwrap_or_else(|| format!("#{ordinal}"));
            (format!("{:?}/{name}", style.kind), style)
        })
        .collect()
}

pub(crate) fn media_index(
    document: &Document,
) -> BTreeMap<&str, &crate::docs::model::v1::MediaReference> {
    document
        .definitions()
        .media
        .iter()
        .map(|(_, reference)| (reference.part_name.as_str(), reference))
        .collect()
}
