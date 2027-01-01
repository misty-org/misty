use std::collections::{BTreeMap, BTreeSet};

use crate::docs::model::v1::{
    Definitions, EmbeddedFontProgram, FontProgramFormat, FontProgramStyle,
};

use crate::docs::export::report::{Disposition, Reporter};

const OBFUSCATED_PREFIX_BYTES: usize = 32;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct ProgramEmbed {
    pub family: String,
    pub style: FontProgramStyle,
    pub relationship_id: String,
    pub font_key: String,
    pub part_name: String,
    pub bytes: Vec<u8>,
    pub subsetted: bool,
}

fn slot_style(element: &str) -> FontProgramStyle {
    match element {
        "w:embedBold" => FontProgramStyle::Bold,
        "w:embedItalic" => FontProgramStyle::Italic,
        "w:embedBoldItalic" => FontProgramStyle::BoldItalic,
        _ => FontProgramStyle::Regular,
    }
}

pub(crate) fn plan(
    definitions: &Definitions,
    media: &BTreeMap<String, Vec<u8>>,
    reporter: &mut Reporter,
) -> Vec<ProgramEmbed> {
    let mut taken: BTreeSet<(String, FontProgramStyle)> = BTreeSet::new();
    let mut relationship_ids: BTreeSet<String> = BTreeSet::new();
    let mut part_names: BTreeSet<String> = media.keys().cloned().collect();
    for font in &definitions.font_table {
        for (element, face) in font.embedded.faces() {
            relationship_ids.insert(face.relationship_id.clone());
            part_names.insert(face.part_name.clone());
            if media.contains_key(&face.part_name)
                && crate::docs::export::semantic::is_writable_part_name(&face.part_name, true)
            {
                taken.insert((font.name.clone(), slot_style(element)));
            }
        }
    }
    let mut out = Vec::new();
    let mut counter = 0_usize;
    for program in &definitions.font_programs {
        let Some(bytes) = media.get(&program.part_name) else {
            reporter.record_part(
                "docx.export.font_program.missing_bytes",
                &program.part_name,
                Disposition::OmittedNotRetained,
            );
            continue;
        };
        if !is_truetype(program, bytes) {
            reporter.record_part(
                "docx.export.font_program.not_carried",
                &program.part_name,
                Disposition::OmittedNotRetained,
            );
            continue;
        }
        if !taken.insert((program.family.clone(), program.style)) {
            reporter.record_part(
                "docx.export.font_program.slot_taken",
                &program.part_name,
                Disposition::OmittedNotRetained,
            );
            continue;
        }
        let key = font_key_bytes(program, bytes);
        let (relationship_id, part_name) = loop {
            counter += 1;
            let id = format!("rIdFontProgram{counter}");
            let part = format!("word/fonts/program{counter}.odttf");
            if !relationship_ids.contains(&id) && !part_names.contains(&part) {
                break (id, part);
            }
        };
        relationship_ids.insert(relationship_id.clone());
        part_names.insert(part_name.clone());
        out.push(ProgramEmbed {
            family: program.family.clone(),
            style: program.style,
            relationship_id,
            font_key: guid_string(&key),
            part_name,
            bytes: obfuscate(&key, bytes),
            subsetted: program.subsetted,
        });
    }
    out
}

fn is_truetype(program: &EmbeddedFontProgram, bytes: &[u8]) -> bool {
    program.format == FontProgramFormat::TrueType
        && bytes.len() >= OBFUSCATED_PREFIX_BYTES
        && matches!(
            bytes.first_chunk::<4>(),
            Some(b"\x00\x01\x00\x00" | b"true")
        )
}

fn fnv1a(seed: u64, parts: &[&[u8]]) -> u64 {
    let mut hash = seed;
    for part in parts {
        for byte in *part {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
        hash ^= 0xff;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

fn font_key_bytes(program: &EmbeddedFontProgram, bytes: &[u8]) -> [u8; 16] {
    let style = [program.style as u8];
    let parts: [&[u8]; 3] = [program.family.as_bytes(), &style, bytes];
    let high = fnv1a(0xcbf2_9ce4_8422_2325, &parts);
    let low = fnv1a(0x6c62_272e_07bb_0142, &parts);
    let mut key = [0_u8; 16];
    key[..8].copy_from_slice(&high.to_be_bytes());
    key[8..].copy_from_slice(&low.to_be_bytes());
    key
}

fn guid_string(key: &[u8; 16]) -> String {
    let hex: String = key.iter().map(|byte| format!("{byte:02X}")).collect();
    format!(
        "{{{}-{}-{}-{}-{}}}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

fn obfuscate(key: &[u8; 16], plain: &[u8]) -> Vec<u8> {
    let mut out = plain.to_vec();
    for (index, byte) in out.iter_mut().take(OBFUSCATED_PREFIX_BYTES).enumerate() {
        *byte ^= key[15 - index % 16];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn obfuscation_uses_the_reversed_hex_string_bytes() {
        let key = [
            0x00, 0x1B, 0x70, 0xDC, 0xAA, 0x60, 0x4A, 0xD5, 0x90, 0xEC, 0x18, 0xA0, 0x94, 0x8E,
            0x1E, 0xAE,
        ];
        assert_eq!(guid_string(&key), "{001B70DC-AA60-4AD5-90EC-18A0948E1EAE}");
        let applied = [
            0xAE, 0x1E, 0x8E, 0x94, 0xA0, 0x18, 0xEC, 0x90, 0xD5, 0x4A, 0x60, 0xAA, 0xDC, 0x70,
            0x1B, 0x00,
        ];
        let out = obfuscate(&key, &[0_u8; 40]);
        assert_eq!(&out[..16], &applied);
        assert_eq!(&out[16..32], &applied);
        assert_eq!(&out[32..], &[0_u8; 8], "bytes 32.. are untouched");
    }
}
