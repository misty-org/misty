//! The checksums storages give for their files, worked out here over the bytes a copy carried, so
//! that a copy can be told from its original without reading it back. Google Drive and most buckets
//! say an MD5, OneDrive a QuickXorHash and Dropbox a hash over blocks of 4 MB. WebDAV and SFTP say
//! none.
use base64::{engine::general_purpose::STANDARD, Engine};
use md5::Md5;
use sha2::{Digest as _, Sha256};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SumKind {
    Md5,
    QuickXor,
    Blocks,
}

const BLOCK: usize = 4 * 1024 * 1024;
const XOR_BITS: u64 = 160;
const XOR_SHIFT: u64 = 11;

enum Summing {
    Md5(Md5),
    QuickXor {
        cells: [u8; 20],
        at: u64,
    },
    Blocks {
        whole: Sha256,
        block: Sha256,
        held: usize,
    },
}

pub struct Sum(Summing);

impl Sum {
    pub fn new(kind: SumKind) -> Self {
        Self(match kind {
            SumKind::Md5 => Summing::Md5(Md5::new()),
            SumKind::QuickXor => Summing::QuickXor {
                cells: [0; 20],
                at: 0,
            },
            SumKind::Blocks => Summing::Blocks {
                whole: Sha256::new(),
                block: Sha256::new(),
                held: 0,
            },
        })
    }

    pub fn update(&mut self, mut bytes: &[u8]) {
        match &mut self.0 {
            Summing::Md5(md5) => md5.update(bytes),
            Summing::QuickXor { cells, at } => {
                for byte in bytes {
                    let bit = (*at % XOR_BITS * XOR_SHIFT) % XOR_BITS;
                    let (cell, shift) = ((bit / 8) as usize, bit % 8);
                    let spread = u16::from(*byte) << shift;
                    cells[cell] ^= spread as u8;
                    cells[(cell + 1) % 20] ^= (spread >> 8) as u8;
                    *at += 1;
                }
            }
            Summing::Blocks { whole, block, held } => {
                while !bytes.is_empty() {
                    let (now, rest) = bytes.split_at(bytes.len().min(BLOCK - *held));
                    block.update(now);
                    *held += now.len();
                    bytes = rest;
                    if *held == BLOCK {
                        whole.update(block.finalize_reset());
                        *held = 0;
                    }
                }
            }
        }
    }

    /// The checksum, written the way its storage writes it.
    pub fn finish(self) -> String {
        match self.0 {
            Summing::Md5(md5) => hex(&md5.finalize()),
            Summing::QuickXor { mut cells, at } => {
                for (cell, byte) in cells[12..].iter_mut().zip(at.to_le_bytes()) {
                    *cell ^= byte;
                }
                STANDARD.encode(cells)
            }
            Summing::Blocks {
                mut whole,
                block,
                held,
            } => {
                if held > 0 {
                    whole.update(block.finalize());
                }
                hex(&whole.finalize())
            }
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// An MD5 as it is written, and nothing else a storage may call its version.
pub(crate) fn plain_md5(text: &str) -> Option<String> {
    let text = text.trim_matches('"');
    (text.len() == 32 && text.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .then(|| text.to_ascii_lowercase())
}

/// The checksums of one file's bytes, for the ends of a copy that give one.
pub struct Summed(Vec<(SumKind, Sum)>);

impl Summed {
    pub fn of(ends: impl IntoIterator<Item = Option<SumKind>>) -> Self {
        let mut kinds: Vec<SumKind> = Vec::new();
        for kind in ends.into_iter().flatten() {
            if !kinds.contains(&kind) {
                kinds.push(kind);
            }
        }
        Self(
            kinds
                .into_iter()
                .map(|kind| (kind, Sum::new(kind)))
                .collect(),
        )
    }

    pub fn update(&mut self, bytes: &[u8]) {
        for (_, sum) in &mut self.0 {
            sum.update(bytes);
        }
    }

    pub fn finish(self) -> Sums {
        Sums(
            self.0
                .into_iter()
                .map(|(kind, sum)| (kind, sum.finish()))
                .collect(),
        )
    }
}

pub struct Sums(Vec<(SumKind, String)>);

impl Sums {
    pub fn get(&self, kind: SumKind) -> Option<&str> {
        self.0
            .iter()
            .find(|(known, _)| *known == kind)
            .map(|(_, sum)| sum.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sum(kind: SumKind, bytes: &[u8], piece: usize) -> String {
        let mut sum = Sum::new(kind);
        for piece in bytes.chunks(piece) {
            sum.update(piece);
        }
        sum.finish()
    }

    #[test]
    fn sums_are_the_ones_the_services_give() {
        assert_eq!(
            sum(SumKind::Md5, b"abc", 2),
            "900150983cd24fb0d6963f7d28e17f72"
        );
        assert_eq!(
            sum(SumKind::QuickXor, b"", 1),
            "AAAAAAAAAAAAAAAAAAAAAAAAAAA="
        );
        assert_eq!(
            sum(SumKind::QuickXor, &[0x4a], 1),
            "SgAAAAAAAAAAAAAAAQAAAAAAAAA="
        );
        assert_eq!(
            sum(SumKind::QuickXor, &[0xb5, 0xb4], 1),
            "taAFAAAAAAAAAAAAAgAAAAAAAAA="
        );
        assert_eq!(
            sum(SumKind::Blocks, b"", 1),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    #[test]
    fn blocks_are_summed_one_by_one_however_the_bytes_come() {
        let bytes: Vec<u8> = (0..BLOCK + 5).map(|at| (at / 7) as u8).collect();
        let mut whole = Sha256::new();
        for block in bytes.chunks(BLOCK) {
            whole.update(Sha256::digest(block));
        }
        let expected = hex(&whole.finalize());
        for piece in [BLOCK + 5, BLOCK, 1_000_003] {
            assert_eq!(sum(SumKind::Blocks, &bytes, piece), expected);
        }
        for kind in [SumKind::Md5, SumKind::QuickXor] {
            assert_eq!(sum(kind, &bytes, bytes.len()), sum(kind, &bytes, 1_000_003));
        }
    }

    #[test]
    fn only_an_md5_is_taken_for_one() {
        let md5 = "900150983CD24FB0D6963F7D28E17F72";
        assert_eq!(
            plain_md5(&format!("\"{md5}\"")),
            Some(md5.to_ascii_lowercase())
        );
        assert_eq!(plain_md5(&format!("{md5}-3")), None);
        assert_eq!(plain_md5("e12"), None);
    }

    #[test]
    fn each_end_is_summed_once() {
        let mut summed = Summed::of([Some(SumKind::Md5), None, Some(SumKind::Md5)]);
        assert_eq!(summed.0.len(), 1);
        summed.update(b"abc");
        let sums = summed.finish();
        assert!(sums.get(SumKind::Md5).is_some() && sums.get(SumKind::Blocks).is_none());
    }
}
