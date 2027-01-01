//! What a place holds, for the Files page: listing, reading, tags, pictures by date, and the changes
//! cloud storage and servers take. A place on this computer is changed through Files' own commands.
use std::{
    collections::HashMap,
    sync::{Arc, LazyLock},
    time::Instant,
};

use misty_core::sources::store::{Record, Store, Tag};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

use super::*;
use crate::files::entry::{files_entry_for, FileEntry};
use crate::files::transfer::Failure;

const BY_DATE_MOST: usize = 5000;
/// Stands for all places at once, whose own ids are UUIDs.
const EVERY_PLACE: &str = "all";
const LIST_AGAIN: Duration = Duration::from_secs(5 * 60);

#[derive(Clone, Debug, Serialize)]
pub struct Listed {
    #[serde(flatten)]
    pub stat: bytes::Stat,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<Tag>,
}

impl Listed {
    fn of(store: &Store, record: Record) -> Self {
        Self {
            tags: store.tags_of(&record.path).unwrap_or_default(),
            stat: bytes::Stat {
                path: record.path,
                name: record.name,
                folder: record.folder,
                size: record.size,
                modified: record.modified,
                online_only: record.online_only,
                ..bytes::Stat::default()
            },
        }
    }
}

/// An item as the page shows it, wherever it is.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum ShownItem {
    Disk {
        entry: Box<FileEntry>,
    },
    Source {
        source: String,
        writable: bool,
        stat: Listed,
    },
}

/// The item at a path of a place, unless it is gone.
pub(super) fn shown(source: &Source, path: &str) -> Option<ShownItem> {
    if let Some(root) = source.local_root() {
        let full = misty_core::sources::store::absolute(root, path).ok()?;
        return shown_on_disk(&full);
    }
    let store = Sources::get().ok()?.store(&source.id).ok()?;
    let record = store.get(path).ok()??;
    Some(ShownItem::Source {
        source: source.id.0.clone(),
        writable: true,
        stat: Listed::of(&store, record),
    })
}

pub(super) fn shown_on_disk(path: &Path) -> Option<ShownItem> {
    Some(ShownItem::Disk {
        entry: Box::new(files_entry_for(path).ok()?),
    })
}

fn reader_of(source: &Source) -> Result<Arc<dyn bytes::ByteProvider>, String> {
    bytes::provider_for(source, &sources()?.cache()).map_err(text)
}

/// The storage behind a place that Files changes itself.
pub(super) fn storage_of(id: &str) -> Result<(Source, cloud::CloudProvider), String> {
    let source = source_named(id)?;
    if source.local_root().is_some() {
        return Err("That place is changed in its own folder on this computer.".into());
    }
    let storage = cloud::CloudProvider::for_source(&source).map_err(text)?;
    Ok((source, storage))
}

fn refreshed(source: &Source) {
    let _ = index::changed(source);
    changed();
}

/// Whether to list a place that isn't live again because a folder of it could be read. Not at every
/// read: the page reads its folders again whenever a listing found something.
fn worth_listing(id: &SourceId, now: Instant) -> bool {
    static LISTED: LazyLock<Mutex<HashMap<String, Instant>>> = LazyLock::new(Mutex::default);
    let mut listed = LISTED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if listed
        .get(&id.0)
        .is_some_and(|last| now.saturating_duration_since(*last) < LIST_AGAIN)
    {
        return false;
    }
    listed.insert(id.0.clone(), now);
    true
}

#[tauri::command]
pub async fn sources_list_dir(
    webview: tauri::Webview,
    id: String,
    path: String,
) -> Result<Vec<Listed>, String> {
    person_window(&webview)?;
    let sources = sources()?;
    let source = source_named(&id)?;
    let listed = match reader_of(&source)?.list(&path).await {
        Ok(listed) => listed,
        Err(error) => {
            if error.offline() && source.availability == Availability::Live {
                let _ = sources.set_availability(&source.id, Availability::Degraded);
                changed();
            }
            return Err(text(error));
        }
    };
    if source.availability != Availability::Live && worth_listing(&source.id, Instant::now()) {
        let _ = index::index_now(&source);
    }
    let store = sources.store(&source.id).map_err(text)?;
    let mut tags: BTreeMap<String, Vec<Tag>> = BTreeMap::new();
    for (path, tag) in store.tags_under(&path).unwrap_or_default() {
        tags.entry(path).or_default().push(tag);
    }
    Ok(listed
        .into_iter()
        .map(|stat| Listed {
            tags: tags.remove(&stat.path).unwrap_or_default(),
            stat,
        })
        .collect())
}

#[tauri::command]
pub async fn sources_media(
    webview: tauri::Webview,
    id: String,
    path: String,
) -> Result<Option<misty_core::sources::media::Media>, String> {
    person_window(&webview)?;
    blocking(move || {
        sources()?
            .store(&SourceId(id))
            .and_then(|store| store.media(&path))
            .map_err(text)
    })
    .await
}

/// A picture or video of any place, and when it was taken.
#[derive(Debug, Serialize)]
pub struct Dated {
    pub item: ShownItem,
    taken: Option<i64>,
}

#[derive(Serialize)]
#[serde(untagged)]
pub enum ByDate {
    Place(Vec<Listed>),
    Every(Vec<Dated>),
}

fn by_date(id: &str) -> Result<Vec<Listed>, String> {
    let store = sources()?.store(&SourceId(id.to_owned())).map_err(text)?;
    Ok(store
        .by_date(BY_DATE_MOST)
        .map_err(text)?
        .into_iter()
        .map(|(record, taken)| {
            let mut listed = Listed::of(&store, record);
            listed.stat.modified = taken.unwrap_or(listed.stat.modified);
            listed
        })
        .collect())
}

/// The newest of all places together. One folder may be in two places, and is shown once.
pub(super) fn every_by_date(most: usize) -> Result<Vec<Dated>, String> {
    let sources = sources()?;
    let mut found = Vec::new();
    for source in sources.list().map_err(text)? {
        let Ok(store) = sources.store(&source.id) else {
            continue;
        };
        for (record, taken) in store.by_date(most).map_err(text)? {
            let at = taken.unwrap_or(record.modified);
            found.push((at, source.clone(), record.path, taken));
        }
    }
    found.sort_by_key(|(at, ..)| std::cmp::Reverse(*at));
    let mut seen = std::collections::HashSet::new();
    let once = found.into_iter().filter_map(|(_, source, path, taken)| {
        let item = shown(&source, &path)?;
        let named = match &item {
            ShownItem::Disk { entry } => entry.path.clone(),
            ShownItem::Source { source, .. } => format!("{source}:{path}"),
        };
        seen.insert(named).then_some(Dated { item, taken })
    });
    Ok(once.take(most).collect())
}

/// The pictures and videos of one place or of `EVERY_PLACE`, newest first by when each was taken.
#[tauri::command]
pub async fn sources_by_date(webview: tauri::Webview, id: String) -> Result<ByDate, String> {
    person_window(&webview)?;
    blocking(move || {
        if id == EVERY_PLACE {
            every_by_date(BY_DATE_MOST).map(ByDate::Every)
        } else {
            by_date(&id).map(ByDate::Place)
        }
    })
    .await
}

#[tauri::command]
pub async fn sources_set_tags(
    webview: tauri::Webview,
    id: String,
    paths: Vec<String>,
    tags: Vec<Tag>,
) -> Result<(), String> {
    person_window(&webview)?;
    blocking(move || {
        let store = sources()?.store(&SourceId(id)).map_err(text)?;
        for path in &paths {
            store.set_tags(path, &tags).map_err(text)?;
        }
        changed();
        Ok(())
    })
    .await
}

#[derive(Serialize)]
pub struct Tagged {
    source: String,
    writable: bool,
    #[serde(flatten)]
    listed: Listed,
}

/// What has a tag in the places whose tags Misty keeps, since they have none of their own.
fn tagged(name: &str) -> Result<Vec<Tagged>, String> {
    let sources = sources()?;
    let mut found = Vec::new();
    for source in sources.list().map_err(text)? {
        if source.local_root().is_some() {
            continue;
        }
        let store = sources.store(&source.id).map_err(text)?;
        for record in store.tagged(name).map_err(text)? {
            found.push(Tagged {
                source: source.id.0.clone(),
                writable: true,
                listed: Listed::of(&store, record),
            });
        }
    }
    Ok(found)
}

#[tauri::command]
pub async fn sources_tagged(webview: tauri::Webview, name: String) -> Result<Vec<Tagged>, String> {
    person_window(&webview)?;
    blocking(move || tagged(&name)).await
}

#[tauri::command]
pub async fn sources_tag_names(webview: tauri::Webview) -> Result<Vec<Tag>, String> {
    person_window(&webview)?;
    blocking(move || {
        let sources = sources()?;
        let mut names: BTreeMap<String, Tag> = BTreeMap::new();
        for source in sources.list().map_err(text)? {
            for tag in sources
                .store(&source.id)
                .and_then(|store| store.tag_names())
                .unwrap_or_default()
            {
                names.entry(tag.name.clone()).or_insert(tag);
            }
        }
        Ok(names.into_values().collect())
    })
    .await
}

/// Renames a tag, or takes it away, in every place whose tags Misty keeps.
pub(crate) fn change_tag(name: &str, to: Option<&Tag>) -> Result<(), String> {
    let sources = sources()?;
    for source in sources.list().map_err(text)? {
        sources
            .store(&source.id)
            .and_then(|store| store.change_tag(name, to))
            .map_err(text)?;
    }
    changed();
    Ok(())
}

pub(crate) type Preview = (Arc<dyn bytes::ByteProvider>, bytes::Stat, Option<String>);

/// A place's file for its preview, with its content id when the version there is the one indexed.
pub(crate) fn provider_for_preview(id: &str, path: &str) -> Result<Preview, String> {
    let source = source_named(id)?;
    let provider = reader_of(&source)?;
    let stat = tauri::async_runtime::block_on(provider.stat(path)).map_err(text)?;
    let content = sources()?
        .store(&source.id)
        .ok()
        .and_then(|store| store.get(path).ok().flatten())
        .filter(|record| record.size == stat.size && record.modified == stat.modified)
        .and_then(|record| record.content_id);
    Ok((provider, stat, content))
}

#[tauri::command]
pub async fn sources_read(
    webview: tauri::Webview,
    id: String,
    path: String,
    offset: u64,
    length: u64,
) -> Result<tauri::ipc::Response, String> {
    person_window(&webview)?;
    let provider = reader_of(&source_named(&id)?)?;
    let bytes = provider
        .read_range(&path, offset, length)
        .await
        .map_err(text)?;
    Ok(tauri::ipc::Response::new(bytes))
}

#[derive(Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Making {
    Folder,
    File,
}

#[tauri::command]
pub async fn sources_create(
    webview: tauri::Webview,
    id: String,
    folder: String,
    name: String,
    kind: Making,
) -> Result<bytes::Stat, String> {
    person_window(&webview)?;
    let (source, storage) = storage_of(&id)?;
    let made = storage
        .create(&folder, &name, kind == Making::Folder)
        .await
        .map_err(text)?;
    refreshed(&source);
    Ok(made)
}

#[tauri::command]
pub async fn sources_rename(
    webview: tauri::Webview,
    id: String,
    path: String,
    name: String,
    folder: Option<bool>,
) -> Result<String, String> {
    person_window(&webview)?;
    let (source, storage) = storage_of(&id)?;
    let renamed = storage
        .rename_as(&path, &name, folder)
        .await
        .map_err(text)?;
    if let Ok(store) = sources()?.store(&source.id) {
        let _ = store.move_tags(path.trim_matches('/'), &renamed);
    }
    refreshed(&source);
    Ok(renamed)
}

/// Asks before something goes for good, in the system's own dialog, so a page can't answer for the
/// person.
pub(super) async fn agreed_for_good(paths: &[String], place: &str) -> Result<(), String> {
    let what = match paths {
        [one] => format!(
            "\u{201c}{}\u{201d}",
            misty_core::sources::store::name_of(one)
        ),
        many => format!("{} items", many.len()),
    };
    let title = format!("Delete {what} from {place}?");
    let agreed = blocking(move || {
        let (send, receive) = std::sync::mpsc::channel();
        crate::files::app()?
            .dialog()
            .message("This storage has no trash Misty can use, so it's deleted for good. You can't undo this.")
            .title(title)
            .kind(MessageDialogKind::Warning)
            .buttons(MessageDialogButtons::OkCancelCustom(
                "Delete".into(),
                "Cancel".into(),
            ))
            .show(move |agreed| {
                let _ = send.send(agreed);
            });
        Ok(receive.recv().unwrap_or(false))
    })
    .await?;
    if agreed {
        Ok(())
    } else {
        Err("Nothing was deleted.".into())
    }
}

/// An item the person picked. A bucket can show a file and a folder of one path.
#[derive(Deserialize)]
pub struct Picked {
    path: String,
    folder: bool,
}

#[tauri::command]
pub async fn sources_trash(
    webview: tauri::Webview,
    id: String,
    items: Vec<Picked>,
) -> Result<Vec<Failure>, String> {
    person_window(&webview)?;
    if items.is_empty() {
        return Ok(Vec::new());
    }
    let (source, storage) = storage_of(&id)?;
    if !storage.keeps_trash() {
        let paths: Vec<String> = items.iter().map(|item| item.path.clone()).collect();
        agreed_for_good(&paths, &source.name).await?;
    }
    let mut failed = Vec::new();
    for Picked { path, folder } in items {
        if let Err(error) = storage.delete_as(&path, Some(folder)).await {
            failed.push(Failure {
                path,
                error: text(error),
                code: None,
            });
        }
    }
    refreshed(&source);
    Ok(failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reading_folders_of_a_place_in_doubt_lists_it_once_in_a_while() {
        let (id, other) = (SourceId("doubted".into()), SourceId("another".into()));
        let start = Instant::now();
        assert!(worth_listing(&id, start));
        assert!(!worth_listing(&id, start));
        assert!(!worth_listing(&id, start + LIST_AGAIN / 2));
        assert!(worth_listing(&other, start));
        assert!(worth_listing(&id, start + LIST_AGAIN));
    }
}
