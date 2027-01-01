use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

use crate::sheets::model::ids::StringId;
use crate::sheets::model::style::TextRun;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "StringTableRepr", into = "StringTableRepr")]
pub struct StringTable {
    entries: Vec<String>,
    runs: BTreeMap<u32, Vec<TextRun>>,
    index: HashMap<(String, Vec<TextRun>), u32>,
    preserved: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StringTableRepr {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    entries: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[serde(deserialize_with = "crate::sheets::model::int_keys::deserialize")]
    runs: BTreeMap<u32, Vec<TextRun>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    preserved: Option<u32>,
}

impl StringTable {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn preserve_all(&mut self) {
        self.preserved = self.entries.len() as u32;
    }

    pub fn preserved_len(&self) -> usize {
        self.preserved as usize
    }

    pub fn intern(&mut self, value: &str) -> StringId {
        self.intern_runs(value, Vec::new())
    }

    pub fn intern_rich(&mut self, runs: Vec<TextRun>) -> StringId {
        let text: String = runs.iter().map(|r| r.text.as_str()).collect();
        let plain = runs
            .iter()
            .all(|r| r.font.as_ref().is_none_or(|f| f.is_empty()));
        self.intern_runs(&text, if plain { Vec::new() } else { runs })
    }

    fn intern_runs(&mut self, value: &str, runs: Vec<TextRun>) -> StringId {
        let key = (value.to_owned(), runs.clone());
        if let Some(&index) = self.index.get(&key) {
            return Self::id_for(index);
        }
        let index = self.entries.len() as u32;
        self.entries.push(value.to_owned());
        if !runs.is_empty() {
            self.runs.insert(index, runs);
        }
        self.index.insert(key, index);
        Self::id_for(index)
    }

    pub fn runs(&self, id: StringId) -> Option<&[TextRun]> {
        let index = self.index_of(id)?;
        self.runs.get(&index).map(Vec::as_slice)
    }

    pub fn get(&self, id: StringId) -> Option<&str> {
        let index = self.index_of(id)? as usize;
        self.entries.get(index).map(String::as_str)
    }

    pub fn index_of(&self, id: StringId) -> Option<u32> {
        let index = id.index();
        ((index as usize) < self.entries.len()).then_some(index)
    }

    pub fn iter(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().map(String::as_str)
    }

    pub fn id_at(&self, index: usize) -> Option<StringId> {
        (index < self.entries.len()).then(|| Self::id_for(index as u32))
    }

    pub fn contains(&self, id: StringId) -> bool {
        self.get(id).is_some()
    }

    fn id_for(index: u32) -> StringId {
        StringId::at(index)
    }
}

impl From<StringTableRepr> for StringTable {
    fn from(repr: StringTableRepr) -> Self {
        let StringTableRepr {
            entries,
            runs,
            preserved,
        } = repr;
        let preserved = preserved
            .unwrap_or(entries.len() as u32)
            .min(entries.len() as u32);
        let mut index = HashMap::with_capacity(entries.len());
        for (i, value) in entries.iter().enumerate() {
            let key = (
                value.clone(),
                runs.get(&(i as u32)).cloned().unwrap_or_default(),
            );
            index.entry(key).or_insert(i as u32);
        }
        Self {
            entries,
            runs,
            index,
            preserved,
        }
    }
}

impl From<StringTable> for StringTableRepr {
    fn from(table: StringTable) -> Self {
        let preserved =
            (table.preserved as usize != table.entries.len()).then_some(table.preserved);
        Self {
            entries: table.entries,
            runs: table.runs,
            preserved,
        }
    }
}
