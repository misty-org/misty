use std::collections::BTreeSet;

use super::keys::*;
use super::seal::{open_artifact, seal_artifact, KeyRing, ProjectKey};

const PROJECT: &str = "space_project_test";

struct Device {
    provider: Provider,
    signer: DeviceSigner,
    entry: RosterEntry,
}

fn device(user: &str, id: &str, seed: u8) -> Device {
    let signer = DeviceSigner::new(user, id, [seed; 32]);
    let entry = RosterEntry { identity: identity(user, id), signature_key: signer.public().to_vec() };
    Device { provider: Provider::default(), signer, entry }
}

struct Ring(Vec<ProjectKey>);

impl KeyRing for Ring {
    fn key(&self, epoch: u64) -> Option<ProjectKey> {
        self.0.iter().find(|key| key.epoch == epoch).cloned()
    }
}

fn pack(key: &ProjectKey, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    seal_artifact(key, PROJECT, "art_test", 1, body, &mut out).unwrap();
    out
}

fn opens(keys: Vec<ProjectKey>, sealed: &[u8]) -> bool {
    let mut out = Vec::new();
    open_artifact(&Ring(keys), PROJECT, "art_test", 1, sealed, &mut out).is_ok()
}

#[test]
fn a_removed_device_reads_nothing_made_after_its_removal() {
    let matt = device("usr_matt", "dev_mac", 1);
    let ana = device("usr_ana", "dev_laptop", 2);
    let bob = device("usr_bob", "dev_pc", 3);

    let mut matt_group = ProjectGroup::create(&matt.provider, &matt.signer, PROJECT).unwrap();
    let packages: Vec<Vec<u8>> = [&ana, &bob]
        .iter()
        .map(|joiner| key_packages(&joiner.provider, &joiner.signer, 1).unwrap().remove(0))
        .collect();
    let added = matt_group.change(&matt.provider, &matt.signer, &packages, &[]).unwrap();
    matt_group.accepted(&matt.provider).unwrap();
    let welcome = added.welcome.expect("adding devices makes a welcome");
    let mut ana_group = ProjectGroup::join(&ana.provider, PROJECT, &welcome).unwrap();
    let mut bob_group = ProjectGroup::join(&bob.provider, PROJECT, &welcome).unwrap();

    let first = matt_group.key(&matt.provider).unwrap();
    assert_eq!(first.epoch, 1);
    assert_eq!(ana_group.key(&ana.provider).unwrap().epoch, 1);
    let expected: BTreeSet<RosterEntry> = [&matt, &ana, &bob].iter().map(|d| d.entry.clone()).collect();
    assert!(matt_group.diff(&expected).is_empty());
    let before = pack(&first, b"fn login() {}");
    assert!(opens(vec![bob_group.key(&bob.provider).unwrap()], &before));

    let removal = matt_group.change(&matt.provider, &matt.signer, &[], std::slice::from_ref(&bob.entry)).unwrap();
    matt_group.accepted(&matt.provider).unwrap();
    ana_group.apply(&ana.provider, &removal.commit).unwrap();
    let removed_view = bob_group.apply(&bob.provider, &removal.commit);
    assert!(removed_view.is_err() || !bob_group.active(), "the removed device still follows the group");

    let second = matt_group.key(&matt.provider).unwrap();
    assert_eq!(second.epoch, 2);
    assert_eq!(ana_group.key(&ana.provider).unwrap().epoch, 2);
    let after = pack(&second, b"fn refresh_tokens() {}");
    assert!(opens(vec![ana_group.key(&ana.provider).unwrap()], &after));
    let bob_keys = vec![first.clone(), bob_group.key(&bob.provider).unwrap_or_else(|_| first.clone())];
    assert!(!opens(bob_keys, &after), "a removed device opened something made after its removal");
    assert!(!matt_group.holds(&bob.entry.identity, &bob.entry.signature_key));
}

#[test]
fn the_group_state_survives_a_restart_and_rejects_damage() {
    let matt = device("usr_matt", "dev_mac", 1);
    let group = ProjectGroup::create(&matt.provider, &matt.signer, PROJECT).unwrap();
    let key = group.key(&matt.provider).unwrap();
    let saved = matt.provider.to_bytes();
    let restored = Provider::from_bytes(&saved).unwrap();
    let again = ProjectGroup::load(&restored, PROJECT).unwrap();
    let mut a = Vec::new();
    let mut b = Vec::new();
    seal_artifact(&key, PROJECT, "art_test", 1, &b"x"[..], &mut a).unwrap();
    seal_artifact(&again.key(&restored).unwrap(), PROJECT, "art_test", 1, &b"x"[..], &mut b).unwrap();
    assert!(opens(vec![again.key(&restored).unwrap()], &a));
    let mut damaged = saved.to_vec();
    damaged.truncate(damaged.len() - 1);
    assert!(Provider::from_bytes(&damaged).is_err());
}

#[test]
fn a_device_not_in_the_roster_shows_up_in_the_diff() {
    let matt = device("usr_matt", "dev_mac", 1);
    let stranger = device("usr_eve", "dev_x", 9);
    let group = ProjectGroup::create(&matt.provider, &matt.signer, PROJECT).unwrap();
    let expected: BTreeSet<RosterEntry> = [matt.entry.clone(), stranger.entry.clone()].into();
    let diff = group.diff(&expected);
    assert_eq!(diff.to_add, vec![stranger.entry.clone()]);
    let only_stranger: BTreeSet<RosterEntry> = [stranger.entry.clone()].into();
    assert_eq!(group.diff(&only_stranger).to_remove, vec![matt.entry.clone()]);
}
