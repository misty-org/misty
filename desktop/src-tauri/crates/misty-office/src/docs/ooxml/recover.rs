// SPDX-License-Identifier: Apache-2.0

const LOCAL_FILE_SIGNATURE: &[u8; 4] = b"PK\x03\x04";
const CENTRAL_FILE_SIGNATURE: &[u8; 4] = b"PK\x01\x02";
const EOCD_SIGNATURE: &[u8; 4] = b"PK\x05\x06";
const DATA_DESCRIPTOR_SIGNATURE: &[u8; 4] = b"PK\x07\x08";

const LOCAL_HEADER_BYTES: usize = 30;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PackageRepair {
    ArchiveDirectoryRebuilt { entries: u32 },
    ContentTypeManifestMissing,
    ContentTypeManifestUnreadable,
    PackageRelationshipsMissing,
    PackageRelationshipsUnreadable,
    MainDocumentLocatedByName { part: String },
    MainDocumentContentTypeIgnored { declared: Option<String> },
    MainDocumentAmbiguous { part: String },
    PartRelationshipsUnreadable { part: String },
}

impl PackageRepair {
    #[must_use]
    pub const fn token(&self) -> &'static str {
        match self {
            Self::ArchiveDirectoryRebuilt { .. } => "archive-directory-rebuilt",
            Self::ContentTypeManifestMissing => "content-type-manifest-missing",
            Self::ContentTypeManifestUnreadable => "content-type-manifest-unreadable",
            Self::PackageRelationshipsMissing => "package-relationships-missing",
            Self::PackageRelationshipsUnreadable => "package-relationships-unreadable",
            Self::MainDocumentLocatedByName { .. } => "main-document-located-by-name",
            Self::MainDocumentContentTypeIgnored { .. } => "main-document-content-type-ignored",
            Self::MainDocumentAmbiguous { .. } => "main-document-ambiguous",
            Self::PartRelationshipsUnreadable { .. } => "part-relationships-unreadable",
        }
    }

    #[must_use]
    pub fn summary(&self) -> String {
        match self {
            Self::ArchiveDirectoryRebuilt { entries } => format!(
                "The index at the end of this file is damaged, so its contents were found by \
                 scanning it; {entries} parts were recovered. Anything after the damage is \
                 not in this document."
            ),
            Self::ContentTypeManifestMissing => {
                "This file is missing its list of content types. Each part's type was worked \
                 out from its name instead."
                    .to_owned()
            }
            Self::ContentTypeManifestUnreadable => {
                "This file's list of content types is damaged. Each part's type was worked \
                 out from its name instead."
                    .to_owned()
            }
            Self::PackageRelationshipsMissing => {
                "This file is missing the index that says which part holds the document.".to_owned()
            }
            Self::PackageRelationshipsUnreadable => {
                "The index that says which part holds the document is damaged.".to_owned()
            }
            Self::MainDocumentLocatedByName { part } => format!(
                "Nothing in this file points at the document text, so it was located by its \
                 usual name ({part})."
            ),
            Self::MainDocumentContentTypeIgnored { declared } => match declared {
                Some(declared) => format!(
                    "This file says its main part is \u{201c}{declared}\u{201d} rather than a \
                     Word document. It was opened as a Word document anyway."
                ),
                None => "This file does not say that its main part is a Word document. It was \
                         opened as one anyway."
                    .to_owned(),
            },
            Self::MainDocumentAmbiguous { part } => {
                format!("This file names more than one main document. The first ({part}) was used.")
            }
            Self::PartRelationshipsUnreadable { part } => format!(
                "The list of what {part} refers to is damaged, so images and links inside it \
                 are not shown."
            ),
        }
    }
}

#[must_use]
pub fn repair_archive(bytes: &[u8]) -> Option<Vec<u8>> {
    let first = find(bytes, LOCAL_FILE_SIGNATURE, 0)?;
    let source = &bytes[first..];
    let mut out: Vec<u8> = Vec::with_capacity(source.len() + 1024);
    let mut central: Vec<u8> = Vec::new();
    let mut entries = 0_u16;
    let mut cursor = 0_usize;

    while let Some(at) = find(source, LOCAL_FILE_SIGNATURE, cursor) {
        let Some(entry) = read_local_entry(source, at) else {
            break;
        };
        cursor = entry.next;
        if !entry.admissible {
            continue;
        }
        let local_offset = u32::try_from(out.len()).ok()?;
        let header_start = out.len();
        out.extend_from_slice(&source[at..entry.data_end]);
        if entry.had_descriptor {
            write_u16(&mut out, header_start + 6, entry.flags & !8);
            write_u32(&mut out, header_start + 14, entry.crc);
            write_u32(&mut out, header_start + 18, entry.compressed);
            write_u32(&mut out, header_start + 22, entry.uncompressed);
        }
        central.extend_from_slice(CENTRAL_FILE_SIGNATURE);
        push_u16(&mut central, 20);
        push_u16(&mut central, 20);
        push_u16(&mut central, entry.flags & !8);
        push_u16(&mut central, entry.method);
        central.extend_from_slice(&source[at + 10..at + 14]);
        push_u32(&mut central, entry.crc);
        push_u32(&mut central, entry.compressed);
        push_u32(&mut central, entry.uncompressed);
        push_u16(&mut central, u16::try_from(entry.name.len()).ok()?);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u32(&mut central, 0);
        push_u32(&mut central, local_offset);
        central.extend_from_slice(entry.name);
        entries = entries.checked_add(1)?;
    }

    if entries == 0 {
        return None;
    }
    let central_offset = u32::try_from(out.len()).ok()?;
    let central_size = u32::try_from(central.len()).ok()?;
    out.extend_from_slice(&central);
    out.extend_from_slice(EOCD_SIGNATURE);
    push_u16(&mut out, 0);
    push_u16(&mut out, 0);
    push_u16(&mut out, entries);
    push_u16(&mut out, entries);
    push_u32(&mut out, central_size);
    push_u32(&mut out, central_offset);
    push_u16(&mut out, 0);
    Some(out)
}

struct LocalEntry<'a> {
    name: &'a [u8],
    flags: u16,
    method: u16,
    crc: u32,
    compressed: u32,
    uncompressed: u32,
    data_end: usize,
    next: usize,
    had_descriptor: bool,
    admissible: bool,
}

fn read_local_entry(source: &[u8], at: usize) -> Option<LocalEntry<'_>> {
    let fixed_end = at.checked_add(LOCAL_HEADER_BYTES)?;
    if fixed_end > source.len() {
        return None;
    }
    let flags = read_u16(source, at + 6)?;
    let method = read_u16(source, at + 8)?;
    let mut crc = read_u32(source, at + 14)?;
    let mut compressed = read_u32(source, at + 18)?;
    let mut uncompressed = read_u32(source, at + 22)?;
    let name_length = usize::from(read_u16(source, at + 26)?);
    let extra_length = usize::from(read_u16(source, at + 28)?);
    let name_end = fixed_end.checked_add(name_length)?;
    let data_start = name_end.checked_add(extra_length)?;
    if name_length == 0 || data_start > source.len() {
        return None;
    }
    let name = &source[fixed_end..name_end];

    let mut had_descriptor = false;
    if flags & 8 != 0 && compressed == 0 {
        let descriptor = find(source, DATA_DESCRIPTOR_SIGNATURE, data_start)?;
        crc = read_u32(source, descriptor + 4)?;
        compressed = read_u32(source, descriptor + 8)?;
        uncompressed = read_u32(source, descriptor + 12)?;
        let measured = u32::try_from(descriptor - data_start).ok()?;
        if compressed != measured {
            compressed = measured;
        }
        had_descriptor = true;
    }

    let data_end = data_start.checked_add(usize::try_from(compressed).ok()?)?;
    if data_end > source.len() {
        return None;
    }
    let next = if had_descriptor {
        data_end.checked_add(16)?.min(source.len())
    } else {
        data_end
    };
    let next = next.max(at + 1);
    let encrypted = flags & 1 != 0;
    let profile = method == 0 || method == 8;
    Some(LocalEntry {
        name,
        flags,
        method,
        crc,
        compressed,
        uncompressed,
        data_end,
        next,
        had_descriptor,
        admissible: !encrypted && profile,
    })
}

fn push_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn push_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn write_u16(out: &mut [u8], offset: usize, value: u16) {
    if let Some(slot) = out.get_mut(offset..offset + 2) {
        slot.copy_from_slice(&value.to_le_bytes());
    }
}

fn write_u32(out: &mut [u8], offset: usize, value: u32) {
    if let Some(slot) = out.get_mut(offset..offset + 4) {
        slot.copy_from_slice(&value.to_le_bytes());
    }
}

fn read_u16(bytes: &[u8], offset: usize) -> Option<u16> {
    let slice = bytes.get(offset..offset.checked_add(2)?)?;
    Some(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    let slice = bytes.get(offset..offset.checked_add(4)?)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn find(haystack: &[u8], needle: &[u8; 4], from: usize) -> Option<usize> {
    if from >= haystack.len() {
        return None;
    }
    haystack[from..]
        .windows(needle.len())
        .position(|window| window == needle)
        .map(|at| at + from)
}
