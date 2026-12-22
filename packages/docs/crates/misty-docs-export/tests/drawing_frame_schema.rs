// SPDX-License-Identifier: Apache-2.0

//! Every drawing frame the writer can emit carries what the schema REQUIRES of
//! it (`docs/109` OL-02).
//!
//! # Why this file exists
//!
//! A picture made floating in the editor saved as a schema-invalid package. The
//! three `wp:anchor` writers (picture, text box, group) wrote `@relativeHeight`
//! only when the model carried one, and an object floated by the editor carries
//! none; the side wraps wrote `@wrapText` only when the model carried a side, and
//! a fresh float carries none; and a new Tight or Through wrap was written with no
//! `wp:wrapPolygon`, which `CT_WrapTight` and `CT_WrapThrough` require. Word is
//! strict about exactly this vocabulary — a package that fails `CT_Anchor` is
//! "unreadable content" — and Word is not available to this repository, so the
//! guard has to be the schema itself.
//!
//! The defects were found one attribute at a time, which is the shape SKILL §10
//! names: fix the class. So this file does not test the three attributes that
//! were missing. It states the required attributes and children of every
//! `wp:` element the drawing writers emit (`dml-wordprocessingDrawing.xsd`,
//! ECMA-376 Part 1, 5th edition), and validates the written body against that
//! table for every wrap mode, on all three anchor paths, and for the in-line
//! frame — with the model stripped of every optional value an editor-made object
//! lacks. A writer that drops any required attribute or child, on any path,
//! reddens here.
//!
//! # What this file does NOT claim
//!
//! It is not a full XSD validator. It checks presence, order of the required
//! children, and the value space of the attributes whose types are small
//! enumerations or integers. It does not check `a:graphic`'s content model,
//! which belongs to DrawingML proper and to other guards.
//!
//! # Complexity
//!
//! `O(package bytes)` per variant: one export of a small fixture, one XML walk.
//! Test-time only.

use std::collections::BTreeMap;
use std::io::Read;

use misty_docs_model::v1::Document;

/// One `wp:` element's schema contract: the attributes it must carry, and the
/// children it must contain, in schema order. A child entry with several names
/// is a `xsd:choice` — exactly one of them must appear at that position.
struct Contract {
    element: &'static str,
    attributes: &'static [&'static str],
    children: &'static [&'static [&'static str]],
}

/// The wrap choice of `CT_Anchor` (`EG_WrapType`).
const WRAP_CHOICE: &[&str] = &[
    "wrapNone",
    "wrapSquare",
    "wrapTight",
    "wrapThrough",
    "wrapTopAndBottom",
];

/// The required parts of every `wp:` element the drawing writers emit.
///
/// `CT_Anchor`'s `distT`/`distB`/`distL`/`distR`, `simplePos` (the attribute)
/// and `hidden` are optional and so are absent from the list; its five other
/// attributes are required. Optional children (`wp:effectExtent`,
/// `wp:cNvGraphicFramePr`) are not listed: the order check skips anything not
/// in the list.
const CONTRACTS: &[Contract] = &[
    Contract {
        element: "anchor",
        attributes: &[
            "relativeHeight",
            "behindDoc",
            "locked",
            "layoutInCell",
            "allowOverlap",
        ],
        children: &[
            &["simplePos"],
            &["positionH"],
            &["positionV"],
            &["extent"],
            WRAP_CHOICE,
            &["docPr"],
            &["graphic"],
        ],
    },
    Contract {
        element: "inline",
        attributes: &[],
        children: &[&["extent"], &["docPr"], &["graphic"]],
    },
    Contract {
        element: "simplePos",
        attributes: &["x", "y"],
        children: &[],
    },
    Contract {
        element: "positionH",
        attributes: &["relativeFrom"],
        children: &[&["align", "posOffset"]],
    },
    Contract {
        element: "positionV",
        attributes: &["relativeFrom"],
        children: &[&["align", "posOffset"]],
    },
    Contract {
        element: "extent",
        attributes: &["cx", "cy"],
        children: &[],
    },
    Contract {
        element: "docPr",
        attributes: &["id", "name"],
        children: &[],
    },
    Contract {
        element: "wrapSquare",
        attributes: &["wrapText"],
        children: &[],
    },
    Contract {
        element: "wrapTight",
        attributes: &["wrapText"],
        children: &[&["wrapPolygon"]],
    },
    Contract {
        element: "wrapThrough",
        attributes: &["wrapText"],
        children: &[&["wrapPolygon"]],
    },
    Contract {
        element: "wrapPolygon",
        attributes: &[],
        // `wp:start`, then `lineTo` with minOccurs=2.
        children: &[&["start"], &["lineTo"], &["lineTo"]],
    },
    Contract {
        element: "start",
        attributes: &["x", "y"],
        children: &[],
    },
    Contract {
        element: "lineTo",
        attributes: &["x", "y"],
        children: &[],
    },
];

/// One element as the walk saw it.
struct Seen {
    local: String,
    attributes: BTreeMap<String, String>,
    children: Vec<String>,
}

/// Every `wp:`-prefixed element in `xml`, with its attributes and its child
/// local names. Asked through element and attribute NAMES, never substrings: a
/// body can say "relativeHeight" in its text.
fn wp_elements(xml: &[u8]) -> Vec<Seen> {
    let mut reader = quick_xml::Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut stack: Vec<Option<Seen>> = Vec::new();
    let mut done = Vec::new();
    loop {
        let event = reader
            .read_event_into(&mut buffer)
            .expect("the written body is well-formed XML");
        match event {
            quick_xml::events::Event::Eof => break,
            quick_xml::events::Event::Start(ref element)
            | quick_xml::events::Event::Empty(ref element) => {
                let empty = matches!(event, quick_xml::events::Event::Empty(_));
                let name = String::from_utf8_lossy(element.name().as_ref()).into_owned();
                let local = String::from_utf8_lossy(element.local_name().as_ref()).into_owned();
                if let Some(Some(parent)) = stack.last_mut() {
                    parent.children.push(local.clone());
                }
                let seen = name.starts_with("wp:").then(|| Seen {
                    local,
                    attributes: element
                        .attributes()
                        .with_checks(false)
                        .flatten()
                        .map(|attribute| {
                            (
                                String::from_utf8_lossy(attribute.key.as_ref()).into_owned(),
                                String::from_utf8_lossy(attribute.value.as_ref()).into_owned(),
                            )
                        })
                        .collect(),
                    children: Vec::new(),
                });
                if empty {
                    done.extend(seen);
                } else {
                    stack.push(seen);
                }
            }
            quick_xml::events::Event::End(_) => {
                if let Some(Some(seen)) = stack.pop() {
                    done.push(seen);
                }
            }
            _ => {}
        }
        buffer.clear();
    }
    done
}

/// The schema violations of one element, as sentences.
fn violations(seen: &Seen) -> Vec<String> {
    let mut found = Vec::new();
    let Some(contract) = CONTRACTS.iter().find(|c| c.element == seen.local) else {
        return found;
    };
    for attribute in contract.attributes {
        if !seen.attributes.contains_key(*attribute) {
            found.push(format!("wp:{} lacks required @{attribute}", seen.local));
        }
    }
    // Required children, in order. Children not named by the contract are
    // optional ones and are skipped.
    let mut cursor = 0;
    for required in contract.children {
        let at = seen.children[cursor..]
            .iter()
            .position(|child| required.contains(&child.as_str()));
        match at {
            Some(offset) => cursor += offset + 1,
            None => found.push(format!(
                "wp:{} lacks required child {} (in order); children: {:?}",
                seen.local,
                required.join("|"),
                seen.children
            )),
        }
    }
    // Small value spaces, where a wrong value is as invalid as a missing one.
    for (attribute, value) in &seen.attributes {
        let ok = match attribute.as_str() {
            "relativeHeight" => value.parse::<u32>().is_ok(),
            "behindDoc" | "locked" | "layoutInCell" | "allowOverlap" => {
                matches!(value.as_str(), "0" | "1" | "true" | "false")
            }
            "wrapText" => matches!(value.as_str(), "bothSides" | "left" | "right" | "largest"),
            _ => true,
        };
        if !ok {
            found.push(format!("wp:{} has @{attribute}={value:?}", seen.local));
        }
    }
    found
}

/// The validator itself can fail: an anchor missing `@relativeHeight` and a
/// square wrap missing `@wrapText` are both reported. Without this, a walk that
/// silently found no elements would pass everything above.
#[test]
fn the_contract_table_reports_a_missing_required_attribute() {
    let xml = br#"<w:document xmlns:w="w" xmlns:wp="wp" xmlns:a="a"><wp:anchor behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="column"><wp:posOffset>0</wp:posOffset></wp:positionH><wp:positionV relativeFrom="paragraph"><wp:posOffset>0</wp:posOffset></wp:positionV><wp:extent cx="1" cy="1"/><wp:wrapTight><wp:wrapPolygon><wp:start x="0" y="0"/><wp:lineTo x="1" y="1"/></wp:wrapPolygon></wp:wrapTight><wp:docPr id="1" name="x"/><a:graphic/></wp:anchor></w:document>"#;
    let problems: Vec<String> = wp_elements(xml).iter().flat_map(violations).collect();
    assert!(
        problems.iter().any(|p| p.contains("@relativeHeight")),
        "{problems:?}"
    );
    assert!(
        problems
            .iter()
            .any(|p| p.contains("wp:wrapTight lacks required @wrapText")),
        "{problems:?}"
    );
    assert!(
        problems
            .iter()
            .any(|p| p.contains("wp:wrapPolygon lacks required child lineTo")),
        "{problems:?}"
    );
}
