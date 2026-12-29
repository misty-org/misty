// Adapted from Spacedrive (Apache-2.0, Copyright 2026 Spacedrive Technology Inc.). See NOTICE.
//! A file's content identity, fast enough to compute for a whole drive: files of 100 KB or less are
//! hashed whole; larger ones hash their size, an 8 KB header, four 10 KB samples spread across them
//! and an 8 KB footer. BLAKE3, kept to 128 bits (64 collide too soon over millions of files). Two computers get the same identity for the same bytes, so duplicates show
//! across sources. It is a candidate, not proof: `full` hashes every byte when a check needs it.
use std::io::{self, Read, Seek, SeekFrom};

const WHOLE_UP_TO: u64 = 100 * 1024;
const HEADER: u64 = 8 * 1024;
const FOOTER: u64 = 8 * 1024;
const SAMPLE: u64 = 10 * 1024;
const SAMPLES: u64 = 4;

fn short(hash: blake3::Hash) -> String {
    hash.to_hex()[..32].to_owned()
}

fn read_at<R: Read + Seek>(
    reader: &mut R,
    at: u64,
    len: u64,
    hasher: &mut blake3::Hasher,
) -> io::Result<()> {
    reader.seek(SeekFrom::Start(at))?;
    let mut buffer = vec![0u8; len as usize];
    reader.read_exact(&mut buffer)?;
    hasher.update(&buffer);
    Ok(())
}

/// Whether an id covers every byte of a file this big, not samples of it.
pub fn covers_all(size: u64) -> bool {
    size <= WHOLE_UP_TO
}

pub fn sampled<R: Read + Seek>(reader: &mut R, size: u64) -> io::Result<String> {
    let mut hasher = blake3::Hasher::new();
    hasher.update(&size.to_le_bytes());
    if covers_all(size) {
        io::copy(&mut reader.take(size), &mut hasher)?;
        return Ok(short(hasher.finalize()));
    }
    read_at(reader, 0, HEADER, &mut hasher)?;
    let body = size - HEADER - FOOTER;
    let step = body / (SAMPLES + 1);
    for n in 1..=SAMPLES {
        let at = HEADER + step * n;
        let at = at.min(size - FOOTER - SAMPLE);
        read_at(reader, at, SAMPLE, &mut hasher)?;
    }
    read_at(reader, size - FOOTER, FOOTER, &mut hasher)?;
    Ok(short(hasher.finalize()))
}

pub fn full<R: Read>(reader: &mut R) -> io::Result<String> {
    let mut hasher = blake3::Hasher::new();
    io::copy(reader, &mut hasher)?;
    Ok(hasher.finalize().to_hex().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn small_files_hash_whole_and_big_ones_sample() {
        let small = vec![7u8; 1000];
        let a = sampled(&mut Cursor::new(&small), small.len() as u64).unwrap();
        let mut other = small.clone();
        other[500] = 8;
        let b = sampled(&mut Cursor::new(&other), other.len() as u64).unwrap();
        assert_ne!(a, b);
        assert_eq!(a.len(), 32);

        let big = vec![1u8; 2 * 1024 * 1024];
        let c = sampled(&mut Cursor::new(&big), big.len() as u64).unwrap();
        let d = sampled(&mut Cursor::new(&big), big.len() as u64).unwrap();
        assert_eq!(c, d);
        let mut changed = big.clone();
        let last = changed.len() - 1;
        changed[last] = 2;
        assert_ne!(
            c,
            sampled(&mut Cursor::new(&changed), changed.len() as u64).unwrap()
        );
    }
}
