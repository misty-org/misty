use std::collections::BTreeMap;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RetainedSource {
    pub main_document: Vec<u8>,
    pub parts: BTreeMap<String, Vec<u8>>,
}
