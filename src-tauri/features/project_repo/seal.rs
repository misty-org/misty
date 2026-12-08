use std::io::{Read, Write};

use chacha20poly1305::aead::stream::{DecryptorBE32, EncryptorBE32};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use hkdf::Hkdf;
use rand::Rng;
use sha2::Sha256;
use zeroize::{Zeroize, Zeroizing};

pub const SEGMENT: usize = 1 << 20;
const TAG: usize = 16;
const STREAM_NONCE: usize = 19;
const SALT: usize = 32;

#[derive(Clone)]
pub struct ProjectKey {
    pub epoch: u64,
    secret: Zeroizing<[u8; 32]>,
}

impl ProjectKey {
    pub fn new(epoch: u64, secret: [u8; 32]) -> Self {
        Self {
            epoch,
            secret: Zeroizing::new(secret),
        }
    }

    pub fn secret_bytes(&self) -> [u8; 32] {
        *self.secret
    }

    fn derive(&self, label: &str, project_id: &str, salt: Option<&[u8]>) -> Zeroizing<[u8; 32]> {
        let hk = Hkdf::<Sha256>::new(salt, self.secret.as_ref());
        let mut info = Vec::with_capacity(label.len() + 1 + project_id.len());
        info.extend_from_slice(label.as_bytes());
        info.push(0);
        info.extend_from_slice(project_id.as_bytes());
        let mut out = Zeroizing::new([0u8; 32]);
        hk.expand(&info, out.as_mut())
            .expect("32 bytes is a valid HKDF length");
        out
    }
}

pub trait KeyRing {
    fn key(&self, epoch: u64) -> Option<ProjectKey>;
}

#[derive(Debug, PartialEq, Eq)]
pub enum SealError {
    Io,
    Damaged,
    UnknownEpoch,
}

impl std::fmt::Display for SealError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Io => "Couldn't read or write the Project's data.",
            Self::Damaged => "The Project's data was changed or damaged.",
            Self::UnknownEpoch => "This computer doesn't hold the key for that part of the Project.",
        })
    }
}

fn fill(reader: &mut impl Read, buf: &mut [u8]) -> Result<usize, SealError> {
    let mut filled = 0;
    while filled < buf.len() {
        match reader.read(&mut buf[filled..]) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(SealError::Io),
        }
    }
    Ok(filled)
}

fn seal_stream(
    cipher: XChaCha20Poly1305,
    nonce: &[u8],
    aad: &[u8],
    mut plain: impl Read,
    mut out: impl Write,
) -> Result<u64, SealError> {
    let mut encryptor = EncryptorBE32::from_aead(cipher, nonce.into());
    let mut current = Zeroizing::new(vec![0u8; SEGMENT]);
    let mut next = Zeroizing::new(vec![0u8; SEGMENT]);
    let mut current_len = fill(&mut plain, &mut current)?;
    let mut total = 0u64;
    loop {
        let next_len = if current_len == SEGMENT {
            fill(&mut plain, &mut next)?
        } else {
            0
        };
        let payload = Payload {
            msg: &current[..current_len],
            aad,
        };
        total += current_len as u64;
        if current_len == SEGMENT && next_len > 0 {
            let sealed = encryptor
                .encrypt_next(payload)
                .map_err(|_| SealError::Damaged)?;
            out.write_all(&sealed).map_err(|_| SealError::Io)?;
            std::mem::swap(&mut current, &mut next);
            current_len = next_len;
        } else {
            let sealed = encryptor
                .encrypt_last(payload)
                .map_err(|_| SealError::Damaged)?;
            out.write_all(&sealed).map_err(|_| SealError::Io)?;
            out.flush().map_err(|_| SealError::Io)?;
            return Ok(total);
        }
    }
}

fn open_stream(
    cipher: XChaCha20Poly1305,
    nonce: &[u8],
    aad: &[u8],
    mut sealed: impl Read,
    mut out: impl Write,
) -> Result<(), SealError> {
    let mut decryptor = DecryptorBE32::from_aead(cipher, nonce.into());
    let full = SEGMENT + TAG;
    let mut current = vec![0u8; full];
    let mut next = vec![0u8; full];
    let mut current_len = fill(&mut sealed, &mut current)?;
    loop {
        let next_len = if current_len == full {
            fill(&mut sealed, &mut next)?
        } else {
            0
        };
        let payload = Payload {
            msg: &current[..current_len],
            aad,
        };
        if current_len == full && next_len > 0 {
            let mut plain = decryptor
                .decrypt_next(payload)
                .map_err(|_| SealError::Damaged)?;
            out.write_all(&plain).map_err(|_| SealError::Io)?;
            plain.zeroize();
            std::mem::swap(&mut current, &mut next);
            current_len = next_len;
        } else {
            let mut plain = decryptor
                .decrypt_last(payload)
                .map_err(|_| SealError::Damaged)?;
            out.write_all(&plain).map_err(|_| SealError::Io)?;
            plain.zeroize();
            return out.flush().map_err(|_| SealError::Io);
        }
    }
}

pub const ARTIFACT_MAGIC: &[u8; 4] = b"MSA1";
pub const ARTIFACT_META_MAGIC: &[u8; 4] = b"MSD1";
pub const ARTIFACT_HEADER: usize = 4 + 8 + SALT + STREAM_NONCE;
const ARTIFACT_LABEL: &str = "misty artifact v1";
const ARTIFACT_META_LABEL: &str = "misty artifact meta v1";

fn artifact_aad(header: &[u8], project_id: &str, artifact_id: &str, version: u64) -> Vec<u8> {
    let mut aad = header.to_vec();
    for part in [project_id.as_bytes(), artifact_id.as_bytes()] {
        aad.extend_from_slice(&(part.len() as u32).to_be_bytes());
        aad.extend_from_slice(part);
    }
    aad.extend_from_slice(&version.to_be_bytes());
    aad
}

pub fn seal_artifact(
    key: &ProjectKey,
    project_id: &str,
    artifact_id: &str,
    version: u64,
    plain: impl Read,
    mut out: impl Write,
) -> Result<u64, SealError> {
    let mut salt = [0u8; SALT];
    let mut nonce = [0u8; STREAM_NONCE];
    rand::rng().fill_bytes(&mut salt);
    rand::rng().fill_bytes(&mut nonce);
    let mut header = Vec::with_capacity(ARTIFACT_HEADER);
    header.extend_from_slice(ARTIFACT_MAGIC);
    header.extend_from_slice(&key.epoch.to_be_bytes());
    header.extend_from_slice(&salt);
    header.extend_from_slice(&nonce);
    out.write_all(&header).map_err(|_| SealError::Io)?;
    let derived = key.derive(ARTIFACT_LABEL, project_id, Some(&salt));
    let cipher = XChaCha20Poly1305::new(derived.as_ref().into());
    seal_stream(cipher, &nonce, &artifact_aad(&header, project_id, artifact_id, version), plain, out)
}

pub fn open_artifact(
    keys: &impl KeyRing,
    project_id: &str,
    artifact_id: &str,
    version: u64,
    mut sealed: impl Read,
    out: impl Write,
) -> Result<(), SealError> {
    let mut header = [0u8; ARTIFACT_HEADER];
    if fill(&mut sealed, &mut header)? != ARTIFACT_HEADER || &header[..4] != ARTIFACT_MAGIC {
        return Err(SealError::Damaged);
    }
    let epoch = u64::from_be_bytes(header[4..12].try_into().map_err(|_| SealError::Damaged)?);
    let key = keys.key(epoch).ok_or(SealError::UnknownEpoch)?;
    let salt = &header[12..12 + SALT];
    let nonce = &header[12 + SALT..];
    let derived = key.derive(ARTIFACT_LABEL, project_id, Some(salt));
    let cipher = XChaCha20Poly1305::new(derived.as_ref().into());
    open_stream(cipher, nonce, &artifact_aad(&header, project_id, artifact_id, version), sealed, out)
}

pub fn artifact_plain_len(sealed_len: u64) -> u64 {
    let body = sealed_len.saturating_sub(ARTIFACT_HEADER as u64);
    let full = (SEGMENT + TAG) as u64;
    let segments = body.div_ceil(full).max(1);
    body.saturating_sub(segments * TAG as u64)
}

pub fn seal_artifact_meta(key: &ProjectKey, project_id: &str, artifact_id: &str, plain: &[u8]) -> Result<Vec<u8>, SealError> {
    seal_with(ARTIFACT_META_MAGIC, key, ARTIFACT_META_LABEL, project_id, artifact_id.as_bytes(), plain)
}

pub fn open_artifact_meta(keys: &impl KeyRing, project_id: &str, artifact_id: &str, sealed: &[u8]) -> Result<Zeroizing<Vec<u8>>, SealError> {
    open_with(ARTIFACT_META_MAGIC, keys, ARTIFACT_META_LABEL, project_id, artifact_id.as_bytes(), sealed)
}

pub const ROOM_MAGIC: &[u8; 4] = b"MSY1";
const ROOM_LABEL: &str = "misty room v1";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoomPart {
    Update,
    Awareness,
    Snapshot(u64),
}

fn room_context(artifact_id: &str, room: &str, part: RoomPart) -> Vec<u8> {
    let mut context = Vec::new();
    for piece in [artifact_id.as_bytes(), room.as_bytes()] {
        context.extend_from_slice(&(piece.len() as u32).to_be_bytes());
        context.extend_from_slice(piece);
    }
    match part {
        RoomPart::Update => context.push(b'u'),
        RoomPart::Awareness => context.push(b'a'),
        RoomPart::Snapshot(covers) => {
            context.push(b's');
            context.extend_from_slice(&covers.to_be_bytes());
        }
    }
    context
}

pub fn seal_room(key: &ProjectKey, project_id: &str, artifact_id: &str, room: &str, part: RoomPart, plain: &[u8]) -> Result<Vec<u8>, SealError> {
    seal_with(ROOM_MAGIC, key, ROOM_LABEL, project_id, &room_context(artifact_id, room, part), plain)
}

pub fn open_room(keys: &impl KeyRing, project_id: &str, artifact_id: &str, room: &str, part: RoomPart, sealed: &[u8]) -> Result<Zeroizing<Vec<u8>>, SealError> {
    open_with(ROOM_MAGIC, keys, ROOM_LABEL, project_id, &room_context(artifact_id, room, part), sealed)
}

pub const AGENT_CHANNEL_MAGIC: &[u8; 4] = b"MSC1";
const AGENT_CHANNEL_LABEL: &str = "misty agent channel";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AgentThreadPart<'a> {
    Meta,
    Message(&'a str),
    Turn(&'a str),
    Queue(&'a str),
    Session(&'a str),
    Live(&'a str),
}

fn agent_thread_context(channel_id: &str, thread_id: &str, part: AgentThreadPart<'_>) -> Vec<u8> {
    let mut context = Vec::new();
    let mut piece = |bytes: &[u8]| {
        context.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
        context.extend_from_slice(bytes);
    };
    piece(channel_id.as_bytes());
    piece(thread_id.as_bytes());
    let (tag, nonce): (&[u8], Option<&str>) = match part {
        AgentThreadPart::Meta => (b"meta", None),
        AgentThreadPart::Message(nonce) => (b"message", Some(nonce)),
        AgentThreadPart::Turn(nonce) => (b"turn", Some(nonce)),
        AgentThreadPart::Queue(nonce) => (b"queue", Some(nonce)),
        AgentThreadPart::Session(version) => (b"session", Some(version)),
        AgentThreadPart::Live(nonce) => (b"live", Some(nonce)),
    };
    piece(tag);
    if let Some(nonce) = nonce {
        piece(nonce.as_bytes());
    }
    context
}

pub fn seal_agent_thread(
    key: &ProjectKey,
    project_id: &str,
    channel_id: &str,
    thread_id: &str,
    part: AgentThreadPart<'_>,
    plain: &[u8],
) -> Result<Vec<u8>, SealError> {
    seal_with(AGENT_CHANNEL_MAGIC, key, AGENT_CHANNEL_LABEL, project_id, &agent_thread_context(channel_id, thread_id, part), plain)
}

pub fn open_agent_thread(
    keys: &impl KeyRing,
    project_id: &str,
    channel_id: &str,
    thread_id: &str,
    part: AgentThreadPart<'_>,
    sealed: &[u8],
) -> Result<Zeroizing<Vec<u8>>, SealError> {
    open_with(AGENT_CHANNEL_MAGIC, keys, AGENT_CHANNEL_LABEL, project_id, &agent_thread_context(channel_id, thread_id, part), sealed)
}

const HISTORY_MAGIC: &[u8; 4] = b"MSH1";

pub fn seal_history(newer: &ProjectKey, older: &ProjectKey, project_id: &str) -> Result<Vec<u8>, SealError> {
    if older.epoch >= newer.epoch {
        return Err(SealError::Damaged);
    }
    let mut nonce = [0u8; 24];
    rand::rng().fill_bytes(&mut nonce);
    let derived = newer.derive("misty history v1", project_id, None);
    let cipher = XChaCha20Poly1305::new(derived.as_ref().into());
    let mut aad = HISTORY_MAGIC.to_vec();
    aad.extend_from_slice(&newer.epoch.to_be_bytes());
    aad.extend_from_slice(&older.epoch.to_be_bytes());
    aad.extend_from_slice(project_id.as_bytes());
    let sealed = cipher
        .encrypt(XNonce::from_slice(&nonce), Payload { msg: older.secret.as_ref(), aad: &aad })
        .map_err(|_| SealError::Damaged)?;
    let mut out = HISTORY_MAGIC.to_vec();
    out.extend_from_slice(&newer.epoch.to_be_bytes());
    out.extend_from_slice(&older.epoch.to_be_bytes());
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&sealed);
    Ok(out)
}

pub fn open_history(newer: &ProjectKey, project_id: &str, sealed: &[u8]) -> Result<ProjectKey, SealError> {
    if sealed.len() < 4 + 16 + 24 + TAG || &sealed[..4] != HISTORY_MAGIC {
        return Err(SealError::Damaged);
    }
    let newer_epoch = u64::from_be_bytes(sealed[4..12].try_into().map_err(|_| SealError::Damaged)?);
    let older_epoch = u64::from_be_bytes(sealed[12..20].try_into().map_err(|_| SealError::Damaged)?);
    if newer_epoch != newer.epoch || older_epoch >= newer_epoch {
        return Err(SealError::Damaged);
    }
    let derived = newer.derive("misty history v1", project_id, None);
    let cipher = XChaCha20Poly1305::new(derived.as_ref().into());
    let mut aad = HISTORY_MAGIC.to_vec();
    aad.extend_from_slice(&sealed[4..20]);
    aad.extend_from_slice(project_id.as_bytes());
    let mut plain = cipher
        .decrypt(XNonce::from_slice(&sealed[20..44]), Payload { msg: &sealed[44..], aad: &aad })
        .map_err(|_| SealError::Damaged)?;
    let secret: [u8; 32] = plain.as_slice().try_into().map_err(|_| SealError::Damaged)?;
    plain.zeroize();
    Ok(ProjectKey::new(older_epoch, secret))
}

pub const BLOB_MAGIC: &[u8; 4] = b"MSL1";
pub const MAIL_MAGIC: &[u8; 4] = b"MSM1";

fn blob_aad(magic: &[u8; 4], label: &str, project_id: &str, epoch: u64, context: &[u8]) -> Vec<u8> {
    let mut aad = magic.to_vec();
    aad.extend_from_slice(&epoch.to_be_bytes());
    for part in [label.as_bytes(), project_id.as_bytes(), context] {
        aad.extend_from_slice(&(part.len() as u32).to_be_bytes());
        aad.extend_from_slice(part);
    }
    aad
}

pub fn seal_blob(key: &ProjectKey, label: &str, project_id: &str, context: &[u8], plain: &[u8]) -> Result<Vec<u8>, SealError> {
    seal_with(BLOB_MAGIC, key, label, project_id, context, plain)
}

pub fn open_blob(keys: &impl KeyRing, label: &str, project_id: &str, context: &[u8], sealed: &[u8]) -> Result<Zeroizing<Vec<u8>>, SealError> {
    open_with(BLOB_MAGIC, keys, label, project_id, context, sealed)
}

pub fn seal_with(magic: &[u8; 4], key: &ProjectKey, label: &str, project_id: &str, context: &[u8], plain: &[u8]) -> Result<Vec<u8>, SealError> {
    let mut nonce = [0u8; 24];
    rand::rng().fill_bytes(&mut nonce);
    let derived = key.derive(label, project_id, None);
    let cipher = XChaCha20Poly1305::new(derived.as_ref().into());
    let aad = blob_aad(magic, label, project_id, key.epoch, context);
    let sealed = cipher
        .encrypt(XNonce::from_slice(&nonce), Payload { msg: plain, aad: &aad })
        .map_err(|_| SealError::Damaged)?;
    let mut out = magic.to_vec();
    out.extend_from_slice(&key.epoch.to_be_bytes());
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&sealed);
    Ok(out)
}

pub fn open_with(magic: &[u8; 4], keys: &impl KeyRing, label: &str, project_id: &str, context: &[u8], sealed: &[u8]) -> Result<Zeroizing<Vec<u8>>, SealError> {
    if sealed.len() < 4 + 8 + 24 + TAG || &sealed[..4] != magic {
        return Err(SealError::Damaged);
    }
    let epoch = u64::from_be_bytes(sealed[4..12].try_into().map_err(|_| SealError::Damaged)?);
    let key = keys.key(epoch).ok_or(SealError::UnknownEpoch)?;
    let derived = key.derive(label, project_id, None);
    let cipher = XChaCha20Poly1305::new(derived.as_ref().into());
    let aad = blob_aad(magic, label, project_id, epoch, context);
    cipher
        .decrypt(XNonce::from_slice(&sealed[12..36]), Payload { msg: &sealed[36..], aad: &aad })
        .map(Zeroizing::new)
        .map_err(|_| SealError::Damaged)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Ring(Vec<ProjectKey>);

    impl KeyRing for Ring {
        fn key(&self, epoch: u64) -> Option<ProjectKey> {
            self.0.iter().find(|key| key.epoch == epoch).cloned()
        }
    }

    #[test]
    fn history_walks_back_one_epoch_and_only_with_the_newer_key() {
        let older = ProjectKey::new(3, [1; 32]);
        let newer = ProjectKey::new(4, [2; 32]);
        let sealed = seal_history(&newer, &older, "prj_a").unwrap();
        let opened = open_history(&newer, "prj_a", &sealed).unwrap();
        assert_eq!(opened.epoch, 3);
        assert_eq!(opened.secret.as_ref(), older.secret.as_ref());
        assert!(open_history(&ProjectKey::new(4, [3; 32]), "prj_a", &sealed).is_err());
        assert!(open_history(&newer, "prj_b", &sealed).is_err());
        assert!(seal_history(&older, &newer, "prj_a").is_err());
    }

    fn sealed_artifact(key: &ProjectKey, project: &str, id: &str, version: u64, plain: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        assert_eq!(seal_artifact(key, project, id, version, plain, &mut out).unwrap(), plain.len() as u64);
        out
    }

    fn opened_artifact(ring: &Ring, project: &str, id: &str, version: u64, sealed: &[u8]) -> Result<Vec<u8>, SealError> {
        let mut out = Vec::new();
        open_artifact(ring, project, id, version, sealed, &mut out).map(|_| out)
    }

    #[test]
    fn a_sealed_artifact_opens_only_for_its_project_id_and_version() {
        let key = ProjectKey::new(6, [4; 32]);
        let ring = Ring(vec![key.clone()]);
        for size in [0, 1, SEGMENT, SEGMENT + 3, 2 * SEGMENT + 9] {
            let plain: Vec<u8> = (0..size).map(|i| (i % 241) as u8).collect();
            let sealed = sealed_artifact(&key, "prj_a", "art_1", 2, &plain);
            assert_eq!(&sealed[..4], ARTIFACT_MAGIC);
            assert_eq!(u64::from_be_bytes(sealed[4..12].try_into().unwrap()), 6);
            assert_eq!(artifact_plain_len(sealed.len() as u64), size as u64, "{size}");
            assert_eq!(opened_artifact(&ring, "prj_a", "art_1", 2, &sealed).unwrap(), plain, "{size}");
            assert_eq!(opened_artifact(&ring, "prj_b", "art_1", 2, &sealed), Err(SealError::Damaged));
            assert_eq!(opened_artifact(&ring, "prj_a", "art_2", 2, &sealed), Err(SealError::Damaged));
            assert_eq!(opened_artifact(&ring, "prj_a", "art_1", 1, &sealed), Err(SealError::Damaged));
            assert_eq!(opened_artifact(&ring, "prj_a", "art_1", 3, &sealed), Err(SealError::Damaged));
        }
        let plain = b"the quarterly numbers, secret".repeat(50);
        let artifact = sealed_artifact(&key, "prj_a", "art_1", 2, &plain);
        assert!(!artifact.windows(6).any(|window| window == b"secret"));
        let mut header = artifact.clone();
        header[20] ^= 1;
        assert_eq!(opened_artifact(&ring, "prj_a", "art_1", 2, &header), Err(SealError::Damaged));
        let mut body = artifact.clone();
        *body.last_mut().unwrap() ^= 1;
        assert_eq!(opened_artifact(&ring, "prj_a", "art_1", 2, &body), Err(SealError::Damaged));
        assert_eq!(opened_artifact(&ring, "prj_a", "art_1", 2, &artifact[..artifact.len() - 1]), Err(SealError::Damaged));
        assert_eq!(opened_artifact(&Ring(vec![]), "prj_a", "art_1", 2, &artifact), Err(SealError::UnknownEpoch));
        assert_eq!(opened_artifact(&Ring(vec![ProjectKey::new(6, [5; 32])]), "prj_a", "art_1", 2, &artifact), Err(SealError::Damaged));
    }

    #[test]
    fn an_artifact_s_description_opens_only_for_its_project_and_id() {
        let key = ProjectKey::new(3, [8; 32]);
        let ring = Ring(vec![key.clone()]);
        let sealed = seal_artifact_meta(&key, "prj_a", "art_1", br#"{"name":"plan.pdf"}"#).unwrap();
        assert_eq!(&sealed[..4], ARTIFACT_META_MAGIC);
        assert_eq!(u64::from_be_bytes(sealed[4..12].try_into().unwrap()), 3);
        assert_eq!(open_artifact_meta(&ring, "prj_a", "art_1", &sealed).unwrap().as_slice(), br#"{"name":"plan.pdf"}"#);
        assert_eq!(open_artifact_meta(&ring, "prj_a", "art_2", &sealed).unwrap_err(), SealError::Damaged);
        assert_eq!(open_artifact_meta(&ring, "prj_b", "art_1", &sealed).unwrap_err(), SealError::Damaged);
        assert_eq!(open_blob(&ring, ARTIFACT_META_LABEL, "prj_a", b"art_1", &sealed).unwrap_err(), SealError::Damaged);
        assert!(!String::from_utf8_lossy(&sealed).contains("plan"));
    }

    #[test]
    fn a_room_update_opens_only_in_its_project_artifact_and_room() {
        let key = ProjectKey::new(5, [6; 32]);
        let ring = Ring(vec![key.clone()]);
        let update = b"\x01\x02 a Yjs update with the secret plan";
        let sealed = seal_room(&key, "prj_a", "art_1", "sealed:art_1", RoomPart::Update, update).unwrap();
        assert_eq!(&sealed[..4], ROOM_MAGIC);
        assert_eq!(u64::from_be_bytes(sealed[4..12].try_into().unwrap()), 5);
        assert!(!sealed.windows(6).any(|window| window == b"secret"));
        assert_eq!(open_room(&ring, "prj_a", "art_1", "sealed:art_1", RoomPart::Update, &sealed).unwrap().as_slice(), update);
        for (project, artifact, room) in [("prj_b", "art_1", "sealed:art_1"), ("prj_a", "art_2", "sealed:art_1"), ("prj_a", "art_1", "sealed:art_2")] {
            assert_eq!(open_room(&ring, project, artifact, room, RoomPart::Update, &sealed).unwrap_err(), SealError::Damaged, "{project} {artifact} {room}");
        }
        assert_eq!(open_room(&ring, "prj_a", "art_1", "sealed:art_1", RoomPart::Awareness, &sealed).unwrap_err(), SealError::Damaged);
        assert_eq!(open_room(&ring, "prj_a", "art_1", "sealed:art_1", RoomPart::Snapshot(0), &sealed).unwrap_err(), SealError::Damaged);
        assert_eq!(open_room(&ring, "prj_a", "art_1sealed:art_1", "", RoomPart::Update, &sealed).unwrap_err(), SealError::Damaged);
        assert_eq!(open_blob(&ring, ROOM_LABEL, "prj_a", b"art_1", &sealed).unwrap_err(), SealError::Damaged);
        let snapshot = seal_room(&key, "prj_a", "art_1", "sealed:art_1", RoomPart::Snapshot(41), update).unwrap();
        assert!(open_room(&ring, "prj_a", "art_1", "sealed:art_1", RoomPart::Snapshot(41), &snapshot).is_ok());
        assert_eq!(open_room(&ring, "prj_a", "art_1", "sealed:art_1", RoomPart::Snapshot(40), &snapshot).unwrap_err(), SealError::Damaged);
        let mut tampered = sealed.clone();
        *tampered.last_mut().unwrap() ^= 1;
        assert_eq!(open_room(&ring, "prj_a", "art_1", "sealed:art_1", RoomPart::Update, &tampered).unwrap_err(), SealError::Damaged);
        assert_eq!(open_room(&Ring(vec![]), "prj_a", "art_1", "sealed:art_1", RoomPart::Update, &sealed).unwrap_err(), SealError::UnknownEpoch);
        assert_eq!(open_room(&Ring(vec![ProjectKey::new(5, [7; 32])]), "prj_a", "art_1", "sealed:art_1", RoomPart::Update, &sealed).unwrap_err(), SealError::Damaged);
    }

    #[test]
    fn an_agent_thread_part_round_trips_in_its_project_channel_and_thread() {
        let key = ProjectKey::new(9, [11; 32]);
        let ring = Ring(vec![key.clone()]);
        let plain = br#"{"text":"the secret launch plan"}"#;
        for part in [
            AgentThreadPart::Meta,
            AgentThreadPart::Message("n_1"),
            AgentThreadPart::Turn("n_1"),
            AgentThreadPart::Queue("n_1"),
            AgentThreadPart::Session("4"),
            AgentThreadPart::Live("n_1"),
        ] {
            let sealed = seal_agent_thread(&key, "prj_a", "ch_1", "th_1", part, plain).unwrap();
            assert_eq!(&sealed[..4], AGENT_CHANNEL_MAGIC);
            assert_eq!(u64::from_be_bytes(sealed[4..12].try_into().unwrap()), 9);
            assert!(!sealed.windows(6).any(|window| window == b"secret"));
            assert_eq!(open_agent_thread(&ring, "prj_a", "ch_1", "th_1", part, &sealed).unwrap().as_slice(), plain, "{part:?}");
        }
    }

    #[test]
    fn an_agent_thread_part_refuses_another_context() {
        let key = ProjectKey::new(9, [11; 32]);
        let ring = Ring(vec![key.clone()]);
        let part = AgentThreadPart::Message("n_1");
        let sealed = seal_agent_thread(&key, "prj_a", "ch_1", "th_1", part, b"hello").unwrap();
        for (project, channel, thread) in [("prj_b", "ch_1", "th_1"), ("prj_a", "ch_2", "th_1"), ("prj_a", "ch_1", "th_2"), ("prj_a", "ch_1th_1", ""), ("prj_a", "", "ch_1th_1")] {
            assert_eq!(open_agent_thread(&ring, project, channel, thread, part, &sealed).unwrap_err(), SealError::Damaged, "{project} {channel} {thread}");
        }
        assert_eq!(open_agent_thread(&ring, "prj_a", "ch_1", "th_1", AgentThreadPart::Message("n_2"), &sealed).unwrap_err(), SealError::Damaged);
        let live = seal_agent_thread(&key, "prj_a", "ch_1", "th_1", AgentThreadPart::Live("turn_1"), b"step").unwrap();
        assert_eq!(open_agent_thread(&ring, "prj_a", "ch_1", "th_1", AgentThreadPart::Live("turn_2"), &live).unwrap_err(), SealError::Damaged);
        let session = seal_agent_thread(&key, "prj_a", "ch_1", "th_1", AgentThreadPart::Session("4"), b"session").unwrap();
        assert_eq!(open_agent_thread(&ring, "prj_a", "ch_1", "th_1", AgentThreadPart::Session("3"), &session).unwrap_err(), SealError::Damaged);
        assert_eq!(open_agent_thread(&ring, "prj_a", "ch_1", "th_1", AgentThreadPart::Session("5"), &session).unwrap_err(), SealError::Damaged);
        assert_eq!(open_room(&ring, "prj_a", "ch_1", "th_1", RoomPart::Update, &sealed).unwrap_err(), SealError::Damaged);
        assert_eq!(open_blob(&ring, AGENT_CHANNEL_LABEL, "prj_a", b"ch_1", &sealed).unwrap_err(), SealError::Damaged);
        let mut tampered = sealed.clone();
        *tampered.last_mut().unwrap() ^= 1;
        assert_eq!(open_agent_thread(&ring, "prj_a", "ch_1", "th_1", part, &tampered).unwrap_err(), SealError::Damaged);
        assert_eq!(open_agent_thread(&Ring(vec![ProjectKey::new(9, [12; 32])]), "prj_a", "ch_1", "th_1", part, &sealed).unwrap_err(), SealError::Damaged);
    }

    #[test]
    fn an_agent_thread_part_refuses_another_part() {
        let key = ProjectKey::new(2, [13; 32]);
        let ring = Ring(vec![key.clone()]);
        let parts = [
            AgentThreadPart::Meta,
            AgentThreadPart::Message("n_1"),
            AgentThreadPart::Turn("n_1"),
            AgentThreadPart::Queue("n_1"),
            AgentThreadPart::Session("4"),
            AgentThreadPart::Live("n_1"),
        ];
        for sealed_as in parts {
            let sealed = seal_agent_thread(&key, "prj_a", "ch_1", "th_1", sealed_as, b"hello").unwrap();
            for opened_as in parts.into_iter().filter(|part| *part != sealed_as) {
                assert_eq!(open_agent_thread(&ring, "prj_a", "ch_1", "th_1", opened_as, &sealed).unwrap_err(), SealError::Damaged, "{sealed_as:?} as {opened_as:?}");
            }
        }
    }

    #[test]
    fn an_agent_thread_part_under_an_unknown_epoch_says_so() {
        let key = ProjectKey::new(7, [14; 32]);
        let sealed = seal_agent_thread(&key, "prj_a", "ch_1", "th_1", AgentThreadPart::Session("4"), b"session").unwrap();
        assert_eq!(open_agent_thread(&Ring(vec![]), "prj_a", "ch_1", "th_1", AgentThreadPart::Session("4"), &sealed).unwrap_err(), SealError::UnknownEpoch);
        assert_eq!(open_agent_thread(&Ring(vec![ProjectKey::new(6, [14; 32])]), "prj_a", "ch_1", "th_1", AgentThreadPart::Session("4"), &sealed).unwrap_err(), SealError::UnknownEpoch);
        let mut moved = sealed.clone();
        moved[11] = 8;
        assert_eq!(open_agent_thread(&Ring(vec![key.clone()]), "prj_a", "ch_1", "th_1", AgentThreadPart::Session("4"), &moved).unwrap_err(), SealError::UnknownEpoch);
        let newer = ProjectKey::new(8, [15; 32]);
        assert_eq!(open_agent_thread(&Ring(vec![key, newer]), "prj_a", "ch_1", "th_1", AgentThreadPart::Session("4"), &moved).unwrap_err(), SealError::Damaged);
    }

    #[test]
    fn a_blob_opens_only_where_it_was_sealed() {
        let key = ProjectKey::new(4, [7; 32]);
        let ring = Ring(vec![key.clone()]);
        let sealed = seal_blob(&key, "misty memory", "p1", b"agent/person/slot", b"hello").unwrap();
        assert_eq!(&sealed[..4], BLOB_MAGIC);
        assert_eq!(u64::from_be_bytes(sealed[4..12].try_into().unwrap()), 4);
        assert_eq!(open_blob(&ring, "misty memory", "p1", b"agent/person/slot", &sealed).unwrap().as_slice(), b"hello");
        assert_eq!(open_blob(&ring, "misty memory", "p1", b"agent/person/other", &sealed).unwrap_err(), SealError::Damaged);
        assert_eq!(open_blob(&ring, "misty memory", "p2", b"agent/person/slot", &sealed).unwrap_err(), SealError::Damaged);
        assert_eq!(open_blob(&ring, "misty live", "p1", b"agent/person/slot", &sealed).unwrap_err(), SealError::Damaged);
        let mut tampered = sealed.clone();
        *tampered.last_mut().unwrap() ^= 1;
        assert_eq!(open_blob(&ring, "misty memory", "p1", b"agent/person/slot", &tampered).unwrap_err(), SealError::Damaged);
        let mut moved = sealed.clone();
        moved[11] = 5;
        assert_eq!(open_blob(&ring, "misty memory", "p1", b"agent/person/slot", &moved).unwrap_err(), SealError::UnknownEpoch);
        assert_eq!(open_blob(&Ring(vec![]), "misty memory", "p1", b"agent/person/slot", &sealed).unwrap_err(), SealError::UnknownEpoch);
    }
}
