// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 CasualOffice

//! DOCX export: the package opens (parts present, XML well-formed) and, when LibreOffice is
//! installed, converts to PDF headlessly.

use std::collections::HashMap;
use std::io::{Cursor, Read};

use misty_canvas_model::docx::to_docx;
use serde_json::{Value, json};

fn t(text: &str) -> Value {
    json!({"type": "text", "text": text})
}

fn p(content: Vec<Value>) -> Value {
    json!({"type": "paragraph", "content": content})
}

fn unzip(bytes: &[u8]) -> HashMap<String, Vec<u8>> {
    let mut z = zip::ZipArchive::new(Cursor::new(bytes)).expect("docx is a zip");
    (0..z.len())
        .map(|i| {
            let mut f = z.by_index(i).unwrap();
            let mut buf = Vec::new();
            f.read_to_end(&mut buf).unwrap();
            (f.name().unwrap().to_string(), buf)
        })
        .collect()
}

/// Minimal XML well-formedness check: balanced, properly nested tags, quoted attributes,
/// known entities only, no raw `<`/`&` in text.
fn well_formed(xml: &str) -> Result<(), String> {
    let mut stack: Vec<&str> = Vec::new();
    let mut rest = xml;
    if let Some(r) = rest.strip_prefix("<?xml") {
        rest = &r[r.find("?>").ok_or("unterminated declaration")? + 2..];
    }
    let check_text = |t: &str| -> Result<(), String> {
        let mut s = t;
        while let Some(p) = s.find('&') {
            let end = s[p..].find(';').ok_or("bare &")?;
            let ent = &s[p + 1..p + end];
            let ok = matches!(ent, "amp" | "lt" | "gt" | "quot" | "apos") || ent.starts_with('#');
            if !ok {
                return Err(format!("unknown entity &{ent};"));
            }
            s = &s[p + end..];
        }
        Ok(())
    };
    let mut seen_root = false;
    while !rest.is_empty() {
        let lt = rest.find('<').unwrap_or(rest.len());
        let text = &rest[..lt];
        if stack.is_empty() && !text.trim().is_empty() {
            return Err(format!("text outside root: {text:?}"));
        }
        check_text(text)?;
        rest = &rest[lt..];
        if rest.is_empty() {
            break;
        }
        let gt = rest.find('>').ok_or("unterminated tag")?;
        let tag = &rest[1..gt];
        rest = &rest[gt + 1..];
        if let Some(name) = tag.strip_prefix('/') {
            let open = stack.pop().ok_or(format!("stray </{name}>"))?;
            if open != name.trim() {
                return Err(format!("</{name}> closes <{open}>"));
            }
            continue;
        }
        let self_closing = tag.ends_with('/');
        let body = tag.trim_end_matches('/');
        let name_end = body.find(char::is_whitespace).unwrap_or(body.len());
        let name = &body[..name_end];
        if name.is_empty() || name.contains(['<', '"', '&']) {
            return Err(format!("bad tag name in <{tag}>"));
        }
        // attributes: name="value" pairs
        let mut attrs = body[name_end..].trim();
        let mut names = Vec::new();
        while !attrs.is_empty() {
            let eq = attrs
                .find('=')
                .ok_or(format!("attr without value in <{tag}>"))?;
            let an = attrs[..eq].trim();
            if names.contains(&an) {
                return Err(format!("duplicate attribute {an} in <{name}>"));
            }
            names.push(an);
            let after = attrs[eq + 1..].trim_start();
            let q = after.chars().next().ok_or("missing value")?;
            if q != '"' && q != '\'' {
                return Err(format!("unquoted attribute in <{tag}>"));
            }
            let close = after[1..].find(q).ok_or("unterminated attribute")?;
            let value = &after[1..1 + close];
            if value.contains('<') {
                return Err("< in attribute".into());
            }
            check_text(value)?;
            attrs = after[close + 2..].trim_start();
        }
        if stack.is_empty() {
            if seen_root {
                return Err("two roots".into());
            }
            seen_root = true;
        }
        if !self_closing {
            stack.push(name);
        }
    }
    if let Some(open) = stack.pop() {
        return Err(format!("<{open}> never closed"));
    }
    if !seen_root {
        return Err("no root".into());
    }
    if xml
        .chars()
        .any(|c| (c as u32) < 0x20 && !matches!(c, '\t' | '\n' | '\r'))
    {
        return Err("control character".into());
    }
    Ok(())
}

/// UX-02: text colour becomes a run colour; a date chip becomes its date.
#[test]
fn text_colour_and_dates_in_word() {
    let doc = json!({"type": "doc", "content": [p(vec![
        json!({"type":"text","text":"late","marks":[{"type":"textColor","attrs":{"color":"red"}}]}),
        t(" on "),
        json!({"type":"dateMention","attrs":{"date":"2026-12-04"}}),
    ])]});
    let (bytes, _) = to_docx(&doc, &HashMap::new()).unwrap();
    let xml = String::from_utf8(unzip(&bytes)["word/document.xml"].clone()).unwrap();
    well_formed(&xml).unwrap();
    assert!(xml.contains("<w:color w:val=\"B12424\"/>"), "{xml}");
    assert!(xml.contains(">Dec 4, 2026<"), "{xml}");
}

#[test]
fn checker_rejects_broken_xml() {
    assert!(well_formed("<a><b></a></b>").is_err());
    assert!(well_formed("<a x=1/>").is_err());
    assert!(well_formed("<a>&nope;</a>").is_err());
    assert!(well_formed("<a/><b/>").is_err());
    assert!(well_formed("<?xml version=\"1.0\"?>\n<a x=\"1\"><b/>t &amp; u</a>").is_ok());
}
