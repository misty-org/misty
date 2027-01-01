//! Searching places: what files say (the content index), and names in the places that Files' own
//! index doesn't cover, each hit with the item it names.
use misty_core::sources::content_index::Hit;

use super::items::{shown, ShownItem};
use super::*;

const HITS_MOST: usize = 200;

#[derive(Debug, Serialize)]
pub struct Found {
    item: ShownItem,
    snippet: String,
    score: f32,
}

fn found(all: &[Source], hit: Hit) -> Option<Found> {
    let source = all.iter().find(|source| source.id.0 == hit.source)?;
    Some(Found {
        item: shown(source, &hit.path)?,
        snippet: hit.snippet,
        score: hit.score,
    })
}

/// Where to look: a place and a folder in it, or everywhere.
type Under = Option<(String, String)>;

fn under_folder(all: &[Source], folder: &Path) -> Under {
    all.iter().find_map(|source| {
        let relative = misty_core::sources::store::relative(source.local_root()?, folder)?;
        Some((source.id.0.clone(), relative))
    })
}

fn search(query: &str, all: &[Source], under: &Under, limit: usize) -> Result<Vec<Found>, String> {
    let sources = sources()?;
    let inside = under
        .as_ref()
        .map(|(source, path)| (source.as_str(), path.as_str()));
    let hits = sources
        .content()
        .search(query, inside, limit)
        .map_err(text)?;
    let mut results: Vec<Found> = hits.into_iter().filter_map(|hit| found(all, hit)).collect();
    let words: Vec<String> = query
        .split_whitespace()
        .map(|word| word.trim_matches('"').to_lowercase())
        .filter(|word| !word.is_empty())
        .collect();
    if words.is_empty() {
        return Ok(results);
    }
    for source in all {
        let folder = match inside {
            Some((id, folder)) if id == source.id.0 => folder,
            None if source.local_root().is_none() => "",
            _ => continue,
        };
        let store = sources.store(&source.id).map_err(text)?;
        for record in store.find_names(&words, folder, limit).map_err(text)? {
            let hit = Hit {
                source: source.id.0.clone(),
                path: record.path,
                name: record.name,
                score: 0.0,
                snippet: String::new(),
            };
            results.extend(found(all, hit));
        }
    }
    Ok(results)
}

#[tauri::command]
pub async fn sources_search(
    webview: tauri::Webview,
    query: String,
    folder: Option<String>,
    source: Option<String>,
    path: Option<String>,
    limit: Option<usize>,
) -> Result<Vec<Found>, String> {
    person_window(&webview)?;
    blocking(move || {
        let all = sources()?.list().map_err(text)?;
        let under = match (source, folder) {
            (Some(source), _) => {
                let path = path.unwrap_or_default();
                Some((source, path.trim_matches('/').to_owned()))
            }
            (None, Some(folder)) => match under_folder(&all, &asked_path(&folder)?) {
                Some(under) => Some(under),
                None => return Ok(Vec::new()),
            },
            (None, None) => None,
        };
        search(
            &query,
            &all,
            &under,
            limit.unwrap_or(50).clamp(1, HITS_MOST),
        )
    })
    .await
}

#[cfg(test)]
#[path = "search_tests.rs"]
mod tests;
