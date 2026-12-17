// Unsent prompts stay outside records, dirty queues, remote recovery and sync.
// The account-local records key protects both prompt text and timestamps.
use super::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

const COLLECTION: &str = "misty.private-draft.v1";
const LIMIT: usize = 50;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Draft {
    pub id: String,
    pub revision: String,
    pub text: String,
    pub saved_at: u64,
}

impl LocalStore {
    fn open_draft(&self, owner: &str, id: &str, revision: &str, sealed: &[u8]) -> Result<Draft> {
        let bytes = self.open_row(owner, COLLECTION, &format!("{id}/{revision}"), sealed)?;
        let draft: Draft = serde_json::from_slice(&bytes)?;
        if draft.id != id || draft.revision != revision {
            return Err(Error::Identity);
        }
        Ok(draft)
    }

    pub fn read_private_draft(&self, owner: &str, id: &str) -> Result<Draft> {
        let (revision, sealed): (String, Vec<u8>) = self
            .connection
            .query_row(
                "SELECT revision,sealed FROM local_agent_drafts WHERE owner=?1 AND id=?2",
                params![owner, id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?
            .ok_or(Error::Identity)?;
        self.open_draft(owner, id, &revision, &sealed)
    }

    pub fn private_drafts(&self, owner: &str) -> Result<Vec<Draft>> {
        let mut query = self
            .connection
            .prepare("SELECT id,revision,sealed FROM local_agent_drafts WHERE owner=?1")?;
        let mut rows = query.query([owner])?;
        let mut result = Vec::new();
        while let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            let revision: String = row.get(1)?;
            let sealed: Vec<u8> = row.get(2)?;
            result.push(self.open_draft(owner, &id, &revision, &sealed)?);
        }
        result.sort_by_key(|draft| std::cmp::Reverse(draft.saved_at));
        Ok(result)
    }

    pub fn save_private_draft(
        &mut self,
        owner: &str,
        expected: Option<(&str, &str)>,
        text: String,
    ) -> Result<Draft> {
        if text.trim().is_empty() {
            return Err(Error::Invalid);
        }
        if text.len() > 64 * 1024 {
            return Err(Error::TooLarge);
        }
        let draft = Draft {
            id: expected
                .map(|(id, _)| id.to_owned())
                .unwrap_or_else(|| Uuid::new_v4().to_string()),
            revision: Uuid::new_v4().to_string(),
            text,
            saved_at: self.tick(),
        };
        let plain = Zeroizing::new(serde_json::to_vec(&draft)?);
        let sealed = self.seal(
            owner,
            COLLECTION,
            &format!("{}/{}", draft.id, draft.revision),
            &plain,
        )?;
        match expected {
            Some((id,previous))=>{
                if self.connection.execute("UPDATE local_agent_drafts SET revision=?4, sealed=?5 WHERE owner=?1 AND id=?2 AND revision=?3",
                    params![owner,id,previous,draft.revision,sealed])?!=1{return Err(Error::Sequence);}
            }
            None=>{
                if self.connection.execute("INSERT INTO local_agent_drafts(owner,id,revision,sealed)
                    SELECT ?1,?2,?3,?4 WHERE (SELECT COUNT(*) FROM local_agent_drafts WHERE owner=?1) < ?5",
                    params![owner,draft.id,draft.revision,sealed,LIMIT])?!=1{return Err(Error::TooLarge);}
            }
        }
        Ok(draft)
    }

    pub fn discard_private_draft(&self, owner: &str, id: &str, revision: &str) -> Result<()> {
        if self.connection.execute(
            "DELETE FROM local_agent_drafts WHERE owner=?1 AND id=?2 AND revision=?3",
            params![owner, id, revision],
        )? != 1
        {
            return Err(Error::Sequence);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sealed_draft_survives_a_restart_and_never_enters_tab_sync() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("local.sqlite");
        let key = LocalKey::generate();
        let mut local = LocalStore::open(&path, &key).unwrap();
        let draft = local
            .save_private_draft("scope", None, "private example".into())
            .unwrap();
        assert!(local.list("scope", COLLECTION).unwrap().is_empty());
        assert_eq!(
            local
                .connection
                .query_row("SELECT count(*) FROM records", [], |row| row
                    .get::<_, usize>(0))
                .unwrap(),
            0
        );
        drop(local);
        let bytes = std::fs::read(&path).unwrap();
        for plain in ["private example", "savedAt", &draft.saved_at.to_string()] {
            assert!(!bytes
                .windows(plain.len())
                .any(|part| part == plain.as_bytes()));
        }
        assert!(LocalStore::open(&path, &LocalKey::generate())
            .unwrap()
            .read_private_draft("scope", &draft.id)
            .is_err());
        let reopened = LocalStore::open(&path, &key).unwrap();
        let restored = reopened.read_private_draft("scope", &draft.id).unwrap();
        assert_eq!(restored.text, "private example");
        assert_eq!(restored.revision, draft.revision);
    }

    #[test]
    fn cross_scope_and_stale_writes_or_discard_fail_closed() {
        let directory = tempfile::tempdir().unwrap();
        let mut local = LocalStore::open(
            &directory.path().join("local.sqlite"),
            &LocalKey::generate(),
        )
        .unwrap();
        let first = local
            .save_private_draft("owner", None, "one".into())
            .unwrap();
        let expected = Some((first.id.as_str(), first.revision.as_str()));
        assert!(local.private_drafts("other").unwrap().is_empty());
        assert!(local.read_private_draft("other", &first.id).is_err());
        assert!(local
            .save_private_draft("other", expected, "wrong".into())
            .is_err());
        let second = local
            .save_private_draft("owner", expected, "two".into())
            .unwrap();
        assert!(local
            .save_private_draft("owner", expected, "lost".into())
            .is_err());
        assert!(local
            .discard_private_draft("owner", &first.id, &first.revision)
            .is_err());
        assert_eq!(local.private_drafts("owner").unwrap()[0].text, "two");
        local
            .discard_private_draft("owner", &second.id, &second.revision)
            .unwrap();
        assert!(local.private_drafts("owner").unwrap().is_empty());
    }

    #[test]
    fn can_neither_move_ciphertext_to_another_owner_nor_evict_old_drafts() {
        let directory = tempfile::tempdir().unwrap();
        let mut local = LocalStore::open(
            &directory.path().join("local.sqlite"),
            &LocalKey::generate(),
        )
        .unwrap();
        assert!(local
            .save_private_draft("a", None, "x".repeat(65537))
            .is_err());
        for i in 0..LIMIT {
            local
                .save_private_draft("a", None, format!("draft {i}"))
                .unwrap();
        }
        assert!(local.save_private_draft("a", None, "more".into()).is_err());
        assert_eq!(local.private_drafts("a").unwrap().len(), LIMIT);
        local
            .connection
            .execute("UPDATE local_agent_drafts SET owner='b'", [])
            .unwrap();
        assert!(local.private_drafts("b").is_err());
    }
}
