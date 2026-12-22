//! Read tags, custom XML properties and sensitivity labels, and name what is kept whole
//! (Tier 1M): change tracking, revision info, and the bodies of custom XML items.
//!
//! [`import_review`] reads everything of this tier from a deck, and cannot fail: a part it
//! cannot read is set aside, retained byte for byte, and named (owner instruction 24).
//!
//! **Retained whole means the bytes are never parsed by the model.** Only a part's name and
//! kind are reported. An item's body is read only to learn whether its root is a schema
//! library, and nothing else of it reaches the model.
//!
//! Evidence: `MS-PPTX` for `changesInfo` and `revisionInfo`, and `fixtures/real` for their
//! relationship types. The `classificationlabels` relationship and `LabelInfo`'s attributes,
//! and `MSIP_Label_*` custom properties, are Inferred from Microsoft's public description of
//! sensitivity labels: no deck here holds one.

/// `clbl:`, Inferred.
pub const CLBL: &[&str] = &["http://schemas.microsoft.com/office/2020/mipLabelMetadata"];
