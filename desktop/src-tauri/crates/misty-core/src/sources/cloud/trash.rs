//! What waits in a storage's trash. Google Drive says what is in its own. A bucket, a share and a
//! server have none, and there it is Misty's `.trash/` folder, which holds what was replaced.
//! OneDrive and Dropbox show theirs only on their own pages.
use super::{slash_less, Backend, CloudProvider, TRASH};
use crate::sources::{names, reach::Stat, SourceError, SourceResult};

/// An item in a trash. `path` is where it was, or empty where the storage doesn't say.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Trashed {
    /// The storage's own name for it in the trash.
    pub id: String,
    pub name: String,
    pub path: String,
    pub folder: bool,
    pub size: u64,
    pub trashed_at: i64,
}

/// Reads a name that `held_name` gave: when it was replaced, and where it was.
fn held(stat: &Stat) -> Option<Trashed> {
    let (stamp, path) = stat.name.split_once('-')?;
    let trashed_at = stamp.parse().ok()?;
    let path = path.replace("%2F", "/");
    if path.is_empty() || !names::plain_path(&path) {
        return None;
    }
    Some(Trashed {
        id: stat.name.clone(),
        name: names::name_of(&path).to_owned(),
        path,
        folder: stat.folder,
        size: stat.size,
        trashed_at,
    })
}

/// Where an item is in `.trash/`, once its id is one of a name there and nothing more.
fn at(id: &str) -> SourceResult<String> {
    let is_name = !id.is_empty() && !id.contains('/') && id != "." && id != "..";
    is_name
        .then(|| format!("{TRASH}/{id}"))
        .ok_or(SourceError::Missing)
}

impl CloudProvider {
    /// What is in the trash, newest first, or nothing where only the service's own page shows it.
    pub async fn trashed(&self) -> SourceResult<Option<Vec<Trashed>>> {
        let found = match &self.backend {
            Backend::Drive(drive) => drive.trashed().await?,
            _ => match self.everything_in(TRASH).await {
                Ok(items) => Some(items.iter().filter_map(held).collect()),
                // Nothing was ever replaced there.
                Err(SourceError::Missing | SourceError::NotFound) => Some(Vec::new()),
                Err(error) => return Err(error),
            },
        };
        Ok(found.map(|mut found: Vec<Trashed>| {
            found.sort_by_key(|item| std::cmp::Reverse(item.trashed_at));
            found
        }))
    }

    /// Brings an item back to `to`, or in a drive to the folder it was in. A name in use is refused.
    pub async fn untrash(&self, id: &str, to: &str) -> SourceResult<()> {
        match &self.backend {
            Backend::Drive(drive) => drive.untrash(id).await,
            _ => {
                let to = slash_less(to);
                if to.is_empty() || !names::plain_path(&to) {
                    return Err(SourceError::Missing);
                }
                self.carry(&at(id)?, &to).await
            }
        }
    }

    /// Deletes an item in the trash for good. One that isn't there any more isn't missed.
    pub async fn delete_trashed(&self, id: &str, folder: bool) -> SourceResult<()> {
        match &self.backend {
            Backend::Drive(drive) => drive.delete_trashed(id).await,
            _ => match self.delete_as(&at(id)?, Some(folder)).await {
                Err(SourceError::Missing | SourceError::NotFound) => Ok(()),
                done => done,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_name_says_when_and_where() {
        let stat = |name: &str| Stat {
            path: format!("{TRASH}/{name}"),
            name: name.to_owned(),
            size: 4,
            ..Stat::default()
        };
        let item = held(&stat("1700000000000-Work%2FPlan-2.docx")).unwrap();
        assert_eq!(item.path, "Work/Plan-2.docx");
        assert_eq!(item.name, "Plan-2.docx");
        assert_eq!(item.trashed_at, 1_700_000_000_000);
        for name in ["notes.txt", "x-notes.txt", "1-", "1-..%2Fup"] {
            assert!(held(&stat(name)).is_none(), "{name}");
        }
    }

    #[test]
    fn an_id_never_leads_out_of_the_trash() {
        assert_eq!(at("1-a").unwrap(), ".trash/1-a");
        for id in ["", ".", "..", "../a", "a/b"] {
            assert!(at(id).is_err(), "{id}");
        }
    }
}
