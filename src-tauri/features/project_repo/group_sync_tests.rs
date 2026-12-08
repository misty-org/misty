use std::cell::RefCell;
use std::collections::BTreeMap;

use ed25519_dalek::{Signer, SigningKey};

use super::group_sync::*;
use super::keys::DeviceSigner;
use super::recovery::{restart_record, RecoveryKey};
use super::seal::ProjectKey;
use super::trust::{verify, Certificate, Pins, RosterDevice, SIGNER_SELF};
use super::vault::GroupState;

const PROJECT: &str = "space_project_sync";

#[derive(Default)]
struct Fake {
    epoch: RefCell<u64>,
    min_epoch: RefCell<u64>,
    genesis: RefCell<String>,
    generation: RefCell<u64>,
    generation_epoch: RefCell<u64>,
    restarted_from: RefCell<u64>,
    restart_signature: RefCell<Vec<u8>>,
    recovery: RefCell<BTreeMap<String, [u8; 32]>>,
    roster: RefCell<Vec<RosterDevice>>,
    packages: RefCell<BTreeMap<String, Vec<Vec<u8>>>>,
    messages: RefCell<Vec<(KeyMessage, Option<String>)>>,
    history: RefCell<BTreeMap<u64, Vec<u8>>>,
}

struct View<'a> {
    fake: &'a Fake,
    me: String,
}

impl KeyServer for View<'_> {
    fn state(&self, _: &str) -> Result<KeyState, String> {
        Ok(KeyState {
            epoch: *self.fake.epoch.borrow(),
            min_epoch: *self.fake.min_epoch.borrow(),
            genesis: self.fake.genesis.borrow().clone(),
            generation: *self.fake.generation.borrow(),
            generation_epoch: *self.fake.generation_epoch.borrow(),
            restarted_from: *self.fake.restarted_from.borrow(),
            restart_signature: self.fake.restart_signature.borrow().clone(),
            roster: self.fake.roster.borrow().clone(),
            recovery: self.fake.recovery.borrow().clone(),
        })
    }
    fn restart(&self, _: &str, generation: u64, epoch: u64, history: Vec<u8>, signature: Vec<u8>) -> Result<u64, String> {
        let current = *self.fake.epoch.borrow();
        if generation != *self.fake.generation.borrow() + 1 || epoch != (current + 1).max(*self.fake.min_epoch.borrow()) {
            return Err("stale".into());
        }
        let (user, device) = self.me.split_once('/').unwrap();
        let roster = self.fake.roster.borrow();
        let key = roster.iter().find(|entry| entry.user_id == user && entry.device_id == device).ok_or("not in roster")?.public_key;
        let recovery = *self.fake.recovery.borrow().get(user).ok_or("no recovery key")?;
        if !verify(&recovery, &restart_record(user, PROJECT, device, &key, generation, epoch, current), &signature) {
            return Err("untrusted".into());
        }
        let base = *self.fake.generation_epoch.borrow();
        let in_roster = |holder: &str| roster.iter().any(|entry| format!("{}/{}", entry.user_id, entry.device_id) == holder);
        let held = in_roster(self.fake.genesis.borrow().as_str())
            || self
                .fake
                .messages
                .borrow()
                .iter()
                .any(|(message, to)| message.kind == "welcome" && message.epoch > base && to.as_deref().is_some_and(in_roster));
        if held {
            return Err("group_held".into());
        }
        *self.fake.generation.borrow_mut() = generation;
        *self.fake.generation_epoch.borrow_mut() = epoch;
        *self.fake.restarted_from.borrow_mut() = current;
        *self.fake.restart_signature.borrow_mut() = signature;
        *self.fake.epoch.borrow_mut() = epoch;
        *self.fake.min_epoch.borrow_mut() = epoch;
        *self.fake.genesis.borrow_mut() = self.me.clone();
        self.fake.history.borrow_mut().insert(epoch, history);
        Ok(epoch)
    }
    fn genesis(&self, _: &str) -> Result<bool, String> {
        let mut genesis = self.fake.genesis.borrow_mut();
        if genesis.is_empty() {
            *genesis = self.me.clone();
        }
        Ok(*genesis == self.me)
    }
    fn publish(&self, packages: Vec<Vec<u8>>) -> Result<(), String> {
        self.fake.packages.borrow_mut().entry(self.me.clone()).or_default().extend(packages);
        Ok(())
    }
    fn claim(&self, _: &str, user: &str, device: &str) -> Result<Vec<u8>, String> {
        let mut packages = self.fake.packages.borrow_mut();
        let list = packages.get_mut(&format!("{user}/{device}")).ok_or("none")?;
        if list.is_empty() {
            return Err("none".into());
        }
        Ok(list.remove(0))
    }
    fn commit(&self, _: &str, epoch: u64, commit: Vec<u8>, welcomes: Option<Welcomes>, history: Vec<u8>) -> Result<u64, String> {
        let mut current = self.fake.epoch.borrow_mut();
        if epoch != *current {
            return Err("stale".into());
        }
        let mut messages = self.fake.messages.borrow_mut();
        let next_id = messages.len() as i64 + 1;
        messages.push((KeyMessage { id: next_id, kind: "commit".into(), epoch, sender: self.me.clone(), payload: commit }, None));
        if let Some(welcomes) = welcomes {
            for (user, device) in welcomes.recipients {
                let id = messages.len() as i64 + 1;
                messages.push((
                    KeyMessage { id, kind: "welcome".into(), epoch: epoch + 1, sender: self.me.clone(), payload: welcomes.payload.clone() },
                    Some(format!("{user}/{device}")),
                ));
            }
        }
        *current += 1;
        self.fake.history.borrow_mut().insert(*current, history);
        Ok(*current)
    }
    fn messages(&self, _: &str, since: i64) -> Result<Vec<KeyMessage>, String> {
        Ok(self
            .fake
            .messages
            .borrow()
            .iter()
            .filter(|(message, to)| message.id > since && to.as_ref().is_none_or(|to| *to == self.me))
            .map(|(message, _)| message.clone())
            .collect())
    }
    fn history(&self, _: &str, up_to: u64) -> Result<BTreeMap<u64, Vec<u8>>, String> {
        Ok(self.fake.history.borrow().range(..=up_to).map(|(k, v)| (*k, v.clone())).collect())
    }
}

fn roster_entry(user: &str, device: &str, seed: u8) -> RosterDevice {
    let key = SigningKey::from_bytes(&[seed; 32]);
    let cert = Certificate {
        user_id: user.into(),
        device_id: device.into(),
        public_key: key.verifying_key().to_bytes(),
        signer_kind: SIGNER_SELF.into(),
        signer_id: String::new(),
        created_ms: 1,
    };
    RosterDevice {
        user_id: user.into(),
        device_id: device.into(),
        public_key: cert.public_key,
        signature: key.sign(&cert.bytes()).to_bytes().to_vec(),
        certificate: cert.bytes(),
    }
}

#[test]
fn devices_join_through_the_verified_roster_and_a_removal_rotates_the_key() {
    let fake = Fake::default();
    fake.roster.borrow_mut().extend([roster_entry("usr_matt", "dev_a", 1), roster_entry("usr_ana", "dev_b", 2)]);
    let matt_signer = DeviceSigner::new("usr_matt", "dev_a", [1; 32]);
    let ana_signer = DeviceSigner::new("usr_ana", "dev_b", [2; 32]);
    let matt = Me { user_id: "usr_matt", device_id: "dev_a", signer: &matt_signer };
    let ana = Me { user_id: "usr_ana", device_id: "dev_b", signer: &ana_signer };
    let matt_view = View { fake: &fake, me: "usr_matt/dev_a".into() };
    let ana_view = View { fake: &fake, me: "usr_ana/dev_b".into() };
    let (mut matt_state, mut ana_state) = (None, None);
    let (mut matt_pins, mut ana_pins) = (Pins::default(), Pins::default());

    let first = sync(&matt_view, &matt, PROJECT, &mut matt_state, &mut matt_pins).unwrap();
    assert_eq!(first.epoch, Some(0));
    let waiting = sync(&ana_view, &ana, PROJECT, &mut ana_state, &mut ana_pins).unwrap();
    assert!(waiting.waiting_for_welcome);
    let again = sync(&ana_view, &ana, PROJECT, &mut ana_state, &mut ana_pins).unwrap();
    assert!(again.waiting_for_welcome);
    assert_eq!(fake.packages.borrow()["usr_ana/dev_b"].len(), KEY_PACKAGES_PER_DEVICE, "packages were published twice");

    assert_eq!(sync(&matt_view, &matt, PROJECT, &mut matt_state, &mut matt_pins).unwrap().epoch, Some(1));
    assert_eq!(sync(&ana_view, &ana, PROJECT, &mut ana_state, &mut ana_pins).unwrap().epoch, Some(1));
    let matt_key = key_for_writing(matt_state.as_ref().unwrap()).unwrap();
    let ana_key = key_for_writing(ana_state.as_ref().unwrap()).unwrap();
    assert_eq!(matt_key.secret_bytes(), ana_key.secret_bytes());
    assert!(ana_state.as_ref().unwrap().keys.0.contains_key(&0), "the newcomer couldn't walk back to epoch 0");

    fake.roster.borrow_mut().retain(|device| device.user_id != "usr_ana");
    *fake.min_epoch.borrow_mut() = 2;
    assert_eq!(sync(&matt_view, &matt, PROJECT, &mut matt_state, &mut matt_pins).unwrap().epoch, Some(2));
    assert!(sync(&ana_view, &ana, PROJECT, &mut ana_state, &mut ana_pins).is_err(), "a removed device kept following");
    let rotated = key_for_writing(matt_state.as_ref().unwrap()).unwrap();
    assert!(!ana_state.as_ref().unwrap().keys.0.values().any(|secret| **secret == rotated.secret_bytes()));
}

fn recovered_entry(user: &str, device: &str, seed: u8, recovery: &RecoveryKey) -> RosterDevice {
    let public_key = SigningKey::from_bytes(&[seed; 32]).verifying_key().to_bytes();
    let (certificate, signature) = recovery.confirm(user, device, public_key, 1);
    RosterDevice { user_id: user.into(), device_id: device.into(), public_key, certificate, signature }
}

fn restored(keys: &[ProjectKey]) -> Option<GroupState> {
    let mut state = GroupState::default();
    for key in keys {
        state.keys.insert(key);
    }
    Some(state)
}

#[test]
fn a_project_whose_every_device_is_lost_starts_again_from_the_recovery_key_and_keeps_its_history() {
    let fake = Fake::default();
    let recovery = RecoveryKey::generate();
    fake.recovery.borrow_mut().insert("usr_matt".into(), recovery.signing_public());
    fake.roster.borrow_mut().extend([roster_entry("usr_matt", "dev_a", 1), roster_entry("usr_ana", "dev_b", 2)]);
    let old_signer = DeviceSigner::new("usr_matt", "dev_a", [1; 32]);
    let ana_signer = DeviceSigner::new("usr_ana", "dev_b", [2; 32]);
    let old = Me { user_id: "usr_matt", device_id: "dev_a", signer: &old_signer };
    let ana = Me { user_id: "usr_ana", device_id: "dev_b", signer: &ana_signer };
    let old_view = View { fake: &fake, me: "usr_matt/dev_a".into() };
    let ana_view = View { fake: &fake, me: "usr_ana/dev_b".into() };
    let (mut old_state, mut ana_state) = (None, None);
    let (mut old_pins, mut ana_pins) = (Pins::default(), Pins::default());
    sync(&old_view, &old, PROJECT, &mut old_state, &mut old_pins).unwrap();
    sync(&ana_view, &ana, PROJECT, &mut ana_state, &mut ana_pins).unwrap();
    assert_eq!(sync(&old_view, &old, PROJECT, &mut old_state, &mut old_pins).unwrap().epoch, Some(1));
    fake.roster.borrow_mut().retain(|device| device.user_id != "usr_ana");
    *fake.min_epoch.borrow_mut() = 2;
    assert_eq!(sync(&old_view, &old, PROJECT, &mut old_state, &mut old_pins).unwrap().epoch, Some(2));
    let old_keys = &old_state.as_ref().unwrap().keys;
    let (first, sealed_for_recovery) = (old_keys.newest().unwrap(), old_keys.0.clone());
    assert_eq!(first.epoch, 2);

    fake.roster.borrow_mut().retain(|device| device.device_id != "dev_a");
    *fake.min_epoch.borrow_mut() = 3;
    fake.roster.borrow_mut().push(recovered_entry("usr_matt", "dev_c", 3, &recovery));
    let new_signer = DeviceSigner::new("usr_matt", "dev_c", [3; 32]);
    let matt = Me { user_id: "usr_matt", device_id: "dev_c", signer: &new_signer };
    let matt_view = View { fake: &fake, me: "usr_matt/dev_c".into() };
    let mut matt_pins = Pins::default();
    let mut matt_state = restored(std::slice::from_ref(&first));

    let stranger = RecoveryKey::generate();
    assert!(restart(&matt_view, &matt, PROJECT, &mut matt_state, &|record: &[u8]| stranger.sign_restart(record)).is_err());
    assert_eq!(*fake.generation.borrow(), 0, "a restart signed by another key was taken");
    assert!(restart(&matt_view, &matt, PROJECT, &mut matt_state, &|record: &[u8]| recovery.sign_restart(record)).unwrap());
    assert_eq!((*fake.generation.borrow(), *fake.epoch.borrow()), (1, 3));
    let held = matt_state.as_ref().unwrap();
    for (epoch, secret) in &sealed_for_recovery {
        assert_eq!(held.keys.0.get(epoch).map(|key| **key), Some(**secret), "the restarted group lost epoch {epoch}");
    }
    assert!(!restart(&matt_view, &matt, PROJECT, &mut matt_state, &|record: &[u8]| recovery.sign_restart(record)).unwrap(), "a held group restarted again");
    assert_eq!(sync(&matt_view, &matt, PROJECT, &mut matt_state, &mut matt_pins).unwrap().epoch, Some(3));

    fake.roster.borrow_mut().push(roster_entry("usr_ana", "dev_d", 4));
    let ana_new_signer = DeviceSigner::new("usr_ana", "dev_d", [4; 32]);
    let ana_new = Me { user_id: "usr_ana", device_id: "dev_d", signer: &ana_new_signer };
    let ana_new_view = View { fake: &fake, me: "usr_ana/dev_d".into() };
    let (mut ana_new_state, mut ana_new_pins) = (None, Pins::default());
    assert!(sync(&ana_new_view, &ana_new, PROJECT, &mut ana_new_state, &mut ana_new_pins).unwrap().waiting_for_welcome);
    assert_eq!(sync(&matt_view, &matt, PROJECT, &mut matt_state, &mut matt_pins).unwrap().epoch, Some(4));
    assert_eq!(sync(&ana_new_view, &ana_new, PROJECT, &mut ana_new_state, &mut ana_new_pins).unwrap().epoch, Some(4));
    let ana_keys = &ana_new_state.as_ref().unwrap().keys;
    assert_eq!(ana_keys.newest().unwrap().secret_bytes(), key_for_writing(matt_state.as_ref().unwrap()).unwrap().secret_bytes());
    for (epoch, secret) in &sealed_for_recovery {
        assert_eq!(ana_keys.0.get(epoch).map(|key| **key), Some(**secret), "a newcomer couldn't walk back to epoch {epoch}");
    }
}

#[test]
fn a_restart_is_refused_while_a_device_in_the_group_can_add_the_new_one() {
    let fake = Fake::default();
    let recovery = RecoveryKey::generate();
    fake.recovery.borrow_mut().insert("usr_matt".into(), recovery.signing_public());
    fake.roster.borrow_mut().extend([roster_entry("usr_matt", "dev_a", 1), roster_entry("usr_ana", "dev_b", 2)]);
    let old_signer = DeviceSigner::new("usr_matt", "dev_a", [1; 32]);
    let ana_signer = DeviceSigner::new("usr_ana", "dev_b", [2; 32]);
    let old = Me { user_id: "usr_matt", device_id: "dev_a", signer: &old_signer };
    let ana = Me { user_id: "usr_ana", device_id: "dev_b", signer: &ana_signer };
    let old_view = View { fake: &fake, me: "usr_matt/dev_a".into() };
    let ana_view = View { fake: &fake, me: "usr_ana/dev_b".into() };
    let (mut old_state, mut ana_state) = (None, None);
    let (mut old_pins, mut ana_pins) = (Pins::default(), Pins::default());
    sync(&old_view, &old, PROJECT, &mut old_state, &mut old_pins).unwrap();
    sync(&ana_view, &ana, PROJECT, &mut ana_state, &mut ana_pins).unwrap();
    assert_eq!(sync(&old_view, &old, PROJECT, &mut old_state, &mut old_pins).unwrap().epoch, Some(1));
    assert_eq!(sync(&ana_view, &ana, PROJECT, &mut ana_state, &mut ana_pins).unwrap().epoch, Some(1));
    let restored_key = key_for_writing(old_state.as_ref().unwrap()).unwrap();

    fake.roster.borrow_mut().retain(|device| device.device_id != "dev_a");
    *fake.min_epoch.borrow_mut() = 2;
    fake.roster.borrow_mut().push(recovered_entry("usr_matt", "dev_c", 3, &recovery));
    let new_signer = DeviceSigner::new("usr_matt", "dev_c", [3; 32]);
    let matt = Me { user_id: "usr_matt", device_id: "dev_c", signer: &new_signer };
    let matt_view = View { fake: &fake, me: "usr_matt/dev_c".into() };
    let mut matt_pins = Pins::default();
    let mut matt_state = restored(&[restored_key]);
    assert!(restart(&matt_view, &matt, PROJECT, &mut matt_state, &|record: &[u8]| recovery.sign_restart(record)).is_err());
    assert_eq!(*fake.generation.borrow(), 0);
    assert!(matt_state.as_ref().unwrap().lineage == Default::default(), "a refused restart changed this computer's group");
    assert!(sync(&matt_view, &matt, PROJECT, &mut matt_state, &mut matt_pins).unwrap().waiting_for_welcome);
    assert_eq!(sync(&ana_view, &ana, PROJECT, &mut ana_state, &mut ana_pins).unwrap().epoch, Some(2));
    assert_eq!(sync(&matt_view, &matt, PROJECT, &mut matt_state, &mut matt_pins).unwrap().epoch, Some(2));

    *fake.generation.borrow_mut() = 1;
    *fake.generation_epoch.borrow_mut() = 3;
    *fake.epoch.borrow_mut() = 3;
    *fake.genesis.borrow_mut() = "usr_matt/dev_c".into();
    *fake.restart_signature.borrow_mut() = vec![0; 64];
    assert!(sync(&ana_view, &ana, PROJECT, &mut ana_state, &mut ana_pins).is_err(), "a device in the group followed a restart nobody signed");
}
