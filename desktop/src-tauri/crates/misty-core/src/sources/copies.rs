// Adapted from Spacedrive (Apache-2.0, Copyright 2026 Spacedrive Technology Inc.). See NOTICE.
//! Copies across places, from the content ids every source's store already keeps: how many of a
//! place's files exist somewhere else too, which ones are their only copy, and which files are kept
//! more than once across every place Files reaches. Two files are the same when their sampled
//! content ids match, the same test the index uses, so nothing is read again to answer. A file not
//! identified yet counts as unchecked, never as alone. A folder and the drive it is on both hold the
//! same file, which is one copy, not two.
use std::collections::{HashMap, HashSet};

use serde::Serialize;

use crate::sources::{Origin, Source, SourceId, SourceResult, Sources};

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
    places: HashMap<String, (Source, u64)>,
}

/// Where an item really is, the same for two places that both hold it.
pub fn spot(source: &Source, path: &str) -> String {
    match &source.origin {
        Origin::Local { path: root, .. } => root.join(path).display().to_string(),
        Origin::Cloud {
            service,
            account,
            root,
            options,
        } => format!(
            "{service}\0{account}\0{options:?}\0{}",
            format!("{}/{path}", root.trim_matches('/')).trim_start_matches('/')
        ),
    }
}

impl Gathered {
    fn spot(&self, copy: &Copy) -> String {
        self.places
            .get(&copy.source)
            .map(|(source, _)| spot(source, &copy.path))
            .unwrap_or_default()
    }

    /// Which of these copies have another in a different place.
    fn kept_elsewhere(&self, copies: &[Copy]) -> Vec<bool> {
        if copies.iter().all(|copy| copy.source == copies[0].source) {
            return vec![false; copies.len()];
        }
        let spots: Vec<String> = copies.iter().map(|copy| self.spot(copy)).collect();
        copies
            .iter()
            .zip(&spots)
            .map(|(copy, spot)| {
                copies
                    .iter()
                    .zip(&spots)
                    .any(|(other, at)| other.source != copy.source && at != spot)
            })
            .collect()
    }
}

fn gather(sources: &Sources) -> SourceResult<Gathered> {
    let mut by_content: HashMap<String, Vec<Copy>> = HashMap::new();
    let mut places = HashMap::new();
    for source in sources.list()? {
        let store = sources.store(&source.id)?;
        for (content_id, path, size) in store.identified()? {
            by_content.entry(content_id).or_default().push(Copy {
                source: source.id.0.clone(),
                source_name: source.name.clone(),
                path,
                size,
            });
        }
        places.insert(source.id.0.clone(), (source, store.files()?));
    }
    Ok(Gathered { by_content, places })
}

pub fn redundancy(focus: Option<&SourceId>, most: usize) -> SourceResult<Redundancy> {
    let sources = Sources::get()?;
    let gathered = gather(sources)?;
    let mut places: HashMap<String, PlaceCopies> = gathered
        .places
        .iter()
        .map(|(id, (source, files))| {
            (
                id.clone(),
                PlaceCopies {
                    source: id.clone(),
                    name: source.name.clone(),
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
        let elsewhere = gathered.kept_elsewhere(copies);
        for (copy, elsewhere) in copies.iter().zip(elsewhere) {
            let Some(place) = places.get_mut(&copy.source) else {
                continue;
            };
            place.checked += 1;
            if elsewhere {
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
    only_here.sort_by_key(|copy| std::cmp::Reverse(copy.size));
    let mut places: Vec<PlaceCopies> = places
        .into_values()
        .filter(|place| focus.is_none_or(|focus| focus.0 == place.source))
        .collect();
    places.sort_by_key(|place| place.name.to_lowercase());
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
        .iter()
        .filter(|(_, copies)| copies.len() > 1)
        .filter_map(|(content_id, copies)| {
            let size = copies.first()?.size;
            let mut spots = HashSet::new();
            let mut copies: Vec<Copy> = copies
                .iter()
                .filter(|copy| spots.insert(gathered.spot(copy)))
                .cloned()
                .collect();
            if size == 0 || copies.len() < 2 {
                return None;
            }
            copies.sort_by(|a, b| (&a.source_name, &a.path).cmp(&(&b.source_name, &b.path)));
            Some(DuplicateSet {
                content_id: content_id.clone(),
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
    use crate::sources::{Availability, SourceKind};

    fn place(id: &str, origin: Origin) -> (String, (Source, u64)) {
        let source = Source {
            id: SourceId(id.into()),
            kind: SourceKind::Folder,
            name: id.into(),
            origin,
            contents: false,
            versions: false,
            availability: Availability::Live,
            created_at: 0,
            indexed_at: None,
            records: 0,
            bytes: 0,
        };
        (id.to_owned(), (source, 0))
    }

    fn folder(id: &str, path: &str) -> (String, (Source, u64)) {
        place(
            id,
            Origin::Local {
                path: path.into(),
                volume: None,
            },
        )
    }

    fn bucket(id: &str, root: &str) -> (String, (Source, u64)) {
        place(
            id,
            Origin::Cloud {
                service: "s3".into(),
                account: "photos".into(),
                root: root.into(),
                options: Default::default(),
            },
        )
    }

    fn copy(source: &str, path: &str) -> Copy {
        Copy {
            source: source.into(),
            source_name: source.into(),
            path: path.into(),
            size: 1,
        }
    }

    #[test]
    fn a_copy_is_elsewhere_only_when_it_is_another_file_in_another_place() {
        let gathered = Gathered {
            by_content: HashMap::new(),
            places: HashMap::from([
                folder("drive", "/Volumes/Drive"),
                folder("trip", "/Volumes/Drive/Trip"),
                bucket("bucket", ""),
                bucket("part", "/2024/"),
            ]),
        };
        let elsewhere = |copies: &[Copy]| gathered.kept_elsewhere(copies);
        assert_eq!(elsewhere(&[copy("drive", "x")]), [false]);
        assert_eq!(
            elsewhere(&[copy("drive", "x"), copy("drive", "y")]),
            [false, false]
        );
        assert_eq!(
            elsewhere(&[copy("drive", "Trip/a.jpg"), copy("trip", "a.jpg")]),
            [false, false]
        );
        assert_eq!(
            elsewhere(&[copy("bucket", "2024/a.jpg"), copy("part", "a.jpg")]),
            [false, false]
        );
        assert_eq!(
            elsewhere(&[
                copy("drive", "Trip/a.jpg"),
                copy("trip", "a.jpg"),
                copy("bucket", "a.jpg"),
            ]),
            [true, true, true]
        );
    }
}
