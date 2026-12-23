// Adapted from Kura (MIT, Copyright (c) 2026 Kura contributors). See NOTICE.
//! Where the items in a macOS Trash came from, read from the `.DS_Store` Finder keeps there. The
//! file is a small heap of blocks holding a tree of records, each a name, a four letter code and a
//! value. `ptbL` is the folder an item was in, from the top of its drive, and `ptbN` its name there.
//!
//! Anyone could have written the file, so nothing in it is trusted: every offset and length is
//! checked against the bytes there are, blocks are visited once, and what can't be read is left
//! out. The answers are only names; whoever uses them still goes through Files' own checks.
use std::collections::{HashMap, HashSet};

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(super) const LARGEST: u64 = 32 << 20;
const BLOCKS_MOST: usize = 1 << 16;
const RECORDS_MOST: usize = 200_000;
const DEEPEST: usize = 32;

/// The folder an item was in, from the top of its drive, and the name it had.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Origin {
    pub folder: Option<String>,
    pub name: Option<String>,
}

struct Reader<'a> {
    bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let taken = self.bytes.get(..count)?;
        self.bytes = &self.bytes[count..];
        Some(taken)
    }

    fn number(&mut self) -> Option<u32> {
        let bytes: [u8; 4] = self.take(4)?.try_into().ok()?;
        Some(u32::from_be_bytes(bytes))
    }

    fn count(&mut self) -> Option<usize> {
        usize::try_from(self.number()?).ok()
    }

    fn text(&mut self) -> Option<String> {
        let units = self.count()?;
        let bytes = self.take(units.checked_mul(2)?)?;
        let units: Vec<u16> = bytes
            .chunks_exact(2)
            .map(|pair| u16::from_be_bytes([pair[0], pair[1]]))
            .collect();
        Some(String::from_utf16_lossy(&units))
    }
}

struct Store<'a> {
    bytes: &'a [u8],
    blocks: Vec<u32>,
}

/// Places in the file are counted from its fifth byte.
fn at(bytes: &[u8], offset: u32) -> Option<&[u8]> {
    bytes.get(usize::try_from(offset).ok()?.checked_add(4)?..)
}

impl<'a> Store<'a> {
    /// The store, and the block that says where its tree starts.
    fn open(bytes: &'a [u8]) -> Option<(Self, u32)> {
        let mut head = Reader { bytes };
        if head.number()? != 1 || head.take(4)? != b"Bud1" {
            return None;
        }
        let root = head.number()?;
        let mut root = Reader {
            bytes: at(bytes, root)?,
        };
        let count = root.count()?;
        if count > BLOCKS_MOST {
            return None;
        }
        root.take(4)?;
        let mut blocks = Vec::new();
        for _ in 0..count {
            blocks.push(root.number()?);
        }
        let padding = count.next_multiple_of(256) - count;
        root.take(padding * 4)?;
        let folders = root.count()?;
        for _ in 0..folders.min(BLOCKS_MOST) {
            let length = usize::from(root.take(1)?[0]);
            let name = root.take(length)?;
            let block = root.number()?;
            if name == b"DSDB" {
                return Some((Self { bytes, blocks }, block));
            }
        }
        None
    }

    fn block(&self, id: u32) -> Option<Reader<'a>> {
        let address = *self.blocks.get(usize::try_from(id).ok()?)?;
        let size = 1usize.checked_shl(address & 0x1f)?;
        let bytes = at(self.bytes, address & !0x1f)?;
        Some(Reader {
            bytes: &bytes[..size.min(bytes.len())],
        })
    }
}

#[derive(Default)]
struct Reading {
    found: HashMap<String, Origin>,
    seen: HashSet<u32>,
    records: usize,
}

impl Reading {
    fn node(&mut self, store: &Store<'_>, id: u32, depth: usize) -> Option<()> {
        if depth > DEEPEST || !self.seen.insert(id) {
            return None;
        }
        let mut node = store.block(id)?;
        let last = node.number()?;
        let count = node.count()?;
        for _ in 0..count {
            self.records += 1;
            if self.records > RECORDS_MOST {
                return None;
            }
            if last != 0 {
                let child = node.number()?;
                let _ = self.node(store, child, depth + 1);
            }
            self.record(&mut node)?;
        }
        if last != 0 {
            let _ = self.node(store, last, depth + 1);
        }
        Some(())
    }

    fn record(&mut self, node: &mut Reader<'_>) -> Option<()> {
        let name = node.text()?;
        let code = node.take(4)?;
        let value = match node.take(4)? {
            b"ustr" => Some(node.text()?),
            b"blob" => {
                let length = node.count()?;
                node.take(length)?;
                None
            }
            b"bool" => {
                node.take(1)?;
                None
            }
            b"long" | b"shor" | b"type" => {
                node.take(4)?;
                None
            }
            b"comp" | b"dutc" => {
                node.take(8)?;
                None
            }
            _ => return None,
        };
        match (code, value) {
            (b"ptbL", Some(folder)) => self.found.entry(name).or_default().folder = Some(folder),
            (b"ptbN", Some(was)) => self.found.entry(name).or_default().name = Some(was),
            _ => {}
        }
        Some(())
    }
}

/// What the file says of each item in its Trash, by the item's name there. A damaged file answers
/// with as much as could be read.
pub(super) fn origins(bytes: &[u8]) -> HashMap<String, Origin> {
    let mut reading = Reading::default();
    if let Some((store, start)) = Store::open(bytes) {
        if let Some(root) = store.block(start).and_then(|mut start| start.number()) {
            let _ = reading.node(&store, root, 0);
        }
    }
    reading.found
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    fn text(text: &str) -> Vec<u8> {
        let units: Vec<u16> = text.encode_utf16().collect();
        let mut out = u32::try_from(units.len()).unwrap().to_be_bytes().to_vec();
        out.extend(units.iter().flat_map(|unit| unit.to_be_bytes()));
        out
    }

    fn record(name: &str, code: &[u8; 4], kind: &[u8; 4], value: &[u8]) -> Vec<u8> {
        [&text(name)[..], &code[..], &kind[..], value].concat()
    }

    fn node(last: u32, records: &[Vec<u8>]) -> Vec<u8> {
        let mut out = last.to_be_bytes().to_vec();
        out.extend(u32::try_from(records.len()).unwrap().to_be_bytes());
        out.extend(records.concat());
        out
    }

    /// Block 0 is the list of blocks, block 1 says where the tree starts, and the rest are nodes,
    /// the first of them its root.
    fn store(nodes: &[Vec<u8>]) -> Vec<u8> {
        const SIZE: usize = 4096;
        const BITS: u32 = 12;
        let mut start = 2u32.to_be_bytes().to_vec();
        start.extend([0; 16]);
        let mut blocks = vec![start];
        blocks.extend(nodes.iter().cloned());
        let place = |index: usize| u32::try_from((index + 1) * SIZE).unwrap();

        let mut list = u32::try_from(blocks.len() + 1)
            .unwrap()
            .to_be_bytes()
            .to_vec();
        list.extend([0; 4]);
        list.extend((place(0) | BITS).to_be_bytes());
        for index in 1..=blocks.len() {
            list.extend((place(index) | BITS).to_be_bytes());
        }
        list.extend(vec![0; (256 - blocks.len() - 1) * 4]);
        list.extend(1u32.to_be_bytes());
        list.push(4);
        list.extend(b"DSDB");
        list.extend(1u32.to_be_bytes());

        let mut out = 1u32.to_be_bytes().to_vec();
        out.extend(b"Bud1");
        out.extend(place(0).to_be_bytes());
        out.extend(u32::try_from(SIZE).unwrap().to_be_bytes());
        out.extend(place(0).to_be_bytes());
        for (index, block) in std::iter::once(&list).chain(&blocks).enumerate() {
            assert!(block.len() <= SIZE);
            out.resize(4 + (index + 1) * SIZE, 0);
            out.extend(block);
        }
        out.resize(4 + (blocks.len() + 2) * SIZE, 0);
        out
    }

    /// A file as Finder writes it, for items with the folder each was in and the name it had.
    pub(in crate::files) fn trash_store(items: &[(&str, &str, &str)]) -> Vec<u8> {
        let records: Vec<_> = items
            .iter()
            .flat_map(|(name, folder, was)| {
                [
                    record(name, b"Iloc", b"blob", &[0, 0, 0, 2, 9, 9]),
                    record(name, b"ptbL", b"ustr", &text(folder)),
                    record(name, b"ptbN", b"ustr", &text(was)),
                ]
            })
            .collect();
        store(&[node(0, &records)])
    }

    fn origin(folder: &str, name: &str) -> Origin {
        Origin {
            folder: Some(folder.into()),
            name: Some(name.into()),
        }
    }

    #[test]
    fn each_item_says_where_it_was() {
        let found = origins(&trash_store(&[
            ("a 2.txt", "Users/me/Documents/", "a.txt"),
            ("Fotos für uns", "", "Fotos für uns"),
        ]));
        assert_eq!(found.len(), 2);
        assert_eq!(found["a 2.txt"], origin("Users/me/Documents/", "a.txt"));
        assert_eq!(found["Fotos für uns"], origin("", "Fotos für uns"));
    }

    #[test]
    fn records_in_every_branch_are_read() {
        let put = |name: &str| record(name, b"ptbL", b"ustr", &text("Desk/"));
        let above = [&3u32.to_be_bytes()[..], &put("b")].concat();
        let found = origins(&store(&[
            node(4, &[above]),
            node(0, &[put("a")]),
            node(0, &[put("c")]),
        ]));
        let mut names: Vec<_> = found.into_keys().collect();
        names.sort();
        assert_eq!(names, ["a", "b", "c"]);
    }

    #[test]
    fn a_tree_that_goes_round_ends() {
        let around = [
            &2u32.to_be_bytes()[..],
            &record("a", b"ptbL", b"ustr", &text("D/")),
        ]
        .concat();
        let found = origins(&store(&[node(2, &[around])]));
        assert_eq!(found.len(), 1);
    }

    #[test]
    fn counts_and_lengths_it_cannot_hold_are_not_believed() {
        let mut many = node(0, &[]);
        many[4..8].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(origins(&store(&[many])).is_empty());
        let long = [&u32::MAX.to_be_bytes()[..], b"ptbL", b"ustr"].concat();
        assert!(origins(&store(&[node(0, &[long])])).is_empty());
        let odd = record("a", b"ptbL", b"what", &[]);
        assert!(origins(&store(&[node(0, &[odd])])).is_empty());

        let whole = trash_store(&[("a", "Desk/", "a")]);
        let list = 4 + 4096;
        let mut blocks = whole.clone();
        blocks[list..list + 4].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(origins(&blocks).is_empty());
        let mut far = whole;
        far[8..12].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(origins(&far).is_empty());
    }

    #[test]
    fn a_file_cut_short_or_with_any_byte_changed_never_crashes() {
        let whole = trash_store(&[("a", "Desk/", "a"), ("b", "Desk/", "b")]);
        for end in (0..whole.len()).step_by(7) {
            origins(&whole[..end]);
        }
        let mut changed = whole.clone();
        for index in (0..whole.len()).step_by(3) {
            for value in [0, 1, 0x1f, 0x7f, 0xff] {
                changed[index] = value;
                origins(&changed);
            }
            changed[index] = whole[index];
        }
        assert!(origins(b"").is_empty());
        assert!(origins(&[0xff; 64]).is_empty());
    }
}
