use std::fmt;
use std::io::{Cursor, Read};

use zip::ZipArchive;

use crate::sheets::package::error::PackageError;
use crate::sheets::package::limits::PackageLimits;
use crate::sheets::package::path::is_safe_part_path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryInfo {
    pub name: String,
    pub uncompressed: u64,
    pub compressed: u64,
}

pub struct Package {
    archive: ZipArchive<Cursor<Vec<u8>>>,
    limits: PackageLimits,
    consumed: u64,
}

impl fmt::Debug for Package {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Package")
            .field("entries", &self.archive.len())
            .field("limits", &self.limits)
            .finish()
    }
}

impl Package {
    pub fn open(bytes: Vec<u8>, limits: PackageLimits) -> Result<Package, PackageError> {
        let input_len = bytes.len() as u64;
        if input_len > limits.max_input_bytes {
            return Err(PackageError::InputTooLarge {
                size: input_len,
                limit: limits.max_input_bytes,
            });
        }

        let mut archive =
            ZipArchive::new(Cursor::new(bytes)).map_err(|_| PackageError::NotAPackage)?;

        let count = archive.len();
        if count > limits.max_entries {
            return Err(PackageError::TooManyEntries {
                count,
                limit: limits.max_entries,
            });
        }

        let mut total_uncompressed: u64 = 0;
        let mut total_compressed: u64 = 0;

        for i in 0..count {
            let entry = archive.by_index(i).map_err(|_| PackageError::NotAPackage)?;
            let name = entry
                .name()
                .map_err(|_| PackageError::NotAPackage)?
                .into_owned();

            if name.len() > limits.max_path_bytes {
                return Err(PackageError::PathTooLong {
                    len: name.len(),
                    limit: limits.max_path_bytes,
                });
            }
            if !entry.is_dir() && !is_safe_part_path(&name) {
                return Err(PackageError::UnsafePath { path: name });
            }

            total_uncompressed = total_uncompressed.saturating_add(entry.size());
            total_compressed = total_compressed.saturating_add(entry.compressed_size());

            if total_uncompressed > limits.max_total_uncompressed {
                return Err(PackageError::ExpansionTooLarge {
                    total: total_uncompressed,
                    limit: limits.max_total_uncompressed,
                });
            }
        }

        if let Some(ratio) = total_uncompressed.checked_div(total_compressed)
            && ratio > limits.max_expansion_ratio
        {
            return Err(PackageError::ExpansionRatioExceeded {
                ratio,
                limit: limits.max_expansion_ratio,
            });
        }

        Ok(Package {
            archive,
            limits,
            consumed: 0,
        })
    }

    pub fn len(&self) -> usize {
        self.archive.len()
    }

    pub fn is_empty(&self) -> bool {
        self.archive.is_empty()
    }

    pub fn entries(&mut self) -> Result<Vec<EntryInfo>, PackageError> {
        let count = self.archive.len();
        let mut out = Vec::with_capacity(count);
        for i in 0..count {
            let entry = self
                .archive
                .by_index(i)
                .map_err(|_| PackageError::NotAPackage)?;
            out.push(EntryInfo {
                name: entry
                    .name()
                    .map_err(|_| PackageError::NotAPackage)?
                    .into_owned(),
                uncompressed: entry.size(),
                compressed: entry.compressed_size(),
            });
        }
        Ok(out)
    }

    pub fn contains(&self, name: &str) -> bool {
        self.archive
            .file_names()
            .any(|n| n.is_ok_and(|n| n == name))
    }

    pub fn read_part(&mut self, name: &str) -> Result<Vec<u8>, PackageError> {
        let total_cap = self.limits.max_total_uncompressed;
        let remaining = total_cap.saturating_sub(self.consumed);
        let mut entry = self
            .archive
            .by_name(name)
            .map_err(|_| PackageError::PartNotFound {
                name: name.to_owned(),
            })?;

        let declared = entry.size();
        let cap = declared.min(remaining);
        let hint = usize::try_from(cap).unwrap_or(usize::MAX);
        let mut buf = Vec::with_capacity(hint);
        entry
            .by_ref()
            .take(cap.saturating_add(1))
            .read_to_end(&mut buf)
            .map_err(|e| {
                if e.kind() == std::io::ErrorKind::InvalidData
                    && e.to_string()
                        .contains("larger than its declared uncompressed size")
                {
                    PackageError::ExpansionTooLarge {
                        total: self.consumed.saturating_add(cap.saturating_add(1)),
                        limit: total_cap,
                    }
                } else {
                    PackageError::NotAPackage
                }
            })?;

        let produced = buf.len() as u64;
        if produced > cap {
            return Err(PackageError::ExpansionTooLarge {
                total: self.consumed.saturating_add(produced),
                limit: total_cap,
            });
        }
        self.consumed = self.consumed.saturating_add(produced);
        Ok(buf)
    }
}
