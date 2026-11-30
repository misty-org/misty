// Adapted from Spacedrive (Apache-2.0, Copyright 2026 Spacedrive Technology Inc.). See NOTICE.
//! Copies across places, from the content ids every source's store already keeps: how many of a
//! place's files exist somewhere else too, which ones are their only copy, and which files are kept
//! more than once across every place Files reaches. Two files are the same when their sampled
//! content ids match, the same test the index uses, so nothing is read again to answer. A file not
//! identified yet counts as unchecked, never as alone.
use std::collections::HashMap;

use serde::Serialize;

use crate::{SourceId, SourceResult, Sources};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Copy {
    pub source: String,
    pub source_name: String,
    pub path: String,
    pub size: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaceCopies {
    pub source: String,
    pub name: String,
    pub files: u64,
    pub checked: u64,
    pub elsewhere: u64,
    pub alone: u64,
    pub alone_bytes: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Redundancy {
    pub places: Vec<PlaceCopies>,
    pub only_here: Vec<Copy>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateSet {
    pub content_id: String,
    pub size: u64,
    pub copies: Vec<Copy>,
}

struct Gathered {
    by_content: HashMap<String, Vec<Copy>>,
    names: Vec<(String, String, u64)>,
}

fn gather(sources: &Sources) -> SourceResult<Gathered> {
    let mut by_content: HashMap<String, Vec<Copy>> = HashMap::new();
    let mut names = Vec::new();
    for source in sources.list()? {
        let store = sources.store(&source.id)?;
        names.push((source.id.0.clone(), source.name.clone(), store.files()?));
        for (content_id, path, size) in store.identified()? {
            by_content.entry(content_id).or_default().push(Copy {
                source: source.id.0.clone(),
                source_name: source.name.clone(),
                path,
                size,
            });
        }
    }
    Ok(Gathered { by_content, names })
}

fn places_holding(copies: &[Copy]) -> usize {
    let mut seen: Vec<&str> = copies.iter().map(|copy| copy.source.as_str()).collect();
    seen.sort_unstable();
    seen.dedup();
    seen.len()
}

pub fn redundancy(focus: Option<&SourceId>, most: usize) -> SourceResult<Redundancy> {
    let sources = Sources::get()?;
    let gathered = gather(sources)?;
    let mut places: HashMap<String, PlaceCopies> = gathered
        .names
        .iter()
        .map(|(id, name, files)| {
            (
                id.clone(),
                PlaceCopies {
                    source: id.clone(),
                    name: name.clone(),
                    files: *files,
                    checked: 0,
                    elsewhere: 0,
                    alone: 0,
                    alone_bytes: 0,
                },
            )
        })
        .collect();
    let mut only_here = Vec::new();
    for copies in gathered.by_content.values() {
        let spread = places_holding(copies);
        for copy in copies {
            let Some(place) = places.get_mut(&copy.source) else {
                continue;
            };
            place.checked += 1;
            if spread > 1 {
                place.elsewhere += 1;
            } else {
                place.alone += 1;
                place.alone_bytes += copy.size;
                if focus.is_none_or(|focus| focus.0 == copy.source) && only_here.len() < most {
                    only_here.push(copy.clone());
                }
            }
        }
    }
    only_here.sort_by(|a, b| b.size.cmp(&a.size));
    let mut places: Vec<PlaceCopies> = places
        .into_values()
        .filter(|place| focus.is_none_or(|focus| focus.0 == place.source))
        .collect();
    places.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(Redundancy { places, only_here })
}

pub fn copies_of(content_id: &str) -> SourceResult<Vec<Copy>> {
    let sources = Sources::get()?;
    let mut found = Vec::new();
    for source in sources.list()? {
        let store = sources.store(&source.id)?;
        for path in store.holding(content_id)? {
            let size = store.get(&path)?.map(|record| record.size).unwrap_or(0);
            found.push(Copy {
                source: source.id.0.clone(),
                source_name: source.name.clone(),
                path,
                size,
            });
        }
    }
    Ok(found)
}

pub fn duplicates(most: usize) -> SourceResult<Vec<DuplicateSet>> {
    let sources = Sources::get()?;
    let gathered = gather(sources)?;
    let mut sets: Vec<DuplicateSet> = gathered
        .by_content
        .into_iter()
        .filter(|(_, copies)| copies.len() > 1)
        .filter_map(|(content_id, mut copies)| {
            let size = copies.first()?.size;
            if size == 0 {
                return None;
            }
            copies.sort_by(|a, b| (&a.source_name, &a.path).cmp(&(&b.source_name, &b.path)));
            Some(DuplicateSet {
                content_id,
                size,
                copies,
            })
        })
        .collect();
    sets.sort_by(|a, b| {
        let wasted = |set: &DuplicateSet| set.size * (set.copies.len() as u64 - 1);
        wasted(b).cmp(&wasted(a))
    });
    sets.truncate(most);
    Ok(sets)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn copy(source: &str, path: &str) -> Copy {
        Copy {
            source: source.into(),
            source_name: source.into(),
            path: path.into(),
            size: 1,
        }
    }

    #[test]
    fn two_copies_in_one_place_are_still_one_place() {
        assert_eq!(places_holding(&[copy("a", "x"), copy("a", "y")]), 1);
        assert_eq!(places_holding(&[copy("a", "x"), copy("b", "x")]), 2);
    }
}
