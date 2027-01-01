// SPDX-License-Identifier: Apache-2.0

use crate::docs::import::recovery::{Repair, RepairKind};

const MAX_OPEN_ELEMENTS: usize = 4_096;

const MAX_ENTITY_BYTES: usize = 64;

pub(crate) fn repair(bytes: &[u8]) -> Option<(Vec<u8>, Vec<Repair>)> {
    let mut repairs: Vec<Repair> = Vec::new();
    let decoded = decode_lossy(bytes, &mut repairs);
    let source = decoded.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(source.len() + 64);
    let mut stack: Vec<Vec<u8>> = Vec::new();
    let mut opened = false;
    let mut cursor = skip_declaration(source, &mut out, &mut repairs);

    while cursor < source.len() {
        if opened && stack.is_empty() {
            let rest = &source[cursor..];
            if rest.iter().any(|byte| !byte.is_ascii_whitespace()) {
                repairs.push(
                    Repair::new(RepairKind::TrailingBytesDiscarded)
                        .with_detail(&format!("{} bytes after the document", rest.len())),
                );
            } else {
                out.extend_from_slice(rest);
            }
            break;
        }
        match source[cursor] {
            b'<' => match classify(source, cursor) {
                Markup::Comment(end) | Markup::CData(end) | Markup::Instruction(end) => {
                    out.extend_from_slice(&source[cursor..end]);
                    cursor = end;
                }
                Markup::Doctype(end) => {
                    repairs.push(Repair::new(RepairKind::DoctypeRemoved));
                    cursor = end;
                }
                Markup::Start { end, name, empty } => {
                    scrub_into(&source[cursor..end], &mut out, &mut repairs);
                    if !empty {
                        if stack.len() < MAX_OPEN_ELEMENTS {
                            stack.push(name.to_vec());
                        } else {
                            repairs.push(
                                Repair::new(RepairKind::TrailingBytesDiscarded)
                                    .with_detail("nesting beyond the depth this engine tracks"),
                            );
                        }
                        opened = true;
                    } else if stack.is_empty() {
                        opened = true;
                    }
                    cursor = end;
                }
                Markup::End { end, name } => {
                    match stack.iter().rposition(|open| open == name) {
                        Some(position) => {
                            while stack.len() > position + 1 {
                                let unclosed = stack.pop().unwrap_or_default();
                                repairs.push(
                                    Repair::new(RepairKind::UnclosedElementClosed)
                                        .with_detail(&String::from_utf8_lossy(&unclosed)),
                                );
                                out.extend_from_slice(b"</");
                                out.extend_from_slice(&unclosed);
                                out.push(b'>');
                            }
                            stack.pop();
                            out.extend_from_slice(&source[cursor..end]);
                        }
                        None => repairs.push(
                            Repair::new(RepairKind::StrayEndTagRemoved)
                                .with_detail(&String::from_utf8_lossy(name)),
                        ),
                    }
                    cursor = end;
                }
                Markup::Unterminated => {
                    repairs.push(
                        Repair::new(RepairKind::TrailingBytesDiscarded)
                            .with_detail("a tag cut off before its end"),
                    );
                    cursor = source.len();
                }
                Markup::Text => {
                    repairs.push(Repair::new(RepairKind::MalformedMarkupEscaped));
                    out.extend_from_slice(b"&lt;");
                    cursor += 1;
                }
            },
            b'&' => cursor = scrub_entity(source, cursor, &mut out, &mut repairs),
            byte if is_forbidden_char(byte) => {
                repairs.push(Repair::new(RepairKind::InvalidTextBytesReplaced));
                cursor += 1;
            }
            _ => {
                out.push(source[cursor]);
                cursor += 1;
            }
        }
    }

    while let Some(unclosed) = stack.pop() {
        repairs.push(
            Repair::new(RepairKind::UnclosedElementClosed)
                .with_detail(&String::from_utf8_lossy(&unclosed)),
        );
        out.extend_from_slice(b"</");
        out.extend_from_slice(&unclosed);
        out.push(b'>');
    }

    if repairs.is_empty() {
        return None;
    }
    Some((out, repairs))
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum MainDocumentShape {
    Wordprocessing,
    NoBody,
    NotWordprocessing(String),
    Empty,
}

pub(crate) fn main_document_shape(bytes: &[u8]) -> MainDocumentShape {
    let mut root: Option<String> = None;
    let mut cursor = 0;
    while cursor < bytes.len() {
        if bytes[cursor] != b'<' {
            cursor += 1;
            continue;
        }
        match classify(bytes, cursor) {
            Markup::Start { end, name, .. } | Markup::End { end, name } => {
                let local = name.rsplit(|byte| *byte == b':').next().unwrap_or(name);
                match &root {
                    None => {
                        if local == b"body" {
                            return MainDocumentShape::Wordprocessing;
                        }
                        if local != b"document" {
                            return MainDocumentShape::NotWordprocessing(
                                String::from_utf8_lossy(name).into_owned(),
                            );
                        }
                        root = Some(String::from_utf8_lossy(name).into_owned());
                    }
                    Some(_) if local == b"body" => return MainDocumentShape::Wordprocessing,
                    Some(_) => {}
                }
                cursor = end;
            }
            Markup::Comment(end)
            | Markup::CData(end)
            | Markup::Instruction(end)
            | Markup::Doctype(end) => cursor = end,
            Markup::Unterminated => break,
            Markup::Text => cursor += 1,
        }
    }
    match root {
        Some(_) => MainDocumentShape::NoBody,
        None => MainDocumentShape::Empty,
    }
}

pub(crate) fn decode_text_lossy(bytes: &[u8]) -> (String, Vec<Repair>) {
    let mut repairs = Vec::new();
    let text = decode_lossy(bytes, &mut repairs);
    (text, repairs)
}

fn decode_lossy(bytes: &[u8], repairs: &mut Vec<Repair>) -> String {
    match core::str::from_utf8(bytes) {
        Ok(text) => text.to_owned(),
        Err(_) => {
            let mut out = String::with_capacity(bytes.len());
            let mut rest = bytes;
            loop {
                match core::str::from_utf8(rest) {
                    Ok(text) => {
                        out.push_str(text);
                        break;
                    }
                    Err(error) => {
                        let valid = error.valid_up_to();
                        out.push_str(&String::from_utf8_lossy(&rest[..valid]));
                        out.push('\u{fffd}');
                        repairs.push(Repair::new(RepairKind::InvalidTextBytesReplaced));
                        let skip = error.error_len().unwrap_or(rest.len() - valid).max(1);
                        let advance = valid.saturating_add(skip).min(rest.len());
                        if advance == 0 {
                            break;
                        }
                        rest = &rest[advance..];
                    }
                }
            }
            out
        }
    }
}

fn skip_declaration(source: &[u8], out: &mut Vec<u8>, repairs: &mut Vec<Repair>) -> usize {
    if !source.starts_with(b"<?xml") {
        return 0;
    }
    let Some(offset) = find(source, b"?>", 0) else {
        return 0;
    };
    let end = offset + 2;
    let declaration = &source[..end];
    match declared_encoding(declaration) {
        Some(encoding) if !is_utf8_name(&encoding) => {
            repairs.push(
                Repair::new(RepairKind::XmlDeclarationNormalized)
                    .with_detail(&format!("declared {encoding}")),
            );
            out.extend_from_slice(br#"<?xml version="1.0" encoding="UTF-8"?>"#);
        }
        _ => out.extend_from_slice(declaration),
    }
    end
}

fn declared_encoding(declaration: &[u8]) -> Option<String> {
    let at = find(declaration, b"encoding", 0)?;
    let rest = &declaration[at + b"encoding".len()..];
    let mut index = 0;
    while index < rest.len() && (rest[index].is_ascii_whitespace() || rest[index] == b'=') {
        index += 1;
    }
    let quote = *rest.get(index)?;
    if quote != b'"' && quote != b'\'' {
        return None;
    }
    index += 1;
    let start = index;
    while index < rest.len() && rest[index] != quote {
        index += 1;
    }
    Some(String::from_utf8_lossy(&rest[start..index]).into_owned())
}

fn is_utf8_name(name: &str) -> bool {
    let name = name.trim().to_ascii_lowercase();
    matches!(
        name.as_str(),
        "utf-8" | "utf8" | "us-ascii" | "ascii" | "iso-8859-1" | "latin1" | ""
    )
}

enum Markup<'a> {
    Comment(usize),
    CData(usize),
    Instruction(usize),
    Doctype(usize),
    Start {
        end: usize,
        name: &'a [u8],
        empty: bool,
    },
    End {
        end: usize,
        name: &'a [u8],
    },
    Unterminated,
    Text,
}

fn classify(source: &[u8], start: usize) -> Markup<'_> {
    let rest = &source[start..];
    if rest.starts_with(b"<!--") {
        return match find(source, b"-->", start + 4) {
            Some(at) => Markup::Comment(at + 3),
            None => Markup::Unterminated,
        };
    }
    if rest.starts_with(b"<![CDATA[") {
        return match find(source, b"]]>", start + 9) {
            Some(at) => Markup::CData(at + 3),
            None => Markup::Unterminated,
        };
    }
    if rest.len() >= 9 && rest[..9].eq_ignore_ascii_case(b"<!DOCTYPE") {
        return match doctype_end(source, start) {
            Some(end) => Markup::Doctype(end),
            None => Markup::Unterminated,
        };
    }
    if rest.starts_with(b"<?") {
        return match find(source, b"?>", start + 2) {
            Some(at) => Markup::Instruction(at + 2),
            None => Markup::Unterminated,
        };
    }
    if rest.starts_with(b"</") {
        let name_start = start + 2;
        let name_end = name_end(source, name_start);
        if name_end == name_start {
            return Markup::Text;
        }
        return match tag_end(source, name_end) {
            Some(end) => Markup::End {
                end,
                name: &source[name_start..name_end],
            },
            None => Markup::Unterminated,
        };
    }
    let name_start = start + 1;
    let name_end = name_end(source, name_start);
    if name_end == name_start {
        return Markup::Text;
    }
    match tag_end(source, name_end) {
        Some(end) => Markup::Start {
            end,
            name: &source[name_start..name_end],
            empty: end >= 2 && source[end - 2] == b'/',
        },
        None => Markup::Unterminated,
    }
}

fn doctype_end(source: &[u8], start: usize) -> Option<usize> {
    let mut index = start;
    let mut subset = 0_u32;
    while index < source.len() {
        match source[index] {
            b'[' => subset = subset.saturating_add(1),
            b']' => subset = subset.saturating_sub(1),
            b'>' if subset == 0 => return Some(index + 1),
            _ => {}
        }
        index += 1;
    }
    None
}

fn tag_end(source: &[u8], from: usize) -> Option<usize> {
    let mut index = from;
    let mut quote = 0_u8;
    while index < source.len() {
        let byte = source[index];
        if quote != 0 {
            if byte == quote {
                quote = 0;
            }
        } else if byte == b'"' || byte == b'\'' {
            quote = byte;
        } else if byte == b'>' {
            return Some(index + 1);
        } else if byte == b'<' {
            return None;
        }
        index += 1;
    }
    None
}

fn name_end(source: &[u8], from: usize) -> usize {
    let mut index = from;
    if index < source.len() && !is_name_start(source[index]) {
        return from;
    }
    while index < source.len() && is_name_char(source[index]) {
        index += 1;
    }
    index
}

const fn is_name_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_' || byte == b':' || byte >= 0x80
}

const fn is_name_char(byte: u8) -> bool {
    is_name_start(byte) || byte.is_ascii_digit() || byte == b'-' || byte == b'.'
}

const fn is_forbidden_char(byte: u8) -> bool {
    matches!(byte, 0x00..=0x08 | 0x0B | 0x0C | 0x0E..=0x1F)
}

fn scrub_into(tag: &[u8], out: &mut Vec<u8>, repairs: &mut Vec<Repair>) {
    let mut cursor = 0;
    while cursor < tag.len() {
        if tag[cursor] == b'&' {
            cursor = scrub_entity(tag, cursor, out, repairs);
        } else {
            out.push(tag[cursor]);
            cursor += 1;
        }
    }
}

fn scrub_entity(
    source: &[u8],
    start: usize,
    out: &mut Vec<u8>,
    repairs: &mut Vec<Repair>,
) -> usize {
    let limit = source.len().min(start + MAX_ENTITY_BYTES);
    let terminator = source[start..limit].iter().position(|byte| *byte == b';');
    let Some(offset) = terminator else {
        out.extend_from_slice(b"&amp;");
        repairs.push(
            Repair::new(RepairKind::UndeclaredEntityRemoved).with_detail("a bare & in the text"),
        );
        return start + 1;
    };
    let end = start + offset + 1;
    let name = &source[start + 1..end - 1];
    if is_known_entity(name) {
        out.extend_from_slice(&source[start..end]);
    } else {
        repairs.push(
            Repair::new(RepairKind::UndeclaredEntityRemoved)
                .with_detail(&String::from_utf8_lossy(name)),
        );
    }
    end
}

fn is_known_entity(name: &[u8]) -> bool {
    if matches!(name, b"amp" | b"lt" | b"gt" | b"quot" | b"apos") {
        return true;
    }
    match name {
        [b'#', b'x' | b'X', digits @ ..] if !digits.is_empty() => {
            digits.iter().all(u8::is_ascii_hexdigit)
        }
        [b'#', digits @ ..] if !digits.is_empty() => digits.iter().all(u8::is_ascii_digit),
        _ => false,
    }
}

fn find(haystack: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if needle.is_empty() || from >= haystack.len() {
        return None;
    }
    haystack[from..]
        .windows(needle.len())
        .position(|window| window == needle)
        .map(|at| at + from)
}
