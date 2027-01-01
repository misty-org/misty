// SPDX-License-Identifier: Apache-2.0

use std::collections::BTreeMap;

struct Contract {
    element: &'static str,
    attributes: &'static [&'static str],
    children: &'static [&'static [&'static str]],
}

const WRAP_CHOICE: &[&str] = &[
    "wrapNone",
    "wrapSquare",
    "wrapTight",
    "wrapThrough",
    "wrapTopAndBottom",
];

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

struct Seen {
    local: String,
    attributes: BTreeMap<String, String>,
    children: Vec<String>,
}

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
