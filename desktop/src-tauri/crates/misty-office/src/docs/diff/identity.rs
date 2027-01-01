// SPDX-License-Identifier: Apache-2.0

use std::collections::BTreeSet;

use crate::docs::model::v1::Document;

use crate::docs::diff::compare::{media_index, style_index};
use crate::docs::diff::hash::ContentHasher;
use crate::docs::diff::projection::{Projector, StoryKey, ValueHashes};

pub const CONTENT_IDENTITY_SCHEMA: u32 = 4;

#[must_use]
pub fn content_digest(document: &Document) -> u128 {
    let mut hasher = ContentHasher::new();
    hasher.write_u64(u64::from(CONTENT_IDENTITY_SCHEMA));
    hash_stories(document, &mut hasher);
    hash_definitions(document, &mut hasher);
    hasher.finish()
}

#[must_use]
pub fn content_digest_hex(document: &Document) -> String {
    format!(
        "cid{CONTENT_IDENTITY_SCHEMA}-{:032x}",
        content_digest(document)
    )
}

fn hash_stories(document: &Document, hasher: &mut ContentHasher) {
    let mut projector = Projector::new();
    while !projector.step(document, usize::MAX) {}
    let (projection, _values, _visited) = projector.finish();
    hasher.write_str("stories");
    hasher.write_u64(projection.stories.len() as u64);
    for slot in &projection.stories {
        hash_story_key(&slot.key, hasher);
        hasher.write_u128(slot.content_hash);
    }
}

fn hash_story_key(key: &StoryKey, hasher: &mut ContentHasher) {
    match key {
        StoryKey::Body => hasher.write_tag(0),
        StoryKey::Header(section, page) => {
            hasher.write_tag(1);
            hasher.write_u64(u64::from(*section));
            hasher.write_tag(*page);
        }
        StoryKey::Footer(section, page) => {
            hasher.write_tag(2);
            hasher.write_u64(u64::from(*section));
            hasher.write_tag(*page);
        }
        StoryKey::Footnote(ordinal) => {
            hasher.write_tag(3);
            hasher.write_u64(u64::from(*ordinal));
        }
        StoryKey::Endnote(ordinal) => {
            hasher.write_tag(4);
            hasher.write_u64(u64::from(*ordinal));
        }
        StoryKey::Comment(durable) => {
            hasher.write_tag(5);
            hasher.write_str(durable);
        }
    }
}

fn field(name: &str, hash: u128, hasher: &mut ContentHasher) {
    hasher.write_str(name);
    hasher.write_u128(hash);
}

fn hash_definitions(document: &Document, hasher: &mut ContentHasher) {
    let definitions = document.definitions();
    let mut values = ValueHashes::default();

    let styles = style_index(document);
    hasher.write_str("styles");
    hasher.write_u64(styles.len() as u64);
    for (key, style) in &styles {
        hasher.write_str(key);
        hasher.write_u128(values.hash_value(style));
    }

    field("charts", values.hash_value(&definitions.charts), hasher);
    field(
        "abstractNumbering",
        values.hash_value(&definitions.abstract_numbering),
        hasher,
    );
    field(
        "numbering",
        values.hash_value(&definitions.numbering),
        hasher,
    );
    field("sections", values.hash_value(&definitions.sections), hasher);

    let media = media_index(document);
    hasher.write_str("media");
    hasher.write_u64(media.len() as u64);
    for (part, reference) in &media {
        hasher.write_str(part);
        hasher.write_u128(values.hash_value(reference));
    }

    let bookmarks: BTreeSet<&str> = definitions
        .bookmarks
        .iter()
        .map(|(_, bookmark)| bookmark.name.as_str())
        .collect();
    hasher.write_str("bookmarks");
    hasher.write_u64(bookmarks.len() as u64);
    for name in &bookmarks {
        hasher.write_str(name);
    }

    field(
        "fieldRanges",
        values.hash_value(&definitions.field_ranges),
        hasher,
    );
    field(
        "documentDefaults",
        values.hash_value(&definitions.document_defaults),
        hasher,
    );
    field(
        "latentStyles",
        values.hash_value(&definitions.latent_styles),
        hasher,
    );
    field(
        "fontTable",
        values.hash_value(&definitions.font_table),
        hasher,
    );
    field(
        "fontPrograms",
        values.hash_value(&definitions.font_programs),
        hasher,
    );
    field(
        "fontScheme",
        values.hash_value(&definitions.font_scheme),
        hasher,
    );
    field(
        "colorScheme",
        values.hash_value(&definitions.color_scheme),
        hasher,
    );
    field(
        "formatSchemeXml",
        values.hash_value(&definitions.format_scheme_xml),
        hasher,
    );
    field(
        "formatScheme",
        values.hash_value(&definitions.format_scheme),
        hasher,
    );
    field(
        "shapeStyles",
        values.hash_value(&definitions.shape_styles),
        hasher,
    );
    field(
        "objectNames",
        values.hash_value(&definitions.object_names),
        hasher,
    );
    field(
        "formProtection",
        values.hash_value(&definitions.form_protection),
        hasher,
    );
    field(
        "legacyVml",
        values.hash_value(&definitions.legacy_vml),
        hasher,
    );
    field("settings", values.hash_value(&definitions.settings), hasher);
    field("people", values.hash_value(&definitions.people), hasher);

    field(
        "properties",
        values.hash_value(&document.properties()),
        hasher,
    );
    field(
        "background",
        values.hash_value(&document.background()),
        hasher,
    );
}
