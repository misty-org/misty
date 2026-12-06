use std::collections::{BTreeMap, BTreeSet};

use super::keys::{identity, key_packages, DeviceSigner, KeyError, Lineage, ProjectGroup, Provider, RosterEntry};
use super::recovery::restart_record;
use super::seal::{open_history, seal_history, ProjectKey};
use super::trust::{judge, verify, Pins, RosterDevice, Verdict};
use super::vault::GroupState;

pub const KEY_PACKAGES_PER_DEVICE: usize = 8;

#[derive(Clone, Debug, Default)]
pub struct KeyState {
    pub epoch: u64,
    pub min_epoch: u64,
    pub genesis: String,
    pub generation: u64,
    pub generation_epoch: u64,
    pub restarted_from: u64,
    pub restart_signature: Vec<u8>,
    pub roster: Vec<RosterDevice>,
    pub recovery: BTreeMap<String, [u8; 32]>,
}

#[derive(Clone, Debug)]
pub struct KeyMessage {
    pub id: i64,
    pub kind: String,
    pub epoch: u64,
    pub sender: String,
    pub payload: Vec<u8>,
}

pub struct Welcomes {
    pub recipients: Vec<(String, String)>,
    pub payload: Vec<u8>,
}

pub trait KeyServer {
    fn state(&self, project_id: &str) -> Result<KeyState, String>;
    fn genesis(&self, project_id: &str) -> Result<bool, String>;
    fn restart(&self, project_id: &str, generation: u64, epoch: u64, history: Vec<u8>, signature: Vec<u8>) -> Result<u64, String>;
    fn publish(&self, packages: Vec<Vec<u8>>) -> Result<(), String>;
    fn claim(&self, project_id: &str, user_id: &str, device_id: &str) -> Result<Vec<u8>, String>;
    fn commit(&self, project_id: &str, epoch: u64, commit: Vec<u8>, welcomes: Option<Welcomes>, history: Vec<u8>) -> Result<u64, String>;
    fn messages(&self, project_id: &str, since: i64) -> Result<Vec<KeyMessage>, String>;
    fn history(&self, project_id: &str, up_to: u64) -> Result<BTreeMap<u64, Vec<u8>>, String>;
}

pub struct Me<'a> {
    pub user_id: &'a str,
    pub device_id: &'a str,
    pub signer: &'a DeviceSigner,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    pub epoch: Option<u64>,
    pub refused_devices: Vec<(String, String)>,
    pub waiting_for_welcome: bool,
}

fn err(error: KeyError) -> String {
    error.to_string()
}

fn split_identity(identity: &[u8]) -> Option<(String, String)> {
    let text = std::str::from_utf8(identity).ok()?;
    let (user, device) = text.split_once('/')?;
    Some((user.to_owned(), device.to_owned()))
}

fn expected_roster(verdict: &Verdict) -> BTreeSet<RosterEntry> {
    verdict
        .trusted
        .iter()
        .map(|(user, device, key)| RosterEntry { identity: identity(user, device), signature_key: key.to_vec() })
        .collect()
}

fn check_restart(remote: &KeyState, project_id: &str, verdict: &Verdict, pins: &Pins) -> Result<(), String> {
    let refused = || "The server says this Project's keys were started again, but nothing proves one of its members asked for that.".to_string();
    let (user, device) = remote.genesis.split_once('/').ok_or_else(refused)?;
    let key = verdict
        .trusted
        .iter()
        .find(|(trusted_user, trusted_device, _)| trusted_user == user && trusted_device == device)
        .map(|(_, _, key)| *key)
        .ok_or_else(refused)?;
    let recovery = pins.recovery.get(user).ok_or_else(refused)?;
    let record = restart_record(user, project_id, device, &key, remote.generation, remote.generation_epoch, remote.restarted_from);
    if verify(recovery, &record, &remote.restart_signature) {
        Ok(())
    } else {
        Err(refused())
    }
}

pub fn sync(server: &impl KeyServer, me: &Me, project_id: &str, state: &mut Option<GroupState>, pins: &mut Pins) -> Result<Outcome, String> {
    let mut outcome = Outcome::default();
    let remote = server.state(project_id)?;
    let verdict = judge(&remote.roster, &remote.recovery, pins);
    outcome.refused_devices = verdict.refused.clone();
    let expected = expected_roster(&verdict);
    let mine = identity(me.user_id, me.device_id);
    let mut current = state.take().unwrap_or_default();
    let lineage = Lineage { generation: remote.generation, base: remote.generation_epoch };
    if current.lineage.generation > lineage.generation {
        return Err("The server's record of this Project's keys went back to an older group.".into());
    }
    if current.lineage.generation < lineage.generation {
        if ProjectGroup::load_in(&current.provider, project_id, current.lineage).is_ok() {
            check_restart(&remote, project_id, &verdict, pins)?;
        }
        current.lineage = lineage;
        if current.cursor > 0 {
            current.cursor = 0;
        }
    }
    if ProjectGroup::load_in(&current.provider, project_id, current.lineage).is_err() {
        if lineage.generation == 0 && remote.genesis.is_empty() && remote.epoch == 0 && server.genesis(project_id)? {
            let group = ProjectGroup::create(&current.provider, me.signer, project_id).map_err(err)?;
            current.keys.insert(&group.key(&current.provider).map_err(err)?);
            current.cursor = 0;
        } else {
            match follow(server, project_id, &current.provider, None, current.lineage, current.cursor.max(0), &mine, &expected)? {
                Some((group, cursor)) => {
                    current.cursor = cursor;
                    current.keys.insert(&group.key(&current.provider).map_err(err)?);
                    walk_history(server, project_id, &mut current)?;
                }
                None => {
                    if current.cursor >= 0 {
                        let packages = key_packages(&current.provider, me.signer, KEY_PACKAGES_PER_DEVICE).map_err(err)?;
                        server.publish(packages)?;
                        current.cursor = -1;
                    }
                    *state = Some(current);
                    outcome.waiting_for_welcome = true;
                    return Ok(outcome);
                }
            }
        }
    }
    *state = Some(current);
    let current = state.as_mut().expect("the group exists here");
    let mut group = ProjectGroup::load_in(&current.provider, project_id, current.lineage).map_err(err)?;
    if let Some((_, cursor)) = follow(server, project_id, &current.provider, Some(&mut group), current.lineage, current.cursor.max(0), &mine, &expected)? {
        current.cursor = cursor;
    }
    current.keys.insert(&group.key(&current.provider).map_err(err)?);
    let diff = group.diff(&expected);
    let needs_rotation = remote.min_epoch > group.epoch();
    if !diff.is_empty() || needs_rotation {
        let mut packages = Vec::new();
        let mut recipients = Vec::new();
        for entry in &diff.to_add {
            let Some((user, device)) = split_identity(&entry.identity) else { continue };
            match server.claim(project_id, &user, &device) {
                Ok(package) => {
                    packages.push(package);
                    recipients.push((user, device));
                }
                Err(_) => continue,
            }
        }
        if packages.is_empty() && diff.to_remove.is_empty() && !needs_rotation {
            outcome.epoch = Some(group.epoch());
            return Ok(outcome);
        }
        let older = group.key(&current.provider).map_err(err)?;
        let outgoing = group.change(&current.provider, me.signer, &packages, &diff.to_remove).map_err(err)?;
        let newer = group.pending_key(&current.provider).map_err(err)?;
        let history = seal_history(&newer, &older, project_id).map_err(|error| error.to_string())?;
        let welcomes = outgoing.welcome.map(|payload| Welcomes { recipients, payload });
        match server.commit(project_id, group.epoch(), outgoing.commit, welcomes, history) {
            Ok(_) => {
                group.accepted(&current.provider).map_err(err)?;
                current.keys.insert(&group.key(&current.provider).map_err(err)?);
            }
            Err(error) => {
                group.refused(&current.provider).map_err(err)?;
                return Err(error);
            }
        }
    }
    outcome.epoch = Some(group.epoch());
    Ok(outcome)
}

#[allow(clippy::too_many_arguments)]
fn follow(
    server: &impl KeyServer,
    project_id: &str,
    provider: &Provider,
    mut group: Option<&mut ProjectGroup>,
    lineage: Lineage,
    since: i64,
    mine: &[u8],
    trusted: &BTreeSet<RosterEntry>,
) -> Result<Option<(ProjectGroup, i64)>, String> {
    let mut cursor = since;
    let mut joined: Option<ProjectGroup> = None;
    loop {
        let messages = server.messages(project_id, cursor)?;
        if messages.is_empty() {
            break;
        }
        for message in messages {
            cursor = message.id;
            match message.kind.as_str() {
                "welcome" if group.is_none() && joined.is_none() && message.epoch > lineage.base => {
                    if let Ok(fresh) = ProjectGroup::join_in(provider, project_id, lineage, &message.payload, Some(trusted)) {
                        joined = Some(fresh);
                    }
                }
                "commit" => {
                    let target = match (&mut group, &mut joined) {
                        (Some(group), _) => Some(&mut **group),
                        (None, Some(joined)) => Some(joined),
                        (None, None) => None,
                    };
                    let Some(target) = target else { continue };
                    if message.epoch != target.epoch() || message.sender.as_bytes() == mine {
                        continue;
                    }
                    target.apply(provider, &message.payload).map_err(err)?;
                    if !target.active() {
                        return Err("This device was removed from the Project's key group.".into());
                    }
                }
                _ => {}
            }
        }
    }
    match (group, joined) {
        (Some(_), _) => Ok(Some((ProjectGroup::load_in(provider, project_id, lineage).map_err(err)?, cursor))),
        (None, Some(joined)) => Ok(Some((joined, cursor))),
        (None, None) => Ok(None),
    }
}

fn walk_history(server: &impl KeyServer, project_id: &str, state: &mut GroupState) -> Result<(), String> {
    let Some(mut newest) = state.keys.newest() else { return Ok(()) };
    let history = server.history(project_id, newest.epoch)?;
    while newest.epoch > 0 {
        let Some(sealed) = history.get(&newest.epoch) else { break };
        let Ok(older) = open_history(&newest, project_id, sealed) else { break };
        state.keys.insert(&older);
        newest = older;
    }
    Ok(())
}

pub fn restart(
    server: &impl KeyServer,
    me: &Me,
    project_id: &str,
    state: &mut Option<GroupState>,
    sign: &dyn Fn(&[u8]) -> Vec<u8>,
) -> Result<bool, String> {
    let remote = server.state(project_id)?;
    if remote.genesis.is_empty() {
        return Ok(false);
    }
    let held = state.as_ref().is_some_and(|current| {
        current.lineage.generation == remote.generation && ProjectGroup::load_in(&current.provider, project_id, current.lineage).is_ok()
    });
    if held {
        return Ok(false);
    }
    let Some(current) = state.as_mut() else {
        return Err("This computer holds none of the Project's keys yet. Restore them with the recovery key first.".into());
    };
    let restored = current
        .keys
        .newest()
        .ok_or("This computer holds none of the Project's keys yet. Restore them with the recovery key first.")?;
    let lineage = Lineage { generation: remote.generation + 1, base: (remote.epoch + 1).max(remote.min_epoch) };
    if restored.epoch >= lineage.base {
        return Err("The Project's keys on this computer are newer than the server's.".into());
    }
    let provider = current.provider.duplicate().map_err(err)?;
    let group = ProjectGroup::create_in(&provider, me.signer, project_id, lineage).map_err(err)?;
    let key = group.key(&provider).map_err(err)?;
    let history = seal_history(&key, &restored, project_id).map_err(|error| error.to_string())?;
    let record = restart_record(me.user_id, project_id, me.device_id, me.signer.public(), lineage.generation, lineage.base, remote.epoch);
    server.restart(project_id, lineage.generation, lineage.base, history, sign(&record))?;
    current.provider = provider;
    current.lineage = lineage;
    current.cursor = 0;
    current.keys.insert(&key);
    let _ = walk_history(server, project_id, current);
    Ok(true)
}

pub fn key_for_writing(state: &GroupState) -> Option<ProjectKey> {
    state.keys.newest()
}
