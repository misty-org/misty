//! Searching places: what files say (the content index, transcripts included), names, and meaning,
//! for Files and for agents, each hit with the place item it names.
use super::*;

pub(crate) fn search_content(
    query: &str,
    folder: Option<&std::path::Path>,
    limit: usize,
) -> Result<Vec<(Hit, String)>, String> {
    let sources = sources()?;
    let all = sources.list().map_err(text)?;
    let under = folder.and_then(|folder| {
        all.iter().find_map(|source| {
            let root = source.local_root()?;
            let relative = sources::store::relative(root, folder)?;
            Some((source.id.0.clone(), relative))
        })
    });
    let hits = sources
        .content()
        .search(
            query,
            None,
            under
                .as_ref()
                .map(|(source, path)| (source.as_str(), path.as_str())),
            limit,
        )
        .map_err(text)?;
    Ok(with_full(&all, hits))
}

pub(crate) fn with_full(all: &[Source], hits: Vec<Hit>) -> Vec<(Hit, String)> {
    hits.into_iter()
        .filter_map(|hit| {
            let source = all.iter().find(|source| source.id.0 == hit.source)?;
            let full = match source.local_root() {
                Some(root) => sources::store::absolute(root, &hit.path)
                    .display()
                    .to_string(),
                None => format!("{}/{}", source.uri(), hit.path),
            };
            Some((hit, full))
        })
        .collect()
}

pub(crate) fn search_meaning(query: &str, limit: usize) -> Result<Vec<(Hit, String)>, String> {
    let app = meaning::app().ok_or("Search by meaning isn't set up.")?;
    let hits = meaning::hits(app, query, None, limit)?;
    if hits.is_empty() && !crate::models::in_use_any(app) {
        return Err(
            "Search by meaning needs a text or picture model; the person gets one in Explore, under Models."
                .into(),
        );
    }
    let all = sources()?.list().map_err(text)?;
    Ok(with_full(&all, hits))
}

pub(crate) fn agent_search_content(input: &Value) -> Result<Value, String> {
    let query = input["query"]
        .as_str()
        .map(str::trim)
        .filter(|query| !query.is_empty())
        .ok_or("Say query.")?;
    let folder = match input["folder"]
        .as_str()
        .filter(|folder| !folder.trim().is_empty())
    {
        Some(folder) => Some(crate::files::agent_paths::admit(
            folder,
            file_access::Access::Read,
        )?),
        None => None,
    };
    let limit = input["limit"].as_u64().unwrap_or(20).clamp(1, 50) as usize;
    let caller = crate::files::agent_authorize::caller();
    let found = if input["meaning"].as_bool() == Some(true) {
        search_meaning(query, limit * 2)?
    } else {
        search_content(query, folder.as_deref(), limit * 2)?
    };
    let mut results = Vec::new();
    for (hit, full) in found {
        if let Some(caller) = &caller {
            let path = std::path::Path::new(&full);
            if path.is_absolute()
                && crate::files::agent_authorize::decide(caller, path, file_access::Access::Read)
                    .is_err()
            {
                continue;
            }
        }
        results.push(json!({
            "path": full,
            "name": hit.name,
            "score": hit.score,
            "snippet": hit.snippet,
            "atSeconds": hit.at_ms.map(|ms| ms as f64 / 1000.0),
        }));
        if results.len() >= limit {
            break;
        }
    }
    Ok(json!({ "query": query, "results": results }))
}

#[tauri::command]
pub async fn sources_transcribed(
    webview: tauri::Webview,
    paths: Vec<String>,
) -> Result<Vec<String>, String> {
    crate::project::person_window(&webview)?;
    crate::files::blocking(move || {
        let sources = sources()?;
        let all = sources.list().map_err(text)?;
        let mut heard = Vec::new();
        for path in paths {
            let full = std::path::PathBuf::from(&path);
            let found = all.iter().find_map(|source| {
                let root = source.local_root()?;
                let relative = sources::store::relative(root, &full)?;
                Some((source.id.clone(), relative))
            });
            let Some((id, relative)) = found else {
                continue;
            };
            let kept = sources
                .store(&id)
                .ok()
                .and_then(|store| store.transcript(&relative).ok().flatten());
            if kept.is_some() {
                heard.push(path);
            }
        }
        Ok(heard)
    })
    .await
}

#[tauri::command]
pub async fn sources_search(
    webview: tauri::Webview,
    query: String,
    folder: Option<String>,
    source: Option<String>,
    path: Option<String>,
    limit: Option<usize>,
) -> Result<Vec<Value>, String> {
    crate::project::person_window(&webview)?;
    crate::files::blocking(move || {
        let limit = limit.unwrap_or(50).clamp(1, 200);
        let sources = sources()?;
        let named = source.clone().map(|id| {
            (
                id,
                path.clone()
                    .unwrap_or_default()
                    .trim_matches('/')
                    .to_owned(),
            )
        });
        let hits = match source {
            Some(id) => {
                let prefix = path.unwrap_or_default();
                sources
                    .content()
                    .search(
                        &query,
                        None,
                        Some((id.as_str(), prefix.trim_matches('/'))),
                        limit,
                    )
                    .map_err(text)?
                    .into_iter()
                    .map(|hit| (hit, String::new()))
                    .collect()
            }
            None => search_content(&query, folder.map(PathBuf::from).as_deref(), limit)?,
        };
        let all = sources.list().map_err(text)?;
        let mut found: Vec<Value> = hits
            .into_iter()
            .filter_map(|(hit, _)| found_item(sources, &all, hit))
            .collect();
        if let Some((id, prefix)) = named {
            let words: Vec<String> = query
                .split_whitespace()
                .map(|word| word.trim_matches('"').to_lowercase())
                .filter(|word| !word.is_empty())
                .collect();
            let store = sources.store(&SourceId(id.clone())).map_err(text)?;
            let inside = |path: &str| {
                prefix.is_empty() || path == prefix || path.starts_with(&format!("{prefix}/"))
            };
            for record in store.find_names(&words, limit).map_err(text)? {
                if !inside(&record.path) {
                    continue;
                }
                let hit = Hit {
                    source: id.clone(),
                    path: record.path,
                    name: record.name,
                    score: 0.0,
                    snippet: String::new(),
                    at_ms: None,
                };
                if let Some(item) = found_item(sources, &all, hit) {
                    found.push(item);
                }
            }
        }
        Ok(found)
    })
    .await
}

pub(crate) fn found_item(sources: &Sources, all: &[Source], hit: Hit) -> Option<Value> {
    let source = all.iter().find(|source| source.id.0 == hit.source)?;
    let item = match source.local_root() {
        Some(root) => {
            let full = sources::store::absolute(root, &hit.path);
            let entry = crate::files::entry::entry_for(&full).ok()?;
            json!({ "kind": "disk", "entry": entry })
        }
        None => {
            let record = sources
                .store(&source.id)
                .ok()?
                .get(&hit.path)
                .ok()
                .flatten()?;
            json!({
                "kind": "source",
                "source": source.id.0,
                "writable": matches!(source.origin, Origin::Cloud { .. } | Origin::Computer { .. }),
                "stat": {
                    "path": record.path,
                    "name": record.name,
                    "folder": record.folder,
                    "size": record.size,
                    "modified": record.modified,
                },
            })
        }
    };
    Some(json!({
        "item": item,
        "snippet": hit.snippet,
        "atMs": hit.at_ms,
        "score": hit.score,
    }))
}

#[cfg(test)]
#[path = "search_tests.rs"]
mod tests;
