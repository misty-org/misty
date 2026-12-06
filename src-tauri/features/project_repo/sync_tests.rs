use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::Path;

use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use git2::{Repository, Signature as GitSignature};

use super::record::{branch_owner, Update};
use super::seal::{KeyRing, ProjectKey};
use super::sync::*;

const PROJECT: &str = "prj_web";

struct Ring(ProjectKey);

impl KeyRing for Ring {
    fn key(&self, epoch: u64) -> Option<ProjectKey> {
        (epoch == self.0.epoch).then(|| self.0.clone())
    }
}

struct Device {
    user: String,
    username: String,
    id: String,
    key: SigningKey,
}

impl UpdateSigner for Device {
    fn user_id(&self) -> &str {
        &self.user
    }
    fn device_id(&self) -> &str {
        &self.id
    }
    fn sign(&self, update: &Update) -> Result<Vec<u8>, SyncError> {
        Ok(self.key.sign(&update.signed_bytes()).to_bytes().to_vec())
    }
}

#[derive(Default)]
struct Directory(BTreeMap<String, VerifyingKey>);

impl SignerDirectory for Directory {
    fn verifies(&self, update: &Update) -> bool {
        let (Some(key), Ok(signature)) = (
            self.0.get(&format!("{}/{}", update.user_id, update.device_id)),
            <[u8; 64]>::try_from(update.signature.as_slice()),
        ) else {
            return false;
        };
        key.verify(&update.signed_bytes(), &Signature::from_bytes(&signature))
            .is_ok()
    }
}

#[derive(Default)]
struct FakeServer {
    usernames: BTreeMap<String, String>,
    directory: Directory,
    packs: RefCell<Vec<(String, Vec<u8>)>>,
    updates: RefCell<Vec<(Vec<u8>, Vec<u8>)>>,
    heads: RefCell<BTreeMap<String, (String, u64, Vec<u8>)>>,
}

impl Transport for FakeServer {
    fn log(&self, _: &str, since_update: u64, since_pack: u64) -> Result<RemoteLog, SyncError> {
        let packs = self.packs.borrow();
        let updates = self.updates.borrow();
        Ok(RemoteLog {
            packs: packs
                .iter()
                .enumerate()
                .skip(since_pack as usize)
                .map(|(i, (id, _))| RemotePack { id: id.clone(), seq: i as u64 + 1 })
                .collect(),
            updates: updates
                .iter()
                .enumerate()
                .skip(since_update as usize)
                .map(|(i, (record, signature))| RemoteUpdate {
                    log_seq: i as u64 + 1,
                    record: record.clone(),
                    signature: signature.clone(),
                })
                .collect(),
            branches: Vec::new(),
        })
    }

    fn upload_pack(&self, _: &str, pack_id: &str, sealed: &Path) -> Result<(), SyncError> {
        let bytes = std::fs::read(sealed).unwrap();
        self.packs.borrow_mut().push((pack_id.to_owned(), bytes));
        Ok(())
    }

    fn download_pack(&self, _: &str, pack_id: &str, into: &Path) -> Result<(), SyncError> {
        let packs = self.packs.borrow();
        let (_, bytes) = packs.iter().find(|(id, _)| id == pack_id).unwrap();
        std::fs::write(into, bytes).unwrap();
        Ok(())
    }

    fn push_update(&self, _: &str, record: &[u8], signature: &[u8]) -> Result<(), SyncError> {
        let update = Update::decode(record, signature).ok_or(SyncError::Server("malformed".into()))?;
        if !self.directory.verifies(&update) {
            return Err(SyncError::Server("device_refused".into()));
        }
        let mut heads = self.heads.borrow_mut();
        match heads.get(&update.branch) {
            Some((owner, _, _)) if *owner != update.user_id => {
                return Err(SyncError::Server("branch_forbidden".into()))
            }
            None if update.branch == crate::known_names::DEFAULT_BRANCH => return Err(SyncError::Server("main_protected".into())),
            None if branch_owner(&update.branch) != self.usernames.get(&update.user_id).map(String::as_str) => {
                return Err(SyncError::Server("branch_forbidden".into()))
            }
            Some((_, seq, hash)) if update.seq != seq + 1 || update.prev != *hash => return Err(SyncError::Stale),
            _ => {}
        }
        heads.insert(update.branch.clone(), (update.user_id.clone(), update.seq, update.hash()));
        self.updates.borrow_mut().push((record.to_vec(), signature.to_vec()));
        Ok(())
    }
}

fn device(seed: u8, user: &str, username: &str) -> Device {
    Device {
        user: user.into(),
        username: username.into(),
        id: format!("dev_{username}"),
        key: SigningKey::from_bytes(&[seed; 32]),
    }
}

fn commit_file(repo: &Repository, branch: &str, name: &str, body: &str) {
    let workdir = repo.workdir().unwrap();
    std::fs::write(workdir.join(name), body).unwrap();
    let mut index = repo.index().unwrap();
    index.add_path(Path::new(name)).unwrap();
    index.write().unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    let who = GitSignature::now("Test", "test@example.com").unwrap();
    let parent = repo
        .find_reference(&format!("refs/heads/{branch}"))
        .ok()
        .and_then(|reference| reference.peel_to_commit().ok());
    let parents: Vec<_> = parent.iter().collect();
    repo.commit(Some(&format!("refs/heads/{branch}")), &who, &who, "work", &tree, &parents)
        .unwrap();
}

#[test]
fn two_devices_share_branches_and_main_stays_protected() {
    let key = ProjectKey::new(1, [42; 32]);
    let ring = Ring(key.clone());
    let matt = device(1, "usr_matt", "matt");
    let ana = device(2, "usr_ana", "ana");
    let mut server = FakeServer::default();
    for person in [&matt, &ana] {
        server.usernames.insert(person.user.clone(), person.username.clone());
        server.directory.0.insert(
            format!("{}/{}", person.user, person.id),
            person.key.verifying_key(),
        );
    }
    let directory = Directory(server.directory.0.clone());

    let matt_dir = tempfile::tempdir().unwrap();
    let ana_dir = tempfile::tempdir().unwrap();
    let scratch = tempfile::tempdir().unwrap();
    let matt_repo = Repository::init(matt_dir.path()).unwrap();
    let ana_repo = Repository::init(ana_dir.path()).unwrap();
    let matt_sync = ProjectSync { project_id: PROJECT, repo: &matt_repo, transport: &server, keys: &ring, directory: &directory, scratch: scratch.path() };
    let ana_sync = ProjectSync { project_id: PROJECT, repo: &ana_repo, transport: &server, keys: &ring, directory: &directory, scratch: scratch.path() };

    commit_file(&matt_repo, "matt/login", "login.rs", "fn secret_login_code() {}");
    let mut matt_cursor = Cursor::default();
    matt_sync.push(&matt_cursor, "matt/login", &key, &matt).unwrap();
    matt_sync.fetch(&mut matt_cursor).unwrap();

    commit_file(&ana_repo, "ana/b1", "signup.rs", "fn secret_signup_code() {}");
    let mut ana_cursor = Cursor::default();
    ana_sync.fetch(&mut ana_cursor).unwrap();
    ana_sync.push(&ana_cursor, "ana/b1", &key, &ana).unwrap();
    ana_sync.fetch(&mut ana_cursor).unwrap();
    matt_sync.fetch(&mut matt_cursor).unwrap();

    let seen_by_ana = ana_repo.find_reference("refs/remotes/misty/matt/login").unwrap().peel_to_commit().unwrap();
    assert_eq!(seen_by_ana.id(), matt_repo.find_reference("refs/heads/matt/login").unwrap().target().unwrap());
    assert!(seen_by_ana.tree().unwrap().get_name("login.rs").is_some());
    assert!(matt_repo.find_reference("refs/remotes/misty/ana/b1").is_ok());

    commit_file(&ana_repo, "matt/login", "login.rs", "hijack");
    assert!(ana_sync.push(&ana_cursor, "matt/login", &key, &ana).is_err());
    commit_file(&matt_repo, crate::known_names::DEFAULT_BRANCH, "main.rs", "fn main() {}");
    assert!(matt_sync.push(&matt_cursor, crate::known_names::DEFAULT_BRANCH, &key, &matt).is_err());

    commit_file(&matt_repo, "matt/login", "login.rs", "fn secret_login_code_v2() {}");
    let stale = Cursor::default();
    assert!(matches!(matt_sync.push(&stale, "matt/login", &key, &matt), Err(SyncError::Stale)));

    for (_, bytes) in server.packs.borrow().iter() {
        assert!(!bytes.windows(6).any(|window| window == b"secret"));
    }
    for (record, _) in server.updates.borrow().iter() {
        assert!(!record.windows(6).any(|window| window == b"secret"));
    }
}

#[test]
fn a_forged_update_is_refused_on_fetch() {
    let key = ProjectKey::new(1, [42; 32]);
    let ring = Ring(key.clone());
    let matt = device(1, "usr_matt", "matt");
    let mallory = device(9, "usr_matt", "matt");
    let mut server = FakeServer::default();
    server.usernames.insert(matt.user.clone(), matt.username.clone());
    server.directory.0.insert(format!("{}/{}", mallory.user, mallory.id), mallory.key.verifying_key());
    let honest = Directory([(format!("{}/{}", matt.user, matt.id), matt.key.verifying_key())].into());

    let dir = tempfile::tempdir().unwrap();
    let scratch = tempfile::tempdir().unwrap();
    let repo = Repository::init(dir.path()).unwrap();
    let pusher = ProjectSync { project_id: PROJECT, repo: &repo, transport: &server, keys: &ring, directory: &server.directory, scratch: scratch.path() };
    commit_file(&repo, "matt/login", "a.rs", "x");
    pusher.push(&Cursor::default(), "matt/login", &key, &mallory).unwrap();

    let reader_dir = tempfile::tempdir().unwrap();
    let reader_repo = Repository::init(reader_dir.path()).unwrap();
    let reader = ProjectSync { project_id: PROJECT, repo: &reader_repo, transport: &server, keys: &ring, directory: &honest, scratch: scratch.path() };
    assert!(matches!(reader.fetch(&mut Cursor::default()), Err(SyncError::Refused(_))));
}
