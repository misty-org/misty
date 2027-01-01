use crate::docs::package::{
    BoundedPackage, CancellationToken, PackageEntry, PackageLimits, PartCompression,
};

use crate::docs::ooxml::contenttypes::ContentTypes;
use crate::docs::ooxml::discovery::{
    discover_main_document, discover_main_document_recovering, resolve_part_relationships,
};
use crate::docs::ooxml::error::PackageError;
use crate::docs::ooxml::path::is_macro_part;
use crate::docs::ooxml::recover::PackageRepair;
use crate::docs::ooxml::relationships::DocumentRelationship;

pub(crate) const CONTENT_TYPES_PART: &str = "[Content_Types].xml";
pub(crate) const ROOT_RELATIONSHIPS_PART: &str = "_rels/.rels";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PartManifestEntry {
    pub part_name: String,
    pub content_type: Option<String>,
    pub compressed_bytes: u64,
    pub expanded_bytes: u64,
    pub compression: PartCompression,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SourcePackageSnapshot {
    pub parts: Vec<PartManifestEntry>,
    pub main_document_part: String,
    pub main_document_relationships: Vec<DocumentRelationship>,
}

#[derive(Debug)]
pub struct DocxPackage<'a> {
    package: BoundedPackage<'a>,
    main_document_part: String,
    content_types: ContentTypes,
    main_document_relationships: Vec<DocumentRelationship>,
}

impl<'a> DocxPackage<'a> {
    pub fn open(bytes: &'a [u8], limits: PackageLimits) -> Result<Self, PackageError> {
        Self::open_with_cancellation(bytes, limits, &CancellationToken::default())
    }

    pub fn open_with_cancellation(
        bytes: &'a [u8],
        limits: PackageLimits,
        cancellation: &CancellationToken,
    ) -> Result<Self, PackageError> {
        let mut package = BoundedPackage::open_with_cancellation(bytes, limits, cancellation)
            .map_err(PackageError::from)?;

        if package
            .entries()
            .iter()
            .any(|entry| is_macro_part(&entry.part_name))
        {
            return Err(PackageError::MacroPart);
        }

        for required in [CONTENT_TYPES_PART, ROOT_RELATIONSHIPS_PART] {
            if !package.contains_part(required) {
                return Err(PackageError::MissingRequiredPart { part: required });
            }
        }

        let content_types_bytes = package
            .read_part_with_cancellation(CONTENT_TYPES_PART, cancellation)
            .map_err(PackageError::from)?;
        let content_types = ContentTypes::parse(&content_types_bytes)?;
        let relationships_bytes = package
            .read_part_with_cancellation(ROOT_RELATIONSHIPS_PART, cancellation)
            .map_err(PackageError::from)?;
        let main_document_part =
            discover_main_document(&relationships_bytes, &content_types, &package)?;
        let main_document_relationships =
            resolve_part_relationships(&mut package, &main_document_part, cancellation)?;

        Ok(Self {
            package,
            main_document_part,
            content_types,
            main_document_relationships,
        })
    }

    pub fn open_recovering(
        bytes: &'a [u8],
        limits: PackageLimits,
    ) -> Result<(Self, Vec<PackageRepair>), PackageError> {
        Self::open_recovering_with_cancellation(bytes, limits, &CancellationToken::default())
    }

    pub fn open_recovering_with_cancellation(
        bytes: &'a [u8],
        limits: PackageLimits,
        cancellation: &CancellationToken,
    ) -> Result<(Self, Vec<PackageRepair>), PackageError> {
        let mut repairs: Vec<PackageRepair> = Vec::new();
        let mut package = BoundedPackage::open_with_cancellation(bytes, limits, cancellation)
            .map_err(PackageError::from)?;

        if package
            .entries()
            .iter()
            .any(|entry| is_macro_part(&entry.part_name))
        {
            return Err(PackageError::MacroPart);
        }

        let content_types = match package.contains_part(CONTENT_TYPES_PART) {
            false => {
                repairs.push(PackageRepair::ContentTypeManifestMissing);
                ContentTypes::inferred()
            }
            true => {
                let parsed = package
                    .read_part_with_cancellation(CONTENT_TYPES_PART, cancellation)
                    .map_err(PackageError::from)
                    .and_then(|bytes| ContentTypes::parse(&bytes));
                match parsed {
                    Ok(content_types) => content_types,
                    Err(_) => {
                        repairs.push(PackageRepair::ContentTypeManifestUnreadable);
                        ContentTypes::inferred()
                    }
                }
            }
        };

        let relationships_bytes = if package.contains_part(ROOT_RELATIONSHIPS_PART) {
            package
                .read_part_with_cancellation(ROOT_RELATIONSHIPS_PART, cancellation)
                .ok()
        } else {
            None
        };
        let main_document_part = discover_main_document_recovering(
            relationships_bytes.as_deref(),
            &content_types,
            &package,
            &mut repairs,
        )?;
        let main_document_relationships =
            match resolve_part_relationships(&mut package, &main_document_part, cancellation) {
                Ok(relationships) => relationships,
                Err(_) => {
                    repairs.push(PackageRepair::PartRelationshipsUnreadable {
                        part: main_document_part.clone(),
                    });
                    Vec::new()
                }
            };

        Ok((
            Self {
                package,
                main_document_part,
                content_types,
                main_document_relationships,
            },
            repairs,
        ))
    }

    #[must_use]
    pub fn main_document_part(&self) -> &str {
        &self.main_document_part
    }

    #[must_use]
    pub fn content_type(&self, part_name: &str) -> Option<&str> {
        self.content_types.content_type_of(part_name)
    }

    #[must_use]
    pub fn main_document_relationships(&self) -> &[DocumentRelationship] {
        &self.main_document_relationships
    }

    pub fn part_relationships(
        &mut self,
        part_name: &str,
    ) -> Result<Vec<DocumentRelationship>, PackageError> {
        self.part_relationships_with_cancellation(part_name, &CancellationToken::default())
    }

    pub fn part_relationships_with_cancellation(
        &mut self,
        part_name: &str,
        cancellation: &CancellationToken,
    ) -> Result<Vec<DocumentRelationship>, PackageError> {
        resolve_part_relationships(&mut self.package, part_name, cancellation)
    }

    #[must_use]
    pub fn source_snapshot(&self) -> SourcePackageSnapshot {
        let parts = self
            .package
            .entries()
            .iter()
            .map(|entry| PartManifestEntry {
                part_name: entry.part_name.clone(),
                content_type: self
                    .content_types
                    .content_type_of(&entry.part_name)
                    .map(str::to_owned),
                compressed_bytes: entry.compressed_bytes,
                expanded_bytes: entry.expanded_bytes,
                compression: entry.compression,
            })
            .collect();
        SourcePackageSnapshot {
            parts,
            main_document_part: self.main_document_part.clone(),
            main_document_relationships: self.main_document_relationships.clone(),
        }
    }

    #[must_use]
    pub fn entries(&self) -> &[PackageEntry] {
        self.package.entries()
    }

    pub fn read_part(&mut self, part_name: &str) -> Result<Vec<u8>, PackageError> {
        self.package
            .read_part(part_name)
            .map_err(PackageError::from)
    }

    pub fn read_part_with_cancellation(
        &mut self,
        part_name: &str,
        cancellation: &CancellationToken,
    ) -> Result<Vec<u8>, PackageError> {
        self.package
            .read_part_with_cancellation(part_name, cancellation)
            .map_err(PackageError::from)
    }
}
