use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::RwLock;

use openmls::prelude::tls_codec::{Deserialize as _, Serialize as _};
use openmls::prelude::*;
use openmls_basic_credential::SignatureKeyPair;
use openmls_memory_storage::MemoryStorage;
use openmls_rust_crypto::RustCrypto;
use openmls_traits::OpenMlsProvider;
use zeroize::Zeroizing;

use super::seal::ProjectKey;

pub const SUITE: Ciphersuite = Ciphersuite::MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519;
const EXPORT_LABEL: &str = "misty project key";
const STATE_MAGIC: &[u8; 8] = b"MSTYMLS1";

#[derive(Debug)]
pub enum KeyError {
    Mls(String),
    Damaged,
    NotInGroup,
    Untrusted,
}

impl std::fmt::Display for KeyError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Mls(message) => write!(formatter, "The Project's key group refused that: {message}"),
            Self::Damaged => formatter.write_str("The Project's key group data is damaged."),
            Self::NotInGroup => formatter.write_str("This device isn't in the Project's key group."),
            Self::Untrusted => formatter.write_str("The Project's key group holds a device this computer doesn't trust."),
        }
    }
}

fn mls(error: impl std::fmt::Debug) -> KeyError {
    KeyError::Mls(format!("{error:?}"))
}

#[derive(Default)]
pub struct Provider {
    crypto: RustCrypto,
    storage: MemoryStorage,
}

impl OpenMlsProvider for Provider {
    type CryptoProvider = RustCrypto;
    type RandProvider = RustCrypto;
    type StorageProvider = MemoryStorage;

    fn storage(&self) -> &Self::StorageProvider {
        &self.storage
    }

    fn crypto(&self) -> &Self::CryptoProvider {
        &self.crypto
    }

    fn rand(&self) -> &Self::RandProvider {
        &self.crypto
    }
}

impl Provider {
    pub fn duplicate(&self) -> Result<Self, KeyError> {
        Self::from_bytes(&self.to_bytes())
    }

    pub fn to_bytes(&self) -> Zeroizing<Vec<u8>> {
        let values = self
            .storage
            .values
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut out = Zeroizing::new(Vec::new());
        out.extend_from_slice(STATE_MAGIC);
        out.extend_from_slice(&(values.len() as u64).to_be_bytes());
        let mut keys: Vec<&Vec<u8>> = values.keys().collect();
        keys.sort();
        for key in keys {
            let value = &values[key];
            out.extend_from_slice(&(key.len() as u64).to_be_bytes());
            out.extend_from_slice(key);
            out.extend_from_slice(&(value.len() as u64).to_be_bytes());
            out.extend_from_slice(value);
        }
        out
    }

    pub fn from_bytes(raw: &[u8]) -> Result<Self, KeyError> {
        let mut rest = raw.strip_prefix(STATE_MAGIC.as_slice()).ok_or(KeyError::Damaged)?;
        let mut take = |n: usize| -> Result<&[u8], KeyError> {
            if rest.len() < n {
                return Err(KeyError::Damaged);
            }
            let (head, tail) = rest.split_at(n);
            rest = tail;
            Ok(head)
        };
        let count = u64::from_be_bytes(take(8)?.try_into().map_err(|_| KeyError::Damaged)?) as usize;
        let mut values = HashMap::with_capacity(count.min(1 << 16));
        for _ in 0..count {
            let key_len = u64::from_be_bytes(take(8)?.try_into().map_err(|_| KeyError::Damaged)?) as usize;
            let key = take(key_len)?.to_vec();
            let value_len = u64::from_be_bytes(take(8)?.try_into().map_err(|_| KeyError::Damaged)?) as usize;
            let value = take(value_len)?.to_vec();
            values.insert(key, value);
        }
        if !rest.is_empty() {
            return Err(KeyError::Damaged);
        }
        Ok(Self {
            crypto: RustCrypto::default(),
            storage: MemoryStorage {
                values: RwLock::new(values),
            },
        })
    }
}

pub struct DeviceSigner {
    pair: SignatureKeyPair,
    identity: Vec<u8>,
}

impl DeviceSigner {
    pub fn new(user_id: &str, device_id: &str, seed: [u8; 32]) -> Self {
        let public = ed25519_dalek::SigningKey::from_bytes(&seed)
            .verifying_key()
            .to_bytes()
            .to_vec();
        Self {
            pair: SignatureKeyPair::from_raw(SignatureScheme::ED25519, seed.to_vec(), public),
            identity: identity(user_id, device_id),
        }
    }

    pub fn public(&self) -> &[u8] {
        self.pair.public()
    }

    fn credential(&self) -> CredentialWithKey {
        CredentialWithKey {
            credential: BasicCredential::new(self.identity.clone()).into(),
            signature_key: self.pair.public().into(),
        }
    }
}

pub fn identity(user_id: &str, device_id: &str) -> Vec<u8> {
    format!("{user_id}/{device_id}").into_bytes()
}

pub fn key_packages(provider: &Provider, signer: &DeviceSigner, count: usize) -> Result<Vec<Vec<u8>>, KeyError> {
    (0..count)
        .map(|_| {
            let bundle = KeyPackage::builder()
                .build(SUITE, provider, &signer.pair, signer.credential())
                .map_err(mls)?;
            bundle.key_package().tls_serialize_detached().map_err(mls)
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct RosterEntry {
    pub identity: Vec<u8>,
    pub signature_key: Vec<u8>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct RosterDiff {
    pub to_add: Vec<RosterEntry>,
    pub to_remove: Vec<RosterEntry>,
}

impl RosterDiff {
    pub fn is_empty(&self) -> bool {
        self.to_add.is_empty() && self.to_remove.is_empty()
    }
}

pub struct Outgoing {
    pub commit: Vec<u8>,
    pub welcome: Option<Vec<u8>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lineage {
    pub generation: u64,
    pub base: u64,
}

impl Lineage {
    fn group_id(&self, project_id: &str) -> GroupId {
        if self.generation == 0 {
            GroupId::from_slice(project_id.as_bytes())
        } else {
            GroupId::from_slice(format!("{project_id}#{}", self.generation).as_bytes())
        }
    }
}

pub struct ProjectGroup {
    group: MlsGroup,
    project_id: String,
    base: u64,
}

fn group_config() -> MlsGroupCreateConfig {
    MlsGroupCreateConfig::builder()
        .ciphersuite(SUITE)
        .use_ratchet_tree_extension(true)
        .build()
}

fn join_config() -> MlsGroupJoinConfig {
    MlsGroupJoinConfig::builder()
        .use_ratchet_tree_extension(true)
        .build()
}

impl ProjectGroup {
    pub fn create(provider: &Provider, signer: &DeviceSigner, project_id: &str) -> Result<Self, KeyError> {
        Self::create_in(provider, signer, project_id, Lineage::default())
    }

    pub fn create_in(provider: &Provider, signer: &DeviceSigner, project_id: &str, lineage: Lineage) -> Result<Self, KeyError> {
        let group = MlsGroup::new_with_group_id(
            provider,
            &signer.pair,
            &group_config(),
            lineage.group_id(project_id),
            signer.credential(),
        )
        .map_err(mls)?;
        Ok(Self {
            group,
            project_id: project_id.to_owned(),
            base: lineage.base,
        })
    }

    pub fn load(provider: &Provider, project_id: &str) -> Result<Self, KeyError> {
        Self::load_in(provider, project_id, Lineage::default())
    }

    pub fn load_in(provider: &Provider, project_id: &str, lineage: Lineage) -> Result<Self, KeyError> {
        let group = MlsGroup::load(provider.storage(), &lineage.group_id(project_id))
            .map_err(mls)?
            .ok_or(KeyError::NotInGroup)?;
        Ok(Self {
            group,
            project_id: project_id.to_owned(),
            base: lineage.base,
        })
    }

    pub fn join(provider: &Provider, project_id: &str, welcome: &[u8]) -> Result<Self, KeyError> {
        Self::join_in(provider, project_id, Lineage::default(), welcome, None)
    }

    pub fn join_in(
        provider: &Provider,
        project_id: &str,
        lineage: Lineage,
        welcome: &[u8],
        trusted: Option<&BTreeSet<RosterEntry>>,
    ) -> Result<Self, KeyError> {
        let message = MlsMessageIn::tls_deserialize_exact(welcome).map_err(mls)?;
        let MlsMessageBodyIn::Welcome(welcome) = message.extract() else {
            return Err(KeyError::Damaged);
        };
        let staged = StagedWelcome::new_from_welcome(provider, &join_config(), welcome, None).map_err(mls)?;
        if staged.group_context().group_id() != &lineage.group_id(project_id) {
            return Err(KeyError::Damaged);
        }
        if let Some(trusted) = trusted {
            let all_trusted = staged.members().all(|member| {
                trusted.contains(&RosterEntry {
                    identity: member.credential.serialized_content().to_vec(),
                    signature_key: member.signature_key,
                })
            });
            if !all_trusted {
                return Err(KeyError::Untrusted);
            }
        }
        let group = staged.into_group(provider).map_err(mls)?;
        Ok(Self {
            group,
            project_id: project_id.to_owned(),
            base: lineage.base,
        })
    }

    pub fn epoch(&self) -> u64 {
        self.base + self.group.epoch().as_u64()
    }

    pub fn key(&self, provider: &Provider) -> Result<ProjectKey, KeyError> {
        let secret = self
            .group
            .export_secret(provider.crypto(), EXPORT_LABEL, self.project_id.as_bytes(), 32)
            .map_err(mls)?;
        let secret: [u8; 32] = secret.try_into().map_err(|_| KeyError::Damaged)?;
        Ok(ProjectKey::new(self.epoch(), secret))
    }

    pub fn roster(&self) -> BTreeSet<RosterEntry> {
        self.group
            .members()
            .map(|member| RosterEntry {
                identity: member.credential.serialized_content().to_vec(),
                signature_key: member.signature_key,
            })
            .collect()
    }

    pub fn diff(&self, expected: &BTreeSet<RosterEntry>) -> RosterDiff {
        let held = self.roster();
        RosterDiff {
            to_add: expected.difference(&held).cloned().collect(),
            to_remove: held.difference(expected).cloned().collect(),
        }
    }

    pub fn holds(&self, identity: &[u8], signature_key: &[u8]) -> bool {
        self.group.members().any(|member| {
            member.credential.serialized_content() == identity && member.signature_key == signature_key
        })
    }

    pub fn change(
        &mut self,
        provider: &Provider,
        signer: &DeviceSigner,
        add: &[Vec<u8>],
        remove: &[RosterEntry],
    ) -> Result<Outgoing, KeyError> {
        let packages = add
            .iter()
            .map(|raw| {
                KeyPackageIn::tls_deserialize_exact(raw)
                    .map_err(mls)?
                    .validate(provider.crypto(), ProtocolVersion::Mls10)
                    .map_err(mls)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let leaves: BTreeMap<_, _> = self
            .group
            .members()
            .map(|member| {
                (
                    (member.credential.serialized_content().to_vec(), member.signature_key.clone()),
                    member.index,
                )
            })
            .collect();
        let removed = remove
            .iter()
            .filter_map(|entry| leaves.get(&(entry.identity.clone(), entry.signature_key.clone())).copied())
            .collect::<Vec<_>>();
        let bundle = self
            .group
            .commit_builder()
            .propose_adds(packages)
            .propose_removals(removed)
            .load_psks(provider.storage())
            .map_err(mls)?
            .build(provider.rand(), provider.crypto(), &signer.pair, |_| true)
            .map_err(mls)?
            .stage_commit(provider)
            .map_err(mls)?;
        let welcome = bundle
            .welcome()
            .map(|welcome| MlsMessageOut::from_welcome(welcome.clone(), ProtocolVersion::Mls10))
            .map(|message| message.tls_serialize_detached().map_err(mls))
            .transpose()?;
        let commit = bundle.commit().tls_serialize_detached().map_err(mls)?;
        Ok(Outgoing { commit, welcome })
    }

    pub fn pending_key(&self, provider: &Provider) -> Result<ProjectKey, KeyError> {
        let staged = self.group.pending_commit().ok_or(KeyError::Damaged)?;
        let secret = staged
            .export_secret(provider.crypto(), EXPORT_LABEL, self.project_id.as_bytes(), 32)
            .map_err(mls)?;
        let secret: [u8; 32] = secret.try_into().map_err(|_| KeyError::Damaged)?;
        Ok(ProjectKey::new(self.epoch() + 1, secret))
    }

    pub fn accepted(&mut self, provider: &Provider) -> Result<(), KeyError> {
        self.group.merge_pending_commit(provider).map_err(mls)
    }

    pub fn refused(&mut self, provider: &Provider) -> Result<(), KeyError> {
        self.group.clear_pending_commit(provider.storage()).map_err(mls)
    }

    pub fn apply(&mut self, provider: &Provider, commit: &[u8]) -> Result<(), KeyError> {
        let message = MlsMessageIn::tls_deserialize_exact(commit).map_err(mls)?;
        let protocol = message.try_into_protocol_message().map_err(mls)?;
        let processed = self.group.process_message(provider, protocol).map_err(mls)?;
        match processed.into_content() {
            ProcessedMessageContent::StagedCommitMessage(staged) => {
                self.group.merge_staged_commit(provider, *staged).map_err(mls)
            }
            _ => Err(KeyError::Damaged),
        }
    }

    pub fn active(&self) -> bool {
        self.group.is_active()
    }
}
