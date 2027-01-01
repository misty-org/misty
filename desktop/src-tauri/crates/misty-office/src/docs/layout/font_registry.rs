use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::{Arc, Mutex};

use crate::docs::model::v1::Document;
use crate::docs::model::v1::FontProgramFormat;
use fontique::Blob;

use crate::docs::layout::shape::ParleyShaper;
use crate::docs::layout::text::FontId;

pub const DYNAMIC_FONT_BASE: u32 = 0x1000_0000;

#[derive(Clone)]
pub struct FontBytes(Blob<u8>);

impl FontBytes {
    #[must_use]
    pub fn as_slice(&self) -> &[u8] {
        self.0.data()
    }
}

impl core::ops::Deref for FontBytes {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        self.0.data()
    }
}

impl fmt::Debug for FontBytes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FontBytes")
            .field("len", &self.0.data().len())
            .finish()
    }
}

#[derive(Clone, Debug)]
pub struct DynFace {
    pub bytes: FontBytes,
    pub index: u32,
}

#[derive(Clone, Default)]
pub struct FontRegistry {
    inner: Arc<Mutex<Inner>>,
}

#[derive(Default)]
struct Inner {
    by_key: BTreeMap<(u64, u32), FontId>,
    faces: BTreeMap<u32, DynFace>,
    missing: BTreeSet<u32>,
    next: u32,
}

impl FontRegistry {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn intern(&self, blob: Blob<u8>, index: u32) -> FontId {
        let key = (blob.id(), index);
        let mut inner = self.inner.lock().expect("font registry mutex poisoned");
        if let Some(id) = inner.by_key.get(&key) {
            return *id;
        }
        let id = FontId(DYNAMIC_FONT_BASE + inner.next);
        inner.next += 1;
        inner.by_key.insert(key, id);
        inner.faces.insert(
            id.0,
            DynFace {
                bytes: FontBytes(blob),
                index,
            },
        );
        id
    }

    #[must_use]
    pub fn face(&self, font: FontId) -> Option<DynFace> {
        self.inner
            .lock()
            .expect("font registry mutex poisoned")
            .faces
            .get(&font.0)
            .cloned()
    }

    #[must_use]
    pub fn snapshot(&self) -> Vec<(FontId, DynFace)> {
        self.inner
            .lock()
            .expect("font registry mutex poisoned")
            .faces
            .iter()
            .map(|(id, face)| (FontId(*id), face.clone()))
            .collect()
    }

    pub fn note_missing(&self, ch: char) {
        self.inner
            .lock()
            .expect("font registry mutex poisoned")
            .missing
            .insert(ch as u32);
    }

    #[must_use]
    pub fn missing_coverage(&self) -> Vec<char> {
        self.inner
            .lock()
            .expect("font registry mutex poisoned")
            .missing
            .iter()
            .filter_map(|&c| char::from_u32(c))
            .collect()
    }
}

impl fmt::Debug for FontRegistry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let inner = self.inner.lock().expect("font registry mutex poisoned");
        f.debug_struct("FontRegistry")
            .field("faces", &inner.faces.len())
            .field("missing", &inner.missing.len())
            .finish()
    }
}

const OBFUSCATED_PREFIX_BYTES: usize = 32;

pub const MAX_EMBEDDED_FACE_BYTES: usize = 32 * 1024 * 1024;

pub const MAX_EMBEDDED_FONT_TOTAL_BYTES: u64 = 128 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum EmbeddedFaceError {
    MissingPart,
    MalformedFontKey,
    TooShort,
    TooLarge,
    BudgetExceeded,
    NotSfnt,
    NotRegistrable,
    UnsupportedFormat,
}

impl EmbeddedFaceError {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MissingPart => "missing-part",
            Self::MalformedFontKey => "malformed-font-key",
            Self::TooShort => "too-short",
            Self::TooLarge => "too-large",
            Self::BudgetExceeded => "budget-exceeded",
            Self::NotSfnt => "not-sfnt",
            Self::NotRegistrable => "not-registrable",
            Self::UnsupportedFormat => "unsupported-format",
        }
    }
}

impl fmt::Display for EmbeddedFaceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EmbeddedFaceFailure {
    pub family: String,
    pub slot: &'static str,
    pub part_name: String,
    pub error: EmbeddedFaceError,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct EmbeddedFontOutcome {
    pub families: Vec<String>,
    pub faces: usize,
    pub failures: Vec<EmbeddedFaceFailure>,
}

pub fn deobfuscate_odttf(font_key: &str, obfuscated: &[u8]) -> Result<Vec<u8>, EmbeddedFaceError> {
    let key = font_key_bytes(font_key).ok_or(EmbeddedFaceError::MalformedFontKey)?;
    if obfuscated.len() < OBFUSCATED_PREFIX_BYTES {
        return Err(EmbeddedFaceError::TooShort);
    }
    if obfuscated.len() > MAX_EMBEDDED_FACE_BYTES {
        return Err(EmbeddedFaceError::TooLarge);
    }
    let mut font = obfuscated.to_vec();
    for (index, byte) in font.iter_mut().take(OBFUSCATED_PREFIX_BYTES).enumerate() {
        *byte ^= key[index % key.len()];
    }
    if !is_sfnt(&font) {
        return Err(EmbeddedFaceError::NotSfnt);
    }
    Ok(font)
}

fn font_key_bytes(font_key: &str) -> Option<[u8; 16]> {
    let mut nibbles = [0_u8; 32];
    let mut count = 0_usize;
    for ch in font_key.chars() {
        if matches!(ch, '{' | '}' | '-') {
            continue;
        }
        let digit = ch.to_digit(16)?;
        if count == nibbles.len() {
            return None;
        }
        nibbles[count] = u8::try_from(digit).ok()?;
        count += 1;
    }
    if count != nibbles.len() {
        return None;
    }
    let mut key = [0_u8; 16];
    for (index, byte) in key.iter_mut().enumerate() {
        let source = 15 - index;
        *byte = (nibbles[source * 2] << 4) | nibbles[source * 2 + 1];
    }
    Some(key)
}

fn is_sfnt(bytes: &[u8]) -> bool {
    matches!(
        bytes.first_chunk::<4>(),
        Some(b"\x00\x01\x00\x00" | b"OTTO" | b"true" | b"ttcf")
    )
}

pub fn register_embedded_fonts<'bytes>(
    shaper: &ParleyShaper,
    document: &Document,
    part_bytes: impl FnMut(&str) -> Option<&'bytes [u8]>,
) -> EmbeddedFontOutcome {
    register_embedded_fonts_bounded(shaper, document, part_bytes, MAX_EMBEDDED_FONT_TOTAL_BYTES)
}

pub fn register_embedded_fonts_bounded<'bytes>(
    shaper: &ParleyShaper,
    document: &Document,
    mut part_bytes: impl FnMut(&str) -> Option<&'bytes [u8]>,
    total_budget_bytes: u64,
) -> EmbeddedFontOutcome {
    let mut outcome = EmbeddedFontOutcome::default();
    let mut budget = total_budget_bytes;
    for font in &document.definitions().font_table {
        for (slot, face) in font.embedded.faces() {
            let decoded = part_bytes(&face.part_name)
                .ok_or(EmbeddedFaceError::MissingPart)
                .and_then(|bytes| {
                    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > budget {
                        Err(EmbeddedFaceError::BudgetExceeded)
                    } else {
                        Ok(bytes)
                    }
                })
                .and_then(|bytes| deobfuscate_odttf(&face.font_key, bytes));
            let error = match decoded {
                Ok(bytes) => {
                    budget = budget.saturating_sub(u64::try_from(bytes.len()).unwrap_or(u64::MAX));
                    let (bold, italic) = slot_attributes(slot);
                    let ids = shaper.register_embedded_face(bytes, &font.name, bold, italic);
                    if ids.is_empty() {
                        Some(EmbeddedFaceError::NotRegistrable)
                    } else {
                        outcome.faces += ids.len();
                        if !outcome.families.contains(&font.name) {
                            outcome.families.push(font.name.clone());
                        }
                        None
                    }
                }
                Err(error) => Some(error),
            };
            if let Some(error) = error {
                outcome.failures.push(EmbeddedFaceFailure {
                    family: font.name.clone(),
                    slot,
                    part_name: face.part_name.clone(),
                    error,
                });
            }
        }
    }
    for program in &document.definitions().font_programs {
        let slot = program.style.embed_element();
        let decoded = part_bytes(&program.part_name)
            .ok_or(EmbeddedFaceError::MissingPart)
            .and_then(|bytes| {
                if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > budget {
                    Err(EmbeddedFaceError::BudgetExceeded)
                } else {
                    font_program_bytes(program.format, bytes)
                }
            });
        let error = match decoded {
            Ok(bytes) => {
                budget = budget.saturating_sub(u64::try_from(bytes.len()).unwrap_or(u64::MAX));
                let (bold, italic) = program.style.attributes();
                let ids =
                    shaper.register_embedded_face(bytes.to_vec(), &program.family, bold, italic);
                if ids.is_empty() {
                    Some(EmbeddedFaceError::NotRegistrable)
                } else {
                    outcome.faces += ids.len();
                    if !outcome.families.contains(&program.family) {
                        outcome.families.push(program.family.clone());
                    }
                    None
                }
            }
            Err(error) => Some(error),
        };
        if let Some(error) = error {
            outcome.failures.push(EmbeddedFaceFailure {
                family: program.family.clone(),
                slot,
                part_name: program.part_name.clone(),
                error,
            });
        }
    }
    outcome
}

fn font_program_bytes(format: FontProgramFormat, bytes: &[u8]) -> Result<&[u8], EmbeddedFaceError> {
    if bytes.len() > MAX_EMBEDDED_FACE_BYTES {
        return Err(EmbeddedFaceError::TooLarge);
    }
    let signature = bytes.first_chunk::<4>();
    let matches = match format {
        FontProgramFormat::TrueType => {
            matches!(signature, Some(b"\x00\x01\x00\x00" | b"true" | b"ttcf"))
        }
        FontProgramFormat::OpenTypeCff => matches!(signature, Some(b"OTTO")),
        _ => return Err(EmbeddedFaceError::UnsupportedFormat),
    };
    if matches {
        Ok(bytes)
    } else {
        Err(EmbeddedFaceError::NotSfnt)
    }
}

const fn slot_attributes(slot: &str) -> (bool, bool) {
    match slot.as_bytes() {
        b"w:embedBold" => (true, false),
        b"w:embedItalic" => (false, true),
        b"w:embedBoldItalic" => (true, true),
        _ => (false, false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn blob(bytes: &[u8]) -> Blob<u8> {
        Blob::new(Arc::new(bytes.to_vec()))
    }

    #[test]
    fn distinct_faces_get_distinct_ids_and_serve_their_bytes() {
        let registry = FontRegistry::new();
        let a = registry.intern(blob(crate::docs::layout::fonts::ROBOTO_REGULAR), 0);
        let b = registry.intern(blob(crate::docs::layout::fonts::CALADEA_REGULAR), 0);
        assert_ne!(a, b, "distinct blobs get distinct ids");
        assert_eq!(
            registry.face(a).unwrap().bytes.as_slice(),
            crate::docs::layout::fonts::ROBOTO_REGULAR
        );
        assert_eq!(
            registry.face(b).unwrap().bytes.as_slice(),
            crate::docs::layout::fonts::CALADEA_REGULAR
        );
        let c = registry.intern(blob(crate::docs::layout::fonts::CALADEA_REGULAR), 3);
        assert_eq!(registry.face(c).unwrap().index, 3);
    }

    #[test]
    fn missing_coverage_is_recorded_and_sorted() {
        let registry = FontRegistry::new();
        registry.note_missing('文');
        registry.note_missing('中');
        registry.note_missing('中');
        let missing = registry.missing_coverage();
        assert_eq!(missing, vec!['中', '文'], "sorted, deduped code points");
    }

    #[test]
    fn snapshot_reflects_registered_faces() {
        let registry = FontRegistry::new();
        assert!(registry.snapshot().is_empty());
        let id = registry.intern(blob(crate::docs::layout::fonts::ROBOTO_REGULAR), 0);
        let snap = registry.snapshot();
        assert_eq!(snap.len(), 1);
        assert_eq!(snap[0].0, id);
    }

    const REAL_FONT_KEY: &str = "{3EEE3167-E5B8-4798-AE48-EA6B71E31D4D}";
    const REAL_OBFUSCATED_PREFIX: [u8; 32] = [
        0x4D, 0x1C, 0xE3, 0x71, 0x6B, 0xFF, 0x49, 0xAE, 0x98, 0x43, 0xB8, 0xB5, 0x23, 0x62, 0xA7,
        0x79, 0x15, 0x12, 0x90, 0x39, 0x6B, 0xEF, 0x04, 0x5E, 0x98, 0x47, 0xA1, 0xD5, 0x20, 0x61,
        0xA1, 0x6D,
    ];
    const REAL_PLAIN_PREFIX: [u8; 32] = [
        0x00, 0x01, 0x00, 0x00, 0x00, 0x15, 0x01, 0x00, 0x00, 0x04, 0x00, 0x50, 0x44, 0x53, 0x49,
        0x47, 0x58, 0x0F, 0x73, 0x48, 0x00, 0x05, 0x4C, 0xF0, 0x00, 0x00, 0x19, 0x30, 0x47, 0x50,
        0x4F, 0x53,
    ];

    fn obfuscate(font_key: &str, plain: &[u8]) -> Vec<u8> {
        let digits: Vec<u32> = font_key.chars().filter_map(|c| c.to_digit(16)).collect();
        assert_eq!(digits.len(), 32, "a fontKey is 32 hex digits");
        let string_order: Vec<u8> = digits
            .chunks(2)
            .map(|pair| (pair[0] * 16 + pair[1]) as u8)
            .collect();
        let key: Vec<u8> = string_order.into_iter().rev().collect();
        let mut out = plain.to_vec();
        for (index, byte) in out.iter_mut().take(32).enumerate() {
            *byte ^= key[index % 16];
        }
        out
    }

    #[test]
    fn the_font_key_is_the_guid_hex_bytes_reversed() {
        let key = font_key_bytes("{001B70DC-AA60-4AD5-90EC-18A0948E1EAE}")
            .expect("a well-formed fontKey parses");
        assert_eq!(
            key,
            [
                0xAE, 0x1E, 0x8E, 0x94, 0xA0, 0x18, 0xEC, 0x90, 0xD5, 0x4A, 0x60, 0xAA, 0xDC, 0x70,
                0x1B, 0x00,
            ],
        );
        assert_eq!(
            font_key_bytes("001B70DCAA604AD590EC18A0948E1EAE"),
            Some(key),
        );
    }

    #[test]
    fn a_real_word_produced_odttf_prefix_decodes_to_its_sfnt_header() {
        let decoded = deobfuscate_odttf(REAL_FONT_KEY, &REAL_OBFUSCATED_PREFIX)
            .expect("a real embedded face decodes");
        assert_eq!(
            decoded, REAL_PLAIN_PREFIX,
            "the de-obfuscated prefix must be the face's real sfnt header and \
             first table directory entries",
        );
    }

    #[test]
    fn deobfuscation_restores_the_whole_face_and_only_the_first_32_bytes_differ() {
        let plain = crate::docs::layout::fonts::LIBERATION_MONO_REGULAR;
        let obfuscated = obfuscate(REAL_FONT_KEY, plain);
        assert_ne!(
            &obfuscated[..OBFUSCATED_PREFIX_BYTES],
            &plain[..OBFUSCATED_PREFIX_BYTES],
            "the header is actually obfuscated",
        );
        assert_eq!(
            &obfuscated[OBFUSCATED_PREFIX_BYTES..],
            &plain[OBFUSCATED_PREFIX_BYTES..],
            "bytes 32.. are untouched by the obfuscation",
        );
        let decoded =
            deobfuscate_odttf(REAL_FONT_KEY, &obfuscated).expect("a valid stream decodes");
        assert_eq!(decoded, plain, "de-obfuscation restores the exact face");
    }

    #[test]
    fn malformed_keys_and_streams_are_rejected_without_panicking() {
        let plain = crate::docs::layout::fonts::LIBERATION_MONO_REGULAR;
        let obfuscated = obfuscate(REAL_FONT_KEY, plain);
        for bad_key in [
            "",
            "{}",
            "not-a-guid",
            "{3EEE3167-E5B8-4798-AE48-EA6B71E31D4}",
            "{3EEE3167-E5B8-4798-AE48-EA6B71E31D4DA}",
            "{3EEE3167-E5B8-4798-AE48-EA6B71E31D4G}",
            "{3EEE3167 E5B8 4798 AE48 EA6B71E31D4D}",
        ] {
            assert_eq!(
                deobfuscate_odttf(bad_key, &obfuscated),
                Err(EmbeddedFaceError::MalformedFontKey),
                "{bad_key:?} is not a usable fontKey",
            );
        }
        assert_eq!(
            deobfuscate_odttf(REAL_FONT_KEY, &obfuscated[..31]),
            Err(EmbeddedFaceError::TooShort),
            "a stream shorter than the obfuscated prefix is not a font",
        );
        assert_eq!(
            deobfuscate_odttf(REAL_FONT_KEY, &[]),
            Err(EmbeddedFaceError::TooShort),
        );
    }

    #[test]
    fn a_wrong_key_is_refused_instead_of_yielding_a_bogus_face() {
        let obfuscated = obfuscate(
            REAL_FONT_KEY,
            crate::docs::layout::fonts::LIBERATION_MONO_REGULAR,
        );
        assert_eq!(
            deobfuscate_odttf("{00000000-0000-0000-0000-000000000000}", &obfuscated),
            Err(EmbeddedFaceError::NotSfnt),
        );
        let junk = obfuscate(REAL_FONT_KEY, &[0x7F; 64]);
        assert_eq!(
            deobfuscate_odttf(REAL_FONT_KEY, &junk),
            Err(EmbeddedFaceError::NotSfnt),
        );
    }

    #[test]
    fn an_oversized_embedded_face_is_refused() {
        let oversized = vec![0_u8; MAX_EMBEDDED_FACE_BYTES + 1];
        assert_eq!(
            deobfuscate_odttf(REAL_FONT_KEY, &oversized),
            Err(EmbeddedFaceError::TooLarge),
        );
    }

    #[test]
    fn only_recognized_sfnt_signatures_are_admitted() {
        for good in [[0x00, 0x01, 0x00, 0x00], *b"OTTO", *b"true", *b"ttcf"] {
            let mut bytes = [0_u8; 40];
            bytes[..4].copy_from_slice(&good);
            assert!(is_sfnt(&bytes), "{good:?} is an sfnt signature");
        }
        for bad in [*b"wOFF", *b"wOF2", *b"ttf\0", [0x00, 0x02, 0x00, 0x00]] {
            let mut bytes = [0_u8; 40];
            bytes[..4].copy_from_slice(&bad);
            assert!(!is_sfnt(&bytes), "{bad:?} is not an sfnt signature");
        }
        assert!(
            !is_sfnt(&[0x00, 0x01, 0x00]),
            "a short buffer is not an sfnt"
        );
    }

    #[test]
    fn the_embed_slot_names_the_weight_and_style() {
        assert_eq!(slot_attributes("w:embedRegular"), (false, false));
        assert_eq!(slot_attributes("w:embedBold"), (true, false));
        assert_eq!(slot_attributes("w:embedItalic"), (false, true));
        assert_eq!(slot_attributes("w:embedBoldItalic"), (true, true));
    }

    #[test]
    fn failure_reasons_have_stable_report_ids() {
        for (error, id) in [
            (EmbeddedFaceError::MissingPart, "missing-part"),
            (EmbeddedFaceError::MalformedFontKey, "malformed-font-key"),
            (EmbeddedFaceError::TooShort, "too-short"),
            (EmbeddedFaceError::TooLarge, "too-large"),
            (EmbeddedFaceError::BudgetExceeded, "budget-exceeded"),
            (EmbeddedFaceError::NotSfnt, "not-sfnt"),
            (EmbeddedFaceError::NotRegistrable, "not-registrable"),
            (EmbeddedFaceError::UnsupportedFormat, "unsupported-format"),
        ] {
            assert_eq!(error.as_str(), id);
            assert_eq!(error.to_string(), id);
        }
    }
}
