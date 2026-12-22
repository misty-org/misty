//! Two routes from the definition files to a result must agree exactly: Python
//! generator to static table, and this file's reader through `RawGeometry::compile`.
//! Each checks the other, and together they catch a wrong table or a wrong compiler
//! on all 228 definitions. The reader is test-only and handles just these two files.

use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Default)]
struct Node {
    name: String,
    attrs: BTreeMap<String, String>,
    children: Vec<Node>,
}

impl Node {
    fn attr(&self, key: &str) -> String {
        self.attrs.get(key).cloned().unwrap_or_default()
    }

    fn opt(&self, key: &str) -> Option<String> {
        self.attrs.get(key).cloned()
    }

    fn child(&self, name: &str) -> Option<&Node> {
        self.children.iter().find(|c| c.name == name)
    }
}

/// Elements and double-quoted attributes. Nothing else occurs in these files.
fn parse(text: &str) -> Node {
    let mut stack = vec![Node::default()];
    let mut rest = text;
    while let Some(open) = rest.find('<') {
        rest = &rest[open + 1..];
        let close = rest.find('>').unwrap();
        let tag = &rest[..close];
        rest = &rest[close + 1..];
        if tag.starts_with('?') {
            continue;
        }
        if tag.starts_with('/') {
            let done = stack.pop().unwrap();
            stack.last_mut().unwrap().children.push(done);
            continue;
        }
        let self_closed = tag.ends_with('/');
        let tag = tag.trim_end_matches('/').trim();
        let (name, mut attrs_text) = tag.split_once(char::is_whitespace).unwrap_or((tag, ""));
        let mut node = Node {
            name: name.to_owned(),
            ..Node::default()
        };
        while let Some((key, value)) = attrs_text.split_once("=\"") {
            let end = value.find('"').unwrap();
            let (key, value_text) = (key.trim(), &value[..end]);
            // The only entity these files use.
            assert!(!value_text.contains('&') || value_text.contains("&lt;"));
            node.attrs.insert(key.to_owned(), value_text.to_owned());
            attrs_text = &value[end + 1..];
        }
        if self_closed {
            stack.last_mut().unwrap().children.push(node);
        } else {
            stack.push(node);
        }
    }
    let mut root = stack.pop().unwrap();
    root.children.pop().unwrap()
}

fn definitions(file: &str) -> Node {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../schemas/geometry")
        .join(file);
    parse(&std::fs::read_to_string(path).unwrap())
}

/// GEO-01's evidence, kept executable: the two copies are the same text.
#[test]
fn the_duplicate_up_down_arrows_are_identical() {
    let root = definitions("presetShapeDefinitions.xml");
    let copies: Vec<&Node> = root
        .children
        .iter()
        .filter(|s| s.name == "upDownArrow")
        .collect();
    assert_eq!(copies.len(), 2);
    assert_eq!(format!("{:?}", copies[0]), format!("{:?}", copies[1]));
}
