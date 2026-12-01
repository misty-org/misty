pub(crate) const FLOAT: i64 = 1;
pub(crate) const INT64: i64 = 7;

fn varint(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        out.push((value as u8) | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

fn number(out: &mut Vec<u8>, field: u32, value: i64) {
    varint(out, u64::from(field << 3));
    varint(out, value as u64);
}

fn bytes(out: &mut Vec<u8>, field: u32, value: &[u8]) {
    varint(out, u64::from((field << 3) | 2));
    varint(out, value.len() as u64);
    out.extend_from_slice(value);
}

pub(crate) enum Dim {
    Fixed(i64),
    Named(&'static str),
}

pub(crate) struct Value {
    name: &'static str,
    kind: i64,
    dims: Vec<Dim>,
}

pub(crate) fn value(name: &'static str, kind: i64, dims: Vec<Dim>) -> Value {
    Value { name, kind, dims }
}

fn value_info(value: &Value) -> Vec<u8> {
    let mut shape = Vec::new();
    for dim in &value.dims {
        let mut entry = Vec::new();
        match dim {
            Dim::Fixed(size) => number(&mut entry, 1, *size),
            Dim::Named(name) => bytes(&mut entry, 2, name.as_bytes()),
        }
        bytes(&mut shape, 1, &entry);
    }
    let mut tensor = Vec::new();
    number(&mut tensor, 1, value.kind);
    bytes(&mut tensor, 2, &shape);
    let mut kind = Vec::new();
    bytes(&mut kind, 1, &tensor);
    let mut info = Vec::new();
    bytes(&mut info, 1, value.name.as_bytes());
    bytes(&mut info, 2, &kind);
    info
}

pub(crate) enum Data {
    Floats(Vec<f32>),
    Ints(Vec<i64>),
}

pub(crate) struct Constant {
    name: &'static str,
    dims: Vec<i64>,
    data: Data,
}

pub(crate) fn floats(name: &'static str, dims: Vec<i64>, data: Vec<f32>) -> Constant {
    Constant {
        name,
        dims,
        data: Data::Floats(data),
    }
}

pub(crate) fn ints(name: &'static str, dims: Vec<i64>, data: Vec<i64>) -> Constant {
    Constant {
        name,
        dims,
        data: Data::Ints(data),
    }
}

fn tensor(constant: &Constant) -> Vec<u8> {
    let mut out = Vec::new();
    for dim in &constant.dims {
        number(&mut out, 1, *dim);
    }
    let (kind, raw): (i64, Vec<u8>) = match &constant.data {
        Data::Floats(values) => (
            FLOAT,
            values
                .iter()
                .flat_map(|value| value.to_le_bytes())
                .collect(),
        ),
        Data::Ints(values) => (
            INT64,
            values
                .iter()
                .flat_map(|value| value.to_le_bytes())
                .collect(),
        ),
    };
    number(&mut out, 2, kind);
    bytes(&mut out, 8, constant.name.as_bytes());
    bytes(&mut out, 9, &raw);
    out
}

pub(crate) enum Attribute {
    Int(&'static str, i64),
    Ints(&'static str, Vec<i64>),
}

pub(crate) struct Node {
    op: &'static str,
    inputs: Vec<&'static str>,
    output: &'static str,
    attributes: Vec<Attribute>,
}

pub(crate) fn node(op: &'static str, inputs: Vec<&'static str>, output: &'static str) -> Node {
    Node {
        op,
        inputs,
        output,
        attributes: Vec::new(),
    }
}

impl Node {
    pub(crate) fn with(mut self, attribute: Attribute) -> Self {
        self.attributes.push(attribute);
        self
    }
}

fn node_bytes(node: &Node) -> Vec<u8> {
    let mut out = Vec::new();
    for input in &node.inputs {
        bytes(&mut out, 1, input.as_bytes());
    }
    bytes(&mut out, 2, node.output.as_bytes());
    bytes(&mut out, 4, node.op.as_bytes());
    for attribute in &node.attributes {
        let mut entry = Vec::new();
        match attribute {
            Attribute::Int(name, value) => {
                bytes(&mut entry, 1, name.as_bytes());
                number(&mut entry, 3, *value);
                number(&mut entry, 20, 2);
            }
            Attribute::Ints(name, values) => {
                bytes(&mut entry, 1, name.as_bytes());
                for value in values {
                    number(&mut entry, 8, *value);
                }
                number(&mut entry, 20, 7);
            }
        }
        bytes(&mut out, 5, &entry);
    }
    out
}

pub(crate) fn model(
    nodes: Vec<Node>,
    constants: Vec<Constant>,
    inputs: Vec<Value>,
    outputs: Vec<Value>,
) -> Vec<u8> {
    let mut graph = Vec::new();
    for node in &nodes {
        bytes(&mut graph, 1, &node_bytes(node));
    }
    bytes(&mut graph, 2, b"test");
    for constant in &constants {
        bytes(&mut graph, 5, &tensor(constant));
    }
    for input in &inputs {
        bytes(&mut graph, 11, &value_info(input));
    }
    for output in &outputs {
        bytes(&mut graph, 12, &value_info(output));
    }
    let mut opset = Vec::new();
    bytes(&mut opset, 1, b"");
    number(&mut opset, 2, 13);
    let mut out = Vec::new();
    number(&mut out, 1, 8);
    bytes(&mut out, 7, &graph);
    bytes(&mut out, 8, &opset);
    out
}

pub(crate) fn word_tokenizer(words: &[&str]) -> String {
    let vocab: serde_json::Map<String, serde_json::Value> = words
        .iter()
        .enumerate()
        .map(|(id, word)| (word.to_string(), serde_json::Value::from(id)))
        .collect();
    serde_json::json!({
        "version": "1.0",
        "truncation": null,
        "padding": null,
        "added_tokens": [],
        "normalizer": null,
        "pre_tokenizer": {"type": "WhitespaceSplit"},
        "post_processor": null,
        "decoder": null,
        "model": {"type": "WordLevel", "vocab": vocab, "unk_token": "[UNK]"}
    })
    .to_string()
}
