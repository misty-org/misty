use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;

use flate2::write::DeflateEncoder;
use flate2::{Compression, Crc, Decompress, FlushDecompress, Status};

use crate::slides::package::error::PackageError;
use crate::slides::package::limits::PackageLimits;
use crate::slides::package::part_name::part_entry_key;
use crate::slides::package::path::is_safe_part_path;

const LOCAL_SIG: [u8; 4] = [0x50, 0x4b, 0x03, 0x04];
const CENTRAL_SIG: [u8; 4] = [0x50, 0x4b, 0x01, 0x02];
const EOCD_SIG: [u8; 4] = [0x50, 0x4b, 0x05, 0x06];
const EOCD64_SIG: [u8; 4] = [0x50, 0x4b, 0x06, 0x06];
const LOCATOR_SIG: [u8; 4] = [0x50, 0x4b, 0x06, 0x07];
const DESCRIPTOR_SIG: [u8; 4] = [0x50, 0x4b, 0x07, 0x08];
const LOCAL_LEN: usize = 30;
const CENTRAL_LEN: usize = 46;
const EOCD_LEN: usize = 22;
const STORED: u16 = 0;
const DEFLATED: u16 = 8;
const FLAG_ENCRYPTED: u16 = 0x1;
const FLAG_DESCRIPTOR: u16 = 0x8;
const FLAG_UTF8: u16 = 0x800;
const INFLATE_CHUNK: usize = 64 * 1024;
const RATIO_FLOOR: u64 = 1 << 20;
pub const RETAINED_DIR: &str = "recovered/";
pub const RETAINED_EXTENSION: &str = "retained";
const MAX_CHOOSING_BYTES: u64 = 256 << 20;
const MAX_SCRUBBED_NAME: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum ContainerFaultKind {
    DirectoryRebuilt,
    BytesAroundArchive,
    Truncated,
    ChecksumMismatch,
    DuplicateEntry,
    UnsafeName,
    OverLimit,
    Unreadable,
    TooManyEntries,
}

impl ContainerFaultKind {
    pub fn code(self) -> &'static str {
        match self {
            Self::DirectoryRebuilt => "SLIDES-REC-0101",
            Self::BytesAroundArchive => "SLIDES-REC-0102",
            Self::Truncated => "SLIDES-REC-0103",
            Self::ChecksumMismatch => "SLIDES-REC-0104",
            Self::DuplicateEntry => "SLIDES-REC-0105",
            Self::UnsafeName => "SLIDES-REC-0106",
            Self::OverLimit => "SLIDES-REC-0107",
            Self::Unreadable => "SLIDES-REC-0108",
            Self::TooManyEntries => "SLIDES-REC-0109",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ContainerFault {
    pub kind: ContainerFaultKind,
    pub entry: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetainedEntry {
    pub stored_as: String,
    pub original: String,
    pub why: ContainerFaultKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Salvaged {
    pub image: Vec<u8>,
    pub faults: Vec<ContainerFault>,
    pub retained: Vec<RetainedEntry>,
    pub suspect: BTreeSet<String>,
}

pub fn scrub_name(name: &str) -> String {
    name.chars()
        .filter(|c| !c.is_control())
        .take(MAX_SCRUBBED_NAME)
        .collect()
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    let s = b.get(at..at.checked_add(2)?)?;
    Some(u16::from_le_bytes(s.try_into().ok()?))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    let s = b.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes(s.try_into().ok()?))
}

fn u64_at(b: &[u8], at: usize) -> Option<u64> {
    let s = b.get(at..at.checked_add(8)?)?;
    Some(u64::from_le_bytes(s.try_into().ok()?))
}

fn find_sig(b: &[u8], from: usize, sig: [u8; 4]) -> Option<usize> {
    let rest = b.get(from..)?;
    rest.windows(4)
        .position(|w| w == sig)
        .and_then(|i| from.checked_add(i))
}

fn find_eocd_tolerant(b: &[u8]) -> Option<usize> {
    let last = b.len().checked_sub(EOCD_LEN)?;
    (0..=last)
        .rev()
        .find(|&at| b.get(at..at.saturating_add(4)) == Some(&EOCD_SIG[..]))
}

#[derive(Debug, Clone)]
struct Candidate {
    name: Vec<u8>,
    flags: u16,
    method: u16,
    header: usize,
    data: usize,
    compressed: Option<u64>,
    uncompressed: Option<u64>,
    crc: Option<u32>,
}

fn local_header(b: &[u8], at: usize) -> Option<Candidate> {
    if b.get(at..at.checked_add(4)?)? != LOCAL_SIG {
        return None;
    }
    let flags = u16_at(b, at.checked_add(6)?)?;
    let method = u16_at(b, at.checked_add(8)?)?;
    let crc = u32_at(b, at.checked_add(14)?)?;
    let compressed = u32_at(b, at.checked_add(18)?)?;
    let uncompressed = u32_at(b, at.checked_add(22)?)?;
    let name_len = usize::from(u16_at(b, at.checked_add(26)?)?);
    let extra_len = usize::from(u16_at(b, at.checked_add(28)?)?);
    if name_len == 0 {
        return None;
    }
    let name_at = at.checked_add(LOCAL_LEN)?;
    let name = b.get(name_at..name_at.checked_add(name_len)?)?.to_vec();
    let data = name_at.checked_add(name_len)?.checked_add(extra_len)?;
    if data > b.len() {
        return None;
    }
    let sized = flags & FLAG_DESCRIPTOR == 0 && compressed != u32::MAX && uncompressed != u32::MAX;
    Some(Candidate {
        name,
        flags,
        method,
        header: at,
        data,
        compressed: sized.then_some(u64::from(compressed)),
        uncompressed: sized.then_some(u64::from(uncompressed)),
        crc: (flags & FLAG_DESCRIPTOR == 0).then_some(crc),
    })
}

struct Directory {
    entries: Vec<Candidate>,
    complete: bool,
    around: bool,
    too_many: bool,
}

fn zip64_extra(
    extra: &[u8],
    sizes: (u32, u32),
    offset: u32,
) -> (Option<u64>, Option<u64>, Option<u64>) {
    let mut rest = extra;
    while let (Some(id), Some(len)) = (u16_at(rest, 0), u16_at(rest, 2)) {
        let end = 4usize.saturating_add(usize::from(len));
        let body = rest.get(4..end).unwrap_or_default();
        if id == 1 {
            let mut at = 0usize;
            let mut next = |wanted: bool| {
                if !wanted {
                    return None;
                }
                let value = u64_at(body, at);
                at = at.saturating_add(8);
                value
            };
            let uncompressed = next(sizes.0 == u32::MAX);
            let compressed = next(sizes.1 == u32::MAX);
            let local = next(offset == u32::MAX);
            return (uncompressed, compressed, local);
        }
        rest = rest.get(end..).unwrap_or_default();
    }
    (None, None, None)
}

fn read_directory(b: &[u8], limits: &PackageLimits) -> Option<Directory> {
    let eocd = find_eocd_tolerant(b)?;
    let mut declared = u64::from(u16_at(b, eocd.checked_add(10)?)?);
    let mut size = u64::from(u32_at(b, eocd.checked_add(12)?)?);
    let mut offset = u64::from(u32_at(b, eocd.checked_add(16)?)?);
    let comment = u64::from(u16_at(b, eocd.checked_add(20)?)?);
    let mut end = eocd;
    if (declared == 0xFFFF || size == u64::from(u32::MAX) || offset == u64::from(u32::MAX))
        && let Some(locator) = eocd.checked_sub(20)
        && b.get(locator..locator.saturating_add(4)) == Some(&LOCATOR_SIG[..])
        && let Some(record) =
            u64_at(b, locator.saturating_add(8)).and_then(|r| usize::try_from(r).ok())
        && b.get(record..record.saturating_add(4)) == Some(&EOCD64_SIG[..])
    {
        declared = u64_at(b, record.checked_add(32)?)?;
        size = u64_at(b, record.checked_add(40)?)?;
        offset = u64_at(b, record.checked_add(48)?)?;
        end = record;
    }
    let trailing = (eocd as u64)
        .saturating_add(EOCD_LEN as u64)
        .saturating_add(comment)
        != b.len() as u64;

    let start = end.checked_sub(usize::try_from(size).ok()?)?;
    if b.get(start..start.checked_add(4)?) != Some(&CENTRAL_SIG[..]) {
        return None;
    }
    let shift = (start as u64).checked_sub(offset);
    let mut entries = Vec::new();
    let mut at = start;
    let mut seen = 0u64;
    let mut clean = true;
    let mut too_many = false;
    while at < end {
        if b.get(at..at.saturating_add(4)) != Some(&CENTRAL_SIG[..]) {
            clean = false;
            break;
        }
        if entries.len() >= limits.max_entries {
            too_many = true;
            break;
        }
        seen = seen.saturating_add(1);
        let Some(next) = record_end(b, at) else {
            clean = false;
            break;
        };
        match central_record(b, at, shift) {
            Some(candidate) => entries.push(candidate),
            None => clean = false,
        }
        at = next;
    }
    Some(Directory {
        entries,
        complete: clean && at == end && seen == declared,
        around: trailing || shift != Some(0),
        too_many,
    })
}

fn record_end(b: &[u8], at: usize) -> Option<usize> {
    let name = usize::from(u16_at(b, at.checked_add(28)?)?);
    let extra = usize::from(u16_at(b, at.checked_add(30)?)?);
    let comment = usize::from(u16_at(b, at.checked_add(32)?)?);
    at.checked_add(CENTRAL_LEN)?
        .checked_add(name)?
        .checked_add(extra)?
        .checked_add(comment)
}

fn central_record(b: &[u8], at: usize, shift: Option<u64>) -> Option<Candidate> {
    let flags = u16_at(b, at.checked_add(8)?)?;
    let method = u16_at(b, at.checked_add(10)?)?;
    let crc = u32_at(b, at.checked_add(16)?)?;
    let compressed = u32_at(b, at.checked_add(20)?)?;
    let uncompressed = u32_at(b, at.checked_add(24)?)?;
    let name_len = usize::from(u16_at(b, at.checked_add(28)?)?);
    let extra_len = usize::from(u16_at(b, at.checked_add(30)?)?);
    let local = u32_at(b, at.checked_add(42)?)?;
    let name_at = at.checked_add(CENTRAL_LEN)?;
    let name = b.get(name_at..name_at.checked_add(name_len)?)?.to_vec();
    let extra_at = name_at.checked_add(name_len)?;
    let extra = b.get(extra_at..extra_at.checked_add(extra_len)?)?;
    let (big_uncompressed, big_compressed, big_local) =
        zip64_extra(extra, (uncompressed, compressed), local);
    let local = big_local.unwrap_or(u64::from(local));
    let local = usize::try_from(local.checked_add(shift?)?).ok()?;
    if b.get(local..local.checked_add(4)?) != Some(&LOCAL_SIG[..]) {
        return None;
    }
    let name_in_local = usize::from(u16_at(b, local.checked_add(26)?)?);
    let extra_in_local = usize::from(u16_at(b, local.checked_add(28)?)?);
    let data = local
        .checked_add(LOCAL_LEN)?
        .checked_add(name_in_local)?
        .checked_add(extra_in_local)?;
    if data > b.len() {
        return None;
    }
    Some(Candidate {
        name,
        flags,
        method,
        header: local,
        data,
        compressed: Some(big_compressed.unwrap_or(u64::from(compressed))),
        uncompressed: Some(big_uncompressed.unwrap_or(u64::from(uncompressed))),
        crc: Some(crc),
    })
}

#[derive(Debug, Clone, Copy, Default)]
struct Inflated {
    consumed: u64,
    produced: u64,
    crc: u32,
    complete: bool,
    over_cap: bool,
}

fn inflate(data: &[u8], cap: u64, mut sink: impl FnMut(&[u8])) -> Inflated {
    let mut state = Decompress::new(false);
    let mut crc = Crc::new();
    let mut buffer = vec![0u8; INFLATE_CHUNK];
    let mut out = Inflated::default();
    loop {
        let input = usize::try_from(state.total_in())
            .ok()
            .and_then(|at| data.get(at..))
            .unwrap_or_default();
        let before_out = state.total_out();
        let before_in = state.total_in();
        let status = state.decompress(input, &mut buffer, FlushDecompress::None);
        let produced = usize::try_from(state.total_out().saturating_sub(before_out)).unwrap_or(0);
        let chunk = buffer.get(..produced).unwrap_or_default();
        let room = usize::try_from(cap.saturating_sub(out.produced)).unwrap_or(usize::MAX);
        if chunk.len() > room {
            let kept = chunk.get(..room).unwrap_or_default();
            crc.update(kept);
            sink(kept);
            out.produced = out.produced.saturating_add(kept.len() as u64);
            out.over_cap = true;
            break;
        }
        crc.update(chunk);
        sink(chunk);
        out.produced = out.produced.saturating_add(chunk.len() as u64);
        match status {
            Ok(Status::StreamEnd) => {
                out.complete = true;
                break;
            }
            Ok(_) if produced == 0 && state.total_in() == before_in => break,
            Ok(_) => {}
            Err(_) => break,
        }
    }
    out.consumed = state.total_in();
    out.crc = crc.sum();
    out
}

fn next_record_after(b: &[u8], from: usize) -> usize {
    let rest = b.get(from..).unwrap_or_default();
    rest.windows(4)
        .position(|w| w == LOCAL_SIG || w == CENTRAL_SIG || w == DESCRIPTOR_SIG || w == EOCD_SIG)
        .map_or(b.len(), |i| from.saturating_add(i))
}

fn descriptor_crc(b: &[u8], at: usize) -> Option<u32> {
    let at = if b.get(at..at.checked_add(4)?) == Some(&DESCRIPTOR_SIG[..]) {
        at.checked_add(4)?
    } else {
        at
    };
    u32_at(b, at)
}

#[derive(Debug, Clone)]
struct Read {
    candidate: Candidate,
    scanned: bool,
    span: std::ops::Range<usize>,
    produced: u64,
    crc: u32,
    whole: bool,
    mismatch: bool,
    over_limit: bool,
    unreadable: bool,
}

fn measure(b: &[u8], candidate: Candidate, limits: &PackageLimits, budget: &mut u64) -> Read {
    let start = candidate.data;
    let available = b.get(start..).unwrap_or_default();
    let claimed = candidate
        .compressed
        .and_then(|c| usize::try_from(c).ok())
        .filter(|c| *c <= available.len());
    let mut read = Read {
        scanned: false,
        span: start..start,
        produced: 0,
        crc: 0,
        whole: false,
        mismatch: false,
        over_limit: false,
        unreadable: false,
        candidate,
    };
    let flags = read.candidate.flags;
    let method = read.candidate.method;
    if flags & FLAG_ENCRYPTED != 0 || (method != STORED && method != DEFLATED) {
        read.unreadable = true;
        read.span = start..claimed.map_or_else(|| next_record_after(b, start), |c| start + c);
        *budget = budget.saturating_sub(read.span.len() as u64);
        return read;
    }
    if method == DEFLATED
        && let (Some(claim), Some(out)) = (claimed, read.candidate.uncompressed)
    {
        let ratio_over = out
            .checked_div(claim as u64)
            .is_some_and(|r| r > limits.max_expansion_ratio)
            && out > RATIO_FLOOR;
        if ratio_over || out > *budget {
            read.span = start..start + claim;
            read.over_limit = true;
            return read;
        }
    }
    if method == STORED {
        if *budget == 0 {
            read.over_limit = true;
            return read;
        }
        let end = claimed.map_or_else(|| next_record_after(b, start), |c| start + c);
        let data = b.get(start..end).unwrap_or_default();
        read.span = start..end;
        if data.len() as u64 > *budget {
            *budget = 0;
            read.over_limit = true;
            return read;
        }
        let mut crc = Crc::new();
        crc.update(data);
        read.crc = crc.sum();
        read.produced = data.len() as u64;
        read.whole = claimed.is_some() || flags & FLAG_DESCRIPTOR != 0;
        *budget = budget.saturating_sub(read.produced);
        let wanted = read.candidate.crc.or_else(|| descriptor_crc(b, end));
        read.mismatch = wanted.is_some_and(|w| w != read.crc)
            || read
                .candidate
                .uncompressed
                .is_some_and(|u| u != read.produced);
        return read;
    }
    let input_len = claimed.unwrap_or(available.len());
    let ratio_cap = (input_len as u64)
        .saturating_mul(limits.max_expansion_ratio)
        .max(RATIO_FLOOR);
    let cap = ratio_cap.min(*budget);
    let input = available.get(..input_len).unwrap_or(available);
    let mut seen = inflate(input, cap, |_| {});
    let mut spent = seen.produced.max(seen.consumed);
    if !seen.complete && !seen.over_cap && claimed.is_some() {
        let again = inflate(available, cap, |_| {});
        spent = spent.saturating_add(again.produced.max(again.consumed));
        if again.complete {
            seen = again;
        }
    }
    read.crc = seen.crc;
    read.produced = seen.produced;
    let used = usize::try_from(seen.consumed).unwrap_or(usize::MAX);
    *budget = budget.saturating_sub(spent);
    if seen.over_cap {
        read.span = start..start.saturating_add(input_len);
        read.over_limit = true;
        return read;
    }
    read.span = start..start.saturating_add(used.min(available.len()));
    read.whole = seen.complete;
    if seen.complete {
        let wanted = read
            .candidate
            .crc
            .or_else(|| descriptor_crc(b, read.span.end));
        let wrong_crc = wanted.is_some_and(|w| w != seen.crc);
        let wrong_size = read
            .candidate
            .uncompressed
            .is_some_and(|u| u != seen.produced);
        read.mismatch = wrong_crc || wrong_size;
    }
    read
}

fn inflate_all(b: &[u8], read: &Read, cap: u64) -> Vec<u8> {
    let data = b.get(read.span.clone()).unwrap_or_default();
    if read.candidate.method == STORED {
        return data.to_vec();
    }
    let mut out = Vec::new();
    inflate(data, cap, |chunk| out.extend_from_slice(chunk));
    out
}

fn scan_local_headers(
    b: &[u8],
    limits: &PackageLimits,
    budget: &mut u64,
    covered: &mut [std::ops::Range<usize>],
    out: &mut Vec<Read>,
    too_many: &mut bool,
) {
    covered.sort_by_key(|r| r.start);
    let mut at = 0usize;
    let mut next_covered = 0usize;
    while let Some(found) = find_sig(b, at, LOCAL_SIG) {
        while covered.get(next_covered).is_some_and(|r| r.end <= found) {
            next_covered += 1;
        }
        if let Some(span) = covered.get(next_covered)
            && span.start <= found
        {
            at = span.end.max(found.saturating_add(4));
            continue;
        }
        let Some(candidate) = local_header(b, found) else {
            at = found.saturating_add(4);
            continue;
        };
        if out.len() >= limits.max_entries {
            *too_many = true;
            return;
        }
        let mut read = measure(b, candidate, limits, budget);
        read.scanned = true;
        at = read.span.end.max(found.saturating_add(4));
        out.push(read);
    }
}

#[derive(Default)]
struct ImageWriter {
    bytes: Vec<u8>,
    central: Vec<u8>,
    entries: u32,
}

#[derive(Clone, Copy)]
struct ImageEntry<'a> {
    name: &'a str,
    method: u16,
    crc: u32,
    data: &'a [u8],
    uncompressed: u64,
}

impl ImageWriter {
    fn add(&mut self, e: ImageEntry<'_>) -> bool {
        let offset = self.bytes.len() as u64;
        let name = e.name.as_bytes();
        let (Ok(name_len), Ok(compressed), Ok(uncompressed), Ok(local)) = (
            u16::try_from(name.len()),
            u32::try_from(e.data.len()),
            u32::try_from(e.uncompressed),
            u32::try_from(offset),
        ) else {
            return false;
        };
        if offset.saturating_add(e.data.len() as u64) > u64::from(u32::MAX >> 1)
            || self.entries >= u32::from(u16::MAX) - 1
            || compressed == u32::MAX
            || uncompressed == u32::MAX
        {
            return false;
        }
        let flags: u16 = if e.name.is_ascii() { 0 } else { FLAG_UTF8 };
        let common = |out: &mut Vec<u8>| {
            out.extend_from_slice(&20u16.to_le_bytes());
            out.extend_from_slice(&flags.to_le_bytes());
            out.extend_from_slice(&e.method.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0x0021u16.to_le_bytes());
            out.extend_from_slice(&e.crc.to_le_bytes());
            out.extend_from_slice(&compressed.to_le_bytes());
            out.extend_from_slice(&uncompressed.to_le_bytes());
            out.extend_from_slice(&name_len.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
        };
        self.bytes.extend_from_slice(&LOCAL_SIG);
        common(&mut self.bytes);
        self.bytes.extend_from_slice(name);
        self.bytes.extend_from_slice(e.data);

        self.central.extend_from_slice(&CENTRAL_SIG);
        self.central.extend_from_slice(&20u16.to_le_bytes());
        common(&mut self.central);
        self.central.extend_from_slice(&0u16.to_le_bytes());
        self.central.extend_from_slice(&0u16.to_le_bytes());
        self.central.extend_from_slice(&0u16.to_le_bytes());
        self.central.extend_from_slice(&0u32.to_le_bytes());
        self.central.extend_from_slice(&local.to_le_bytes());
        self.central.extend_from_slice(name);
        self.entries += 1;
        true
    }

    fn finish(mut self) -> Vec<u8> {
        let offset = u32::try_from(self.bytes.len()).unwrap_or(u32::MAX);
        let size = u32::try_from(self.central.len()).unwrap_or(u32::MAX);
        let count = u16::try_from(self.entries).unwrap_or(u16::MAX);
        self.bytes.append(&mut self.central);
        self.bytes.extend_from_slice(&EOCD_SIG);
        self.bytes.extend_from_slice(&[0u8; 4]);
        self.bytes.extend_from_slice(&count.to_le_bytes());
        self.bytes.extend_from_slice(&count.to_le_bytes());
        self.bytes.extend_from_slice(&size.to_le_bytes());
        self.bytes.extend_from_slice(&offset.to_le_bytes());
        self.bytes.extend_from_slice(&0u16.to_le_bytes());
        self.bytes
    }
}

pub fn retained_name(ordinal: usize, original: &str) -> String {
    const TAIL: usize = 48;
    let clean: String = original
        .chars()
        .map(|c| match c {
            'A'..='Z' | 'a'..='z' | '0'..='9' | '_' | '-' | '.' => c,
            _ => '_',
        })
        .collect();
    let clean = clean.replace("..", "__");
    let tail = clean.get(clean.len().saturating_sub(TAIL)..).unwrap_or("");
    format!("{RETAINED_DIR}{ordinal:05}-{tail}.{RETAINED_EXTENSION}")
}

pub fn salvage(
    bytes: &[u8],
    limits: PackageLimits,
    accepts: impl Fn(&str, &[u8]) -> bool,
) -> Result<Salvaged, PackageError> {
    let input_len = bytes.len() as u64;
    if input_len > limits.max_input_bytes {
        return Err(PackageError::InputTooLarge {
            size: input_len,
            limit: limits.max_input_bytes,
        });
    }
    let mut faults = BTreeSet::new();
    let mut note = |kind: ContainerFaultKind, entry: &str| {
        faults.insert(ContainerFault {
            kind,
            entry: scrub_name(entry),
        });
    };

    let mut budget = limits.max_total_uncompressed;
    let mut reads: Vec<Read> = Vec::new();
    let mut covered = Vec::new();
    let mut too_many = false;
    let directory = read_directory(bytes, &limits);
    let complete = directory.as_ref().is_some_and(|d| d.complete);
    let around = directory.as_ref().is_some_and(|d| d.around);
    match directory {
        None => note(ContainerFaultKind::DirectoryRebuilt, ""),
        Some(directory) => {
            if directory.around {
                note(ContainerFaultKind::BytesAroundArchive, "");
            }
            too_many |= directory.too_many;
            if !directory.complete {
                note(ContainerFaultKind::DirectoryRebuilt, "");
            }
            for candidate in directory.entries {
                if let Some(local) = local_header(bytes, candidate.header)
                    && local.compressed.is_some()
                    && (local.compressed != candidate.compressed
                        || local.uncompressed != candidate.uncompressed)
                {
                    note(
                        ContainerFaultKind::ChecksumMismatch,
                        &String::from_utf8_lossy(&candidate.name),
                    );
                }
                let read = measure(bytes, candidate, &limits, &mut budget);
                covered.push(read.candidate.header..read.span.end);
                reads.push(read);
            }
        }
    }
    if !complete || around {
        let found_by_directory = reads.len();
        scan_local_headers(
            bytes,
            &limits,
            &mut budget,
            &mut covered,
            &mut reads,
            &mut too_many,
        );
        if reads.len() > found_by_directory {
            note(ContainerFaultKind::DirectoryRebuilt, "");
        }
    }
    if too_many {
        note(ContainerFaultKind::TooManyEntries, "");
    }
    reads.sort_by_key(|r| r.span.start);
    reads.retain(|r| !r.candidate.name.ends_with(b"/"));
    let mut reach = 0usize;
    reads.retain(|r| {
        let inside = !r.scanned && r.span.end <= reach && r.span.start < reach;
        if r.scanned {
            reach = reach.max(r.span.end);
        }
        !inside
    });
    if reads.is_empty() {
        return Err(PackageError::NotAPackage);
    }

    let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    let mut names = Vec::with_capacity(reads.len());
    for (i, read) in reads.iter().enumerate() {
        let name = std::str::from_utf8(&read.candidate.name).ok();
        let usable = name.filter(|n| n.len() <= limits.max_path_bytes && is_safe_part_path(n));
        names.push(usable.map(str::to_owned));
        if let Some(name) = usable {
            groups.entry(part_entry_key(name)).or_default().push(i);
        }
    }
    let mut chosen = BTreeSet::new();
    let choosing_budget = std::cell::Cell::new(limits.max_total_uncompressed);
    for group in groups.values() {
        let best = group.iter().rev().copied().find(|&i| {
            reads.get(i).is_some_and(|r| {
                if r.unreadable || r.over_limit || !r.whole {
                    return false;
                }
                if group.len() == 1 {
                    return true;
                }
                if r.produced > MAX_CHOOSING_BYTES || choosing_budget.get() < r.produced {
                    return false;
                }
                choosing_budget.set(choosing_budget.get() - r.produced);
                let name = names.get(i).and_then(Option::as_deref).unwrap_or_default();
                accepts(name, &inflate_all(bytes, r, r.produced))
            })
        });
        let fallback = || {
            group
                .iter()
                .rev()
                .copied()
                .find(|&i| reads.get(i).is_some_and(|r| !r.unreadable && !r.over_limit))
        };
        if let Some(pick) = best.or_else(fallback) {
            chosen.insert(pick);
        }
    }

    let mut image = ImageWriter::default();
    let mut retained = Vec::new();
    let mut suspect = BTreeSet::new();
    for (i, read) in reads.iter().enumerate() {
        let raw_name = String::from_utf8_lossy(&read.candidate.name);
        let shown = scrub_name(&raw_name);
        let name = names.get(i).and_then(Option::as_deref);
        let data = bytes.get(read.span.clone()).unwrap_or_default();
        if let (Some(name), true) = (name, chosen.contains(&i)) {
            if read.whole && read.mismatch {
                note(ContainerFaultKind::ChecksumMismatch, name);
                suspect.insert(name.to_owned());
            }
            let added = if read.whole {
                image.add(ImageEntry {
                    name,
                    method: read.candidate.method,
                    crc: read.crc,
                    data,
                    uncompressed: read.produced,
                })
            } else {
                note(ContainerFaultKind::Truncated, name);
                suspect.insert(name.to_owned());
                let content = inflate_all(bytes, read, read.produced);
                let mut crc = Crc::new();
                crc.update(&content);
                let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
                let written = encoder
                    .write_all(&content)
                    .ok()
                    .and_then(|()| encoder.finish().ok());
                written.is_some_and(|deflated| {
                    image.add(ImageEntry {
                        name,
                        method: DEFLATED,
                        crc: crc.sum(),
                        data: &deflated,
                        uncompressed: content.len() as u64,
                    })
                })
            };
            if !added {
                note(ContainerFaultKind::OverLimit, name);
            }
            continue;
        }
        let why = if name.is_none() {
            ContainerFaultKind::UnsafeName
        } else if read.over_limit {
            ContainerFaultKind::OverLimit
        } else if read.unreadable {
            ContainerFaultKind::Unreadable
        } else {
            ContainerFaultKind::DuplicateEntry
        };
        note(why, &shown);
        let stored_as = retained_name(i, &shown);
        let mut crc = Crc::new();
        crc.update(data);
        let added = image.add(ImageEntry {
            name: &stored_as,
            method: STORED,
            crc: crc.sum(),
            data,
            uncompressed: data.len() as u64,
        });
        if added {
            retained.push(RetainedEntry {
                stored_as,
                original: shown,
                why,
            });
        }
    }
    Ok(Salvaged {
        image: image.finish(),
        faults: faults.into_iter().collect(),
        retained,
        suspect,
    })
}

#[cfg(test)]
mod tests;
