use std::collections::{BTreeMap, HashSet};
use std::io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::Path;

use file_access::fs::{remove_file, File, OpenOptions};
use git2::{Oid, Repository};
use sha2::{Digest, Sha256};

use super::record::{valid_branch_name, Update};
use super::seal::{open_pack, open_ref, seal_pack, seal_ref, KeyRing, ProjectKey, SealError};

pub const REMOTE_PREFIX: &str = "refs/remotes/misty/";

#[derive(Clone, Debug, Default)]
pub struct RemoteBranch {
    pub name: String,
    pub owner_id: String,
    pub head_hash: Vec<u8>,
    pub seq: u64,
}

#[derive(Clone, Debug)]
pub struct RemotePack {
    pub id: String,
    pub seq: u64,
}

#[derive(Clone, Debug)]
pub struct RemoteUpdate {
    pub log_seq: u64,
    pub record: Vec<u8>,
    pub signature: Vec<u8>,
}

#[derive(Clone, Debug, Default)]
pub struct RemoteLog {
    pub updates: Vec<RemoteUpdate>,
    pub packs: Vec<RemotePack>,
    pub branches: Vec<RemoteBranch>,
}

#[derive(Debug)]
pub enum SyncError {
    Git(String),
    Seal(SealError),
    Server(String),
    Refused(&'static str),
    Stale,
}

impl std::fmt::Display for SyncError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Git(message) | Self::Server(message) => formatter.write_str(message),
            Self::Seal(error) => error.fmt(formatter),
            Self::Refused(why) => formatter.write_str(why),
            Self::Stale => formatter.write_str("The branch moved on the server. Fetch, then try again."),
        }
    }
}

impl From<git2::Error> for SyncError {
    fn from(error: git2::Error) -> Self {
        Self::Git(error.message().to_owned())
    }
}

impl From<SealError> for SyncError {
    fn from(error: SealError) -> Self {
        Self::Seal(error)
    }
}

pub trait Transport {
    fn log(&self, project_id: &str, since_update: u64, since_pack: u64) -> Result<RemoteLog, SyncError>;
    fn upload_pack(&self, project_id: &str, pack_id: &str, sealed: &Path) -> Result<(), SyncError>;
    fn download_pack(&self, project_id: &str, pack_id: &str, into: &Path) -> Result<(), SyncError>;
    fn push_update(&self, project_id: &str, record: &[u8], signature: &[u8]) -> Result<(), SyncError>;
}

pub trait UpdateSigner {
    fn user_id(&self) -> &str;
    fn device_id(&self) -> &str;
    fn sign(&self, update: &Update) -> Result<Vec<u8>, SyncError>;
}

pub trait SignerDirectory {
    fn verifies(&self, update: &Update) -> bool;
}

#[derive(Default, Clone, Debug)]
pub struct Cursor {
    pub update: u64,
    pub pack: u64,
    pub branches: BTreeMap<String, (u64, Vec<u8>)>,
}

pub struct ProjectSync<'a, T: Transport, K: KeyRing, D: SignerDirectory> {
    pub project_id: &'a str,
    pub repo: &'a Repository,
    pub transport: &'a T,
    pub keys: &'a K,
    pub directory: &'a D,
    pub scratch: &'a Path,
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as u64)
        .unwrap_or(0)
}

fn sha256_file(path: &Path) -> Result<String, SyncError> {
    let mut file = File::open(path).map_err(|_| SyncError::Git("Couldn't read a pack.".into()))?;
    let mut hasher = Sha256::new();
    std::io::copy(&mut file, &mut hasher).map_err(|_| SyncError::Git("Couldn't read a pack.".into()))?;
    Ok(hex::encode(hasher.finalize()))
}

impl<T: Transport, K: KeyRing, D: SignerDirectory> ProjectSync<'_, T, K, D> {
    pub fn fetch(&self, cursor: &mut Cursor) -> Result<(), SyncError> {
        loop {
            let log = self.transport.log(self.project_id, cursor.update, cursor.pack)?;
            if log.updates.is_empty() && log.packs.is_empty() {
                return Ok(());
            }
            for pack in &log.packs {
                if pack.seq <= cursor.pack {
                    return Err(SyncError::Refused("The server sent packs out of order."));
                }
                self.index_pack(&pack.id)?;
                cursor.pack = pack.seq;
            }
            for item in &log.updates {
                if item.log_seq <= cursor.update {
                    return Err(SyncError::Refused("The server sent branch updates out of order."));
                }
                self.apply_update(cursor, item)?;
                cursor.update = item.log_seq;
            }
        }
    }

    fn apply_update(&self, cursor: &mut Cursor, item: &RemoteUpdate) -> Result<(), SyncError> {
        let update = Update::decode(&item.record, &item.signature)
            .ok_or(SyncError::Refused("The server sent a damaged branch update."))?;
        if update.project_id != self.project_id || !valid_branch_name(&update.branch) {
            return Err(SyncError::Refused("The server sent an update for another Project."));
        }
        if !self.directory.verifies(&update) {
            return Err(SyncError::Refused("A branch update wasn't signed by a member's device."));
        }
        let expected = cursor
            .branches
            .get(&update.branch)
            .map(|(seq, hash)| (seq + 1, hash.clone()))
            .unwrap_or((1, Vec::new()));
        if update.seq != expected.0 || update.prev != expected.1 {
            return Err(SyncError::Refused("The server skipped or replayed a branch update."));
        }
        let commit = open_ref(self.keys, self.project_id, &update.branch, update.seq, &update.target)?;
        let oid = Oid::from_bytes(&commit)?;
        self.repo.find_commit(oid)?;
        self.repo.reference(
            &format!("{REMOTE_PREFIX}{}", update.branch),
            oid,
            true,
            "misty fetch",
        )?;
        cursor
            .branches
            .insert(update.branch.clone(), (update.seq, update.hash()));
        Ok(())
    }

    fn index_pack(&self, pack_id: &str) -> Result<(), SyncError> {
        let sealed_path = self.scratch.join(format!("{pack_id}.sealed"));
        self.transport.download_pack(self.project_id, pack_id, &sealed_path)?;
        let outcome = (|| {
            if sha256_file(&sealed_path)? != pack_id {
                return Err(SyncError::Refused("A pack didn't match its id."));
            }
            let odb = self.repo.odb()?;
            let mut writer = odb.packwriter()?;
            let sealed = BufReader::new(
                File::open(&sealed_path).map_err(|_| SyncError::Git("Couldn't read a pack.".into()))?,
            );
            open_pack(self.keys, self.project_id, sealed, &mut writer)?;
            writer.commit()?;
            Ok(())
        })();
        let _ = remove_file(&sealed_path);
        outcome
    }

    pub fn push(
        &self,
        cursor: &Cursor,
        branch: &str,
        key: &ProjectKey,
        signer: &impl UpdateSigner,
    ) -> Result<Update, SyncError> {
        if branch == crate::known_names::DEFAULT_BRANCH {
            return Err(SyncError::Refused("Nobody works on main. Merge into it instead."));
        }
        self.send_branch(cursor, branch, key, signer, None)
    }

    pub fn merge_into_main(
        &self,
        cursor: &Cursor,
        source: &str,
        approvals: Vec<super::record::Approval>,
        key: &ProjectKey,
        signer: &impl UpdateSigner,
    ) -> Result<Update, SyncError> {
        if source == crate::known_names::DEFAULT_BRANCH || !valid_branch_name(source) {
            return Err(SyncError::Refused("Merge one of the Project's branches into main."));
        }
        let source_hash = cursor
            .branches
            .get(source)
            .map(|(_, hash)| hash.clone())
            .ok_or(SyncError::Refused("That branch isn't in the Project yet."))?;
        self.send_branch(cursor, crate::known_names::DEFAULT_BRANCH, key, signer, Some((source.to_owned(), source_hash, approvals)))
    }

    fn send_branch(
        &self,
        cursor: &Cursor,
        branch: &str,
        key: &ProjectKey,
        signer: &impl UpdateSigner,
        merge: Option<(String, Vec<u8>, Vec<super::record::Approval>)>,
    ) -> Result<Update, SyncError> {
        if branch == crate::known_names::DEFAULT_BRANCH && merge.is_none() {
            return Err(SyncError::Refused("Nobody works on main. Merge into it instead."));
        }
        if !valid_branch_name(branch) {
            return Err(SyncError::Refused("That branch name isn't allowed."));
        }
        let local = self
            .repo
            .find_reference(&format!("refs/heads/{branch}"))?
            .peel_to_commit()?
            .id();
        if let Ok(remote) = self.repo.find_reference(&format!("{REMOTE_PREFIX}{branch}")) {
            if remote.target() == Some(local) {
                return Err(SyncError::Refused("Nothing new to send on that branch."));
            }
        }
        let mut walk = self.repo.revwalk()?;
        walk.push(local)?;
        let mut hidden = HashSet::new();
        for reference in self.repo.references_glob(&format!("{REMOTE_PREFIX}*"))? {
            if let Some(oid) = reference?.target() {
                if hidden.insert(oid) {
                    walk.hide(oid)?;
                }
            }
        }
        let mut builder = self.repo.packbuilder()?;
        builder.insert_walk(&mut walk)?;
        let mut packs = Vec::new();
        if builder.object_count() > 0 {
            packs.push(self.upload(&mut builder, key)?);
        }
        let (seq, prev) = cursor
            .branches
            .get(branch)
            .map(|(seq, hash)| (seq + 1, hash.clone()))
            .unwrap_or((1, Vec::new()));
        let mut update = Update {
            project_id: self.project_id.to_owned(),
            branch: branch.to_owned(),
            seq,
            prev,
            target: seal_ref(key, self.project_id, branch, seq, local.as_bytes())?,
            packs,
            user_id: signer.user_id().to_owned(),
            device_id: signer.device_id().to_owned(),
            created_ms: now_ms(),
            ..Update::default()
        };
        if let Some((source_branch, source_hash, approvals)) = merge {
            update.source_branch = source_branch;
            update.source_hash = source_hash;
            update.approvals = approvals;
        }
        update.signature = signer.sign(&update)?;
        self.transport
            .push_update(self.project_id, &update.signed_bytes(), &update.signature)?;
        Ok(update)
    }

    fn upload(&self, builder: &mut git2::PackBuilder<'_>, key: &ProjectKey) -> Result<Vec<u8>, SyncError> {
        let plain_path = self.scratch.join(format!("push-{}.pack", now_ms()));
        let sealed_path = plain_path.with_extension("sealed");
        let outcome = (|| {
            let mut plain = BufWriter::new(
                OpenOptions::new()
                    .read(true)
                    .write(true)
                    .create_new(true)
                    .open(&plain_path)
                    .map_err(|_| SyncError::Git("Couldn't write a pack.".into()))?,
            );
            let mut failed = false;
            builder.foreach(|chunk| {
                failed = plain.write_all(chunk).is_err();
                !failed
            })?;
            if failed {
                return Err(SyncError::Git("Couldn't write a pack.".into()));
            }
            let mut plain = plain
                .into_inner()
                .map_err(|_| SyncError::Git("Couldn't write a pack.".into()))?;
            plain
                .seek(SeekFrom::Start(0))
                .map_err(|_| SyncError::Git("Couldn't read a pack.".into()))?;
            let sealed = BufWriter::new(
                File::create(&sealed_path).map_err(|_| SyncError::Git("Couldn't write a pack.".into()))?,
            );
            seal_pack(key, self.project_id, BufReader::new(&mut plain as &mut dyn Read), sealed)?;
            let id = sha256_file(&sealed_path)?;
            self.transport.upload_pack(self.project_id, &id, &sealed_path)?;
            hex::decode(&id).map_err(|_| SyncError::Git("A bad pack id.".into()))
        })();
        let _ = remove_file(&plain_path);
        let _ = remove_file(&sealed_path);
        outcome
    }
}
