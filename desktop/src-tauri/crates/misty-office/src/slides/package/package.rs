use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;
use std::io::{Cursor, Read, Write};
use std::sync::Arc;

use zip::write::{SimpleFileOptions, ZipWriter};
use zip::{CompressionMethod, DateTime, System, ZipArchive};

use crate::slides::package::directory::record_count;
use crate::slides::package::error::PackageError;
use crate::slides::package::limits::PackageLimits;
use crate::slides::package::part_name::part_entry_key;
use crate::slides::package::path::is_safe_part_path;

pub struct Package {
    archive: ZipArchive<Cursor<Arc<[u8]>>>,
    source: Arc<[u8]>,
    names: HashMap<String, String>,
    limits: PackageLimits,
    consumed: u64,
    charged: HashSet<usize>,
    cancel: Option<Cancel>,
}

pub type Cancel = Arc<dyn Fn() -> bool + Send + Sync>;

struct Cancellable<'a, R> {
    inner: R,
    cancel: Option<&'a Cancel>,
}

impl<R: Read> Read for Cancellable<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.cancel.is_some_and(|cancel| cancel()) {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        self.inner.read(buf)
    }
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
        Self::open_shared(Arc::from(bytes), limits)
    }

    pub fn open_shared(bytes: Arc<[u8]>, limits: PackageLimits) -> Result<Package, PackageError> {
        let input_len = bytes.len() as u64;
        if input_len > limits.max_input_bytes {
            return Err(PackageError::InputTooLarge {
                size: input_len,
                limit: limits.max_input_bytes,
            });
        }

        let records = record_count(&bytes).ok_or(PackageError::NotAPackage)?;
        let records = usize::try_from(records).unwrap_or(usize::MAX);
        if records > limits.max_entries {
            return Err(PackageError::TooManyEntries {
                count: records,
                limit: limits.max_entries,
            });
        }

        let source = bytes;
        let mut archive = ZipArchive::new(Cursor::new(Arc::clone(&source)))
            .map_err(|_| PackageError::NotAPackage)?;

        let count = archive.len();
        if count != records {
            return Err(PackageError::DuplicatePart {
                path: format!(
                    "{} of {records} directory records",
                    records - count.min(records)
                ),
            });
        }

        let mut total_uncompressed: u64 = 0;
        let mut total_compressed: u64 = 0;
        let mut names = HashMap::with_capacity(count);
        let mut extents = Vec::with_capacity(count);
        let mut directory = input_len;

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
            if !entry.is_dir() && names.insert(part_entry_key(&name), name.clone()).is_some() {
                return Err(PackageError::DuplicatePart { path: name });
            }

            if let Some(ratio) = entry.size().checked_div(entry.compressed_size())
                && ratio > limits.max_expansion_ratio
            {
                return Err(PackageError::ExpansionRatioExceeded {
                    ratio,
                    limit: limits.max_expansion_ratio,
                });
            }

            directory = directory.min(entry.central_header_start());
            if local_name(&source, entry.header_start()) != Some(entry.name_raw()) {
                return Err(PackageError::NotAPackage);
            }
            if !local_sizes_agree(
                &source,
                entry.header_start(),
                entry.compressed_size(),
                entry.size(),
            ) {
                return Err(PackageError::NotAPackage);
            }
            if let Some(start) = entry.data_start() {
                let data_end = start
                    .checked_add(entry.compressed_size())
                    .ok_or(PackageError::NotAPackage)?;
                extents.push((entry.header_start(), data_end));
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

        extents.sort_unstable();
        let mut next_starts = extents.iter().skip(1).map(|&(start, _)| start);
        for &(_, end) in &extents {
            if end > next_starts.next().unwrap_or(directory) {
                return Err(PackageError::NotAPackage);
            }
        }

        Ok(Package {
            archive,
            source,
            names,
            limits,
            consumed: 0,
            charged: HashSet::new(),
            cancel: None,
        })
    }

    pub fn set_cancel(&mut self, cancel: Option<Cancel>) {
        self.cancel = cancel;
    }

    pub fn cancel(&self) -> Option<Cancel> {
        self.cancel.clone()
    }

    pub fn source_bytes(&self) -> &[u8] {
        &self.source
    }

    pub fn verify_entries(&mut self) -> bool {
        for i in 0..self.archive.len() {
            let Ok(mut entry) = self.archive.by_index(i) else {
                return false;
            };
            if entry.is_dir() {
                continue;
            }
            if std::io::copy(&mut entry, &mut std::io::sink()).is_err() {
                return false;
            }
        }
        true
    }

    pub fn compressed_bytes(&mut self, name: &str) -> Result<Vec<u8>, PackageError> {
        let not_found = || PackageError::PartNotFound {
            name: name.to_owned(),
        };
        let index = self.archive.index_for_name(name).ok_or_else(not_found)?;
        let mut raw = self.archive.by_index_raw(index).map_err(|_| not_found())?;
        let mut out = Vec::with_capacity(initial_capacity(raw.compressed_size()));
        raw.read_to_end(&mut out).map_err(|_| not_found())?;
        Ok(out)
    }

    pub fn find_part(&self, name: &str) -> Option<&str> {
        self.names.get(&part_entry_key(name)).map(String::as_str)
    }

    pub fn rewrite(&mut self, edits: &PartEdits) -> Result<Vec<u8>, PackageError> {
        if edits.is_empty() {
            return Ok(self.source.to_vec());
        }
        let mut replacing = HashMap::with_capacity(edits.replace.len());
        for (name, bytes) in &edits.replace {
            if !is_safe_part_path(name) {
                return Err(PackageError::UnsafePath { path: name.clone() });
            }
            if replacing
                .insert(part_entry_key(name), bytes.as_slice())
                .is_some()
            {
                return Err(PackageError::DuplicatePart { path: name.clone() });
            }
        }
        let options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .last_modified_time(DateTime::default())
            .system(System::Unix);
        let failed = |_| PackageError::RewriteFailed;
        let mut out = ZipWriter::new(Cursor::new(Vec::new()));
        let mut written = BTreeSet::new();
        for i in 0..self.archive.len() {
            let raw = self.archive.by_index_raw(i).map_err(failed)?;
            let name = raw.name().map_err(failed)?.into_owned();
            let key = part_entry_key(&name);
            if edits.remove.contains(&key) {
                continue;
            }
            if let Some(bytes) = replacing.get(&key) {
                drop(raw);
                out.start_file(name.as_str(), options).map_err(failed)?;
                out.write_all(bytes)
                    .map_err(|_| PackageError::RewriteFailed)?;
                written.insert(key);
            } else {
                out.raw_copy_file(raw).map_err(failed)?;
            }
        }
        for (name, bytes) in &edits.replace {
            if !written.contains(&part_entry_key(name)) {
                out.start_file(name.as_str(), options).map_err(failed)?;
                out.write_all(bytes)
                    .map_err(|_| PackageError::RewriteFailed)?;
            }
        }
        Ok(out.finish().map_err(failed)?.into_inner())
    }

    pub fn len(&self) -> usize {
        self.archive.len()
    }

    pub fn is_empty(&self) -> bool {
        self.archive.is_empty()
    }

    pub fn entry_names(&self) -> Vec<String> {
        self.archive
            .file_names()
            .filter_map(Result::ok)
            .map(std::borrow::Cow::into_owned)
            .collect()
    }

    pub fn contains(&self, name: &str) -> bool {
        self.archive
            .file_names()
            .any(|n| n.is_ok_and(|n| n == name))
    }

    pub fn consumed(&self) -> u64 {
        self.consumed
    }

    pub fn read_part_capped(&mut self, name: &str, max: u64) -> Result<Vec<u8>, PackageError> {
        let declared = self
            .archive
            .by_name(name)
            .map_err(|_| PackageError::PartNotFound {
                name: name.to_owned(),
            })?
            .size();
        if declared > max {
            return Err(PackageError::PartTooLarge {
                name: name.to_owned(),
                size: declared,
                limit: max,
            });
        }
        self.read_part(name)
    }

    pub fn read_part(&mut self, name: &str) -> Result<Vec<u8>, PackageError> {
        let total_cap = self.limits.max_total_uncompressed;
        let index =
            self.archive
                .index_for_name(name)
                .ok_or_else(|| PackageError::PartNotFound {
                    name: name.to_owned(),
                })?;
        let charged = self.charged.contains(&index);
        let remaining = if charged {
            u64::MAX
        } else {
            total_cap.saturating_sub(self.consumed)
        };
        let mut entry = self
            .archive
            .by_index(index)
            .map_err(|_| PackageError::PartNotFound {
                name: name.to_owned(),
            })?;

        let declared = entry.size();
        let cap = declared.min(remaining);
        let mut buf = Vec::with_capacity(initial_capacity(cap));
        #[cfg(test)]
        LAST_UP_FRONT.with(|c| c.set(buf.capacity()));
        Cancellable {
            inner: entry.by_ref(),
            cancel: self.cancel.as_ref(),
        }
        .take(cap.saturating_add(1))
        .read_to_end(&mut buf)
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::TimedOut {
                return PackageError::Cancelled {
                    name: name.to_owned(),
                };
            }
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
        if !charged {
            self.consumed = self.consumed.saturating_add(produced);
            self.charged.insert(index);
        }
        Ok(buf)
    }
}

pub fn build_package(parts: &[(&str, &[u8])]) -> Result<Vec<u8>, PackageError> {
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .last_modified_time(DateTime::default())
        .system(System::Unix);
    let failed = |_| PackageError::RewriteFailed;
    let mut seen = HashSet::new();
    let mut out = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in parts {
        if !is_safe_part_path(name) {
            return Err(PackageError::UnsafePath {
                path: (*name).to_owned(),
            });
        }
        if !seen.insert(part_entry_key(name)) {
            return Err(PackageError::DuplicatePart {
                path: (*name).to_owned(),
            });
        }
        out.start_file(*name, options).map_err(failed)?;
        out.write_all(bytes)
            .map_err(|_| PackageError::RewriteFailed)?;
    }
    Ok(out.finish().map_err(failed)?.into_inner())
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PartEdits {
    replace: BTreeMap<String, Vec<u8>>,
    spelled: HashMap<String, String>,
    remove: BTreeSet<String>,
}

impl PartEdits {
    pub fn replace(&mut self, name: impl Into<String>, bytes: Vec<u8>) {
        let name = name.into();
        let key = part_entry_key(&name);
        self.remove.remove(&key);
        if let Some(earlier) = self.spelled.insert(key, name.clone()) {
            self.replace.remove(&earlier);
        }
        self.replace.insert(name, bytes);
    }

    pub fn remove(&mut self, name: &str) {
        let key = part_entry_key(name);
        if let Some(earlier) = self.spelled.remove(&key) {
            self.replace.remove(&earlier);
        }
        self.remove.insert(key);
    }

    pub fn is_empty(&self) -> bool {
        self.replace.is_empty() && self.remove.is_empty()
    }
}

#[cfg(test)]
thread_local! {
    pub(crate) static LAST_UP_FRONT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(crate) fn initial_capacity(declared: u64) -> usize {
    const MAX_UP_FRONT: u64 = 1 << 20;
    declared.min(MAX_UP_FRONT) as usize
}

fn local_name(source: &[u8], at: u64) -> Option<&[u8]> {
    let at = usize::try_from(at).ok()?;
    let fixed = source.get(at..at.checked_add(30)?)?;
    if fixed.get(..4)? != b"PK\x03\x04" {
        return None;
    }
    let len = usize::from(u16::from_le_bytes([*fixed.get(26)?, *fixed.get(27)?]));
    let start = at.checked_add(30)?;
    source.get(start..start.checked_add(len)?)
}

fn local_sizes_agree(source: &[u8], at: u64, compressed: u64, uncompressed: u64) -> bool {
    let Some(fixed) = usize::try_from(at)
        .ok()
        .and_then(|at| source.get(at..at.checked_add(30)?))
    else {
        return false;
    };
    let word = |i: usize| -> Option<u32> {
        let b = fixed.get(i..i.checked_add(4)?)?;
        Some(u32::from_le_bytes([
            *b.first()?,
            *b.get(1)?,
            *b.get(2)?,
            *b.get(3)?,
        ]))
    };
    let (Some(flags), Some(local_compressed), Some(local_uncompressed)) = (
        fixed
            .get(6..8)
            .and_then(|b| Some(u16::from_le_bytes([*b.first()?, *b.get(1)?]))),
        word(18),
        word(22),
    ) else {
        return false;
    };
    if flags & 0x0008 != 0 {
        return true;
    }
    let agrees = |local: u32, central: u64| local == u32::MAX || u64::from(local) == central;
    agrees(local_compressed, compressed) && agrees(local_uncompressed, uncompressed)
}
