use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PersonalViews {
    hidden: BTreeMap<usize, BTreeSet<u32>>,
}

impl PersonalViews {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set(&mut self, sheet: usize, rows: BTreeSet<u32>) {
        self.hidden.insert(sheet, rows);
    }

    pub fn clear(&mut self, sheet: usize) {
        self.hidden.remove(&sheet);
    }

    pub fn clear_all(&mut self) {
        self.hidden.clear();
    }

    #[must_use]
    pub fn has_view(&self, sheet: usize) -> bool {
        self.hidden.contains_key(&sheet)
    }

    #[must_use]
    pub fn hidden_rows(&self, sheet: usize) -> Option<&BTreeSet<u32>> {
        self.hidden.get(&sheet)
    }

    #[must_use]
    pub fn hides(&self, sheet: usize, row: u32) -> bool {
        self.hidden
            .get(&sheet)
            .is_some_and(|rows| rows.contains(&row))
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.hidden.is_empty()
    }

    pub fn resequence(&mut self, remap: impl Fn(usize) -> Option<usize>) {
        self.hidden = std::mem::take(&mut self.hidden)
            .into_iter()
            .filter_map(|(sheet, rows)| remap(sheet).map(|now| (now, rows)))
            .collect();
    }
}

#[cfg(test)]
mod tests;
