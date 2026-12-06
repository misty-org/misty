use sha2::{Digest, Sha256};

pub const UPDATE_DOMAIN: &str = "misty.project.branch-update.v1";
pub const APPROVAL_DOMAIN: &str = "misty.project.approval.v1";
pub const HASH_SIZE: usize = 32;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Approval {
    pub project_id: String,
    pub target_branch: String,
    pub source_branch: String,
    pub source_hash: Vec<u8>,
    pub user_id: String,
    pub device_id: String,
    pub created_ms: u64,
    pub signature: Vec<u8>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Update {
    pub project_id: String,
    pub branch: String,
    pub seq: u64,
    pub prev: Vec<u8>,
    pub target: Vec<u8>,
    pub packs: Vec<Vec<u8>>,
    pub source_branch: String,
    pub source_hash: Vec<u8>,
    pub user_id: String,
    pub device_id: String,
    pub created_ms: u64,
    pub approvals: Vec<Approval>,
    pub signature: Vec<u8>,
}

#[derive(Default)]
struct Writer(Vec<u8>);

impl Writer {
    fn bytes(&mut self, value: &[u8]) {
        self.0.extend_from_slice(&(value.len() as u32).to_be_bytes());
        self.0.extend_from_slice(value);
    }
    fn text(&mut self, value: &str) {
        self.bytes(value.as_bytes());
    }
    fn u64(&mut self, value: u64) {
        self.0.extend_from_slice(&value.to_be_bytes());
    }
    fn count(&mut self, value: usize) {
        self.0.extend_from_slice(&(value as u32).to_be_bytes());
    }
}

struct Reader<'a> {
    rest: &'a [u8],
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        if self.rest.len() < n {
            return None;
        }
        let (head, tail) = self.rest.split_at(n);
        self.rest = tail;
        Some(head)
    }
    fn u32(&mut self) -> Option<usize> {
        Some(u32::from_be_bytes(self.take(4)?.try_into().ok()?) as usize)
    }
    fn bytes(&mut self) -> Option<Vec<u8>> {
        let n = self.u32()?;
        Some(self.take(n)?.to_vec())
    }
    fn text(&mut self) -> Option<String> {
        String::from_utf8(self.bytes()?).ok()
    }
    fn u64(&mut self) -> Option<u64> {
        Some(u64::from_be_bytes(self.take(8)?.try_into().ok()?))
    }
}

impl Approval {
    pub fn signed_bytes(&self) -> Vec<u8> {
        let mut w = Writer::default();
        w.text(APPROVAL_DOMAIN);
        w.text(&self.project_id);
        w.text(&self.target_branch);
        w.text(&self.source_branch);
        w.bytes(&self.source_hash);
        w.text(&self.user_id);
        w.text(&self.device_id);
        w.u64(self.created_ms);
        w.0
    }

    pub fn decode(raw: &[u8], signature: Vec<u8>) -> Option<Self> {
        let mut r = Reader { rest: raw };
        if r.text()? != APPROVAL_DOMAIN {
            return None;
        }
        let approval = Self {
            project_id: r.text()?,
            target_branch: r.text()?,
            source_branch: r.text()?,
            source_hash: r.bytes()?,
            user_id: r.text()?,
            device_id: r.text()?,
            created_ms: r.u64()?,
            signature,
        };
        r.rest.is_empty().then_some(approval)
    }
}

impl Update {
    pub fn signed_bytes(&self) -> Vec<u8> {
        let mut w = Writer::default();
        w.text(UPDATE_DOMAIN);
        w.text(&self.project_id);
        w.text(&self.branch);
        w.u64(self.seq);
        w.bytes(&self.prev);
        w.bytes(&self.target);
        w.count(self.packs.len());
        for pack in &self.packs {
            w.bytes(pack);
        }
        w.text(&self.source_branch);
        w.bytes(&self.source_hash);
        w.text(&self.user_id);
        w.text(&self.device_id);
        w.u64(self.created_ms);
        w.count(self.approvals.len());
        for approval in &self.approvals {
            w.bytes(&approval.signed_bytes());
            w.bytes(&approval.signature);
        }
        w.0
    }

    pub fn hash(&self) -> Vec<u8> {
        Sha256::digest(self.signed_bytes()).to_vec()
    }

    pub fn decode(record: &[u8], signature: &[u8]) -> Option<Self> {
        let mut r = Reader { rest: record };
        if r.text()? != UPDATE_DOMAIN {
            return None;
        }
        let project_id = r.text()?;
        let branch = r.text()?;
        let seq = r.u64()?;
        let prev = r.bytes()?;
        let target = r.bytes()?;
        let pack_count = r.u32()?;
        if pack_count > 64 {
            return None;
        }
        let mut packs = Vec::with_capacity(pack_count);
        for _ in 0..pack_count {
            packs.push(r.bytes()?);
        }
        let source_branch = r.text()?;
        let source_hash = r.bytes()?;
        let user_id = r.text()?;
        let device_id = r.text()?;
        let created_ms = r.u64()?;
        let approval_count = r.u32()?;
        if approval_count > 32 {
            return None;
        }
        let mut approvals = Vec::with_capacity(approval_count);
        for _ in 0..approval_count {
            let raw = r.bytes()?;
            approvals.push(Approval::decode(&raw, r.bytes()?)?);
        }
        if !r.rest.is_empty() {
            return None;
        }
        let update = Self {
            project_id,
            branch,
            seq,
            prev,
            target,
            packs,
            source_branch,
            source_hash,
            user_id,
            device_id,
            created_ms,
            approvals,
            signature: signature.to_vec(),
        };
        (update.signed_bytes() == record).then_some(update)
    }
}

pub fn valid_branch_name(name: &str) -> bool {
    if name == crate::known_names::DEFAULT_BRANCH {
        return true;
    }
    if name.is_empty() || name.len() > 200 {
        return false;
    }
    let Some((owner, rest)) = name.split_once('/') else {
        return false;
    };
    if !valid_username(owner) || rest.is_empty() {
        return false;
    }
    rest.split('/').all(|part| {
        !part.is_empty()
            && !part.starts_with('.')
            && !part.starts_with('-')
            && !part.ends_with(".lock")
            && !part.ends_with('.')
            && !part.contains("..")
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "_-.".contains(c))
    })
}

pub fn valid_username(value: &str) -> bool {
    (3..=30).contains(&value.len())
        && value
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

pub fn branch_owner(name: &str) -> Option<&str> {
    (name != crate::known_names::DEFAULT_BRANCH).then(|| name.split_once('/').map(|(owner, _)| owner))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    fn vector() -> Update {
        Update {
            project_id: "prj_vector".into(),
            branch: "matt/login".into(),
            seq: 2,
            prev: vec![1; 32],
            target: b"ciphertext".to_vec(),
            packs: vec![vec![2; 32]],
            user_id: "usr_matt".into(),
            device_id: "dev_one".into(),
            created_ms: 1_765_000_000_000,
            ..Update::default()
        }
    }

    #[test]
    fn matches_the_servers_encoding() {
        assert_eq!(
            hex::encode(vector().hash()),
            "7af9b362049932df0f679f3e5a2b63daf8a9e565bba92bff20157396d2e8ec0f"
        );
        let key = SigningKey::from_bytes(&[7; 32]);
        assert_eq!(
            hex::encode(key.sign(&vector().signed_bytes()).to_bytes()),
            "cdb80748d9c0df33dc493a60d788a1cb57e3dda54d4fb2bcd723d72d4174b59c7b4d7aa0587a85ef14924a894c8dbf410d1c679472662aefec7ebe7d71158c07"
        );
    }

    #[test]
    fn decodes_what_it_encodes_and_nothing_else() {
        let update = vector();
        let bytes = update.signed_bytes();
        let decoded = Update::decode(&bytes, &[0; 64]).unwrap();
        assert_eq!(decoded.hash(), update.hash());
        assert!(Update::decode(&bytes[..bytes.len() - 1], &[0; 64]).is_none());
        let mut longer = bytes.clone();
        longer.push(0);
        assert!(Update::decode(&longer, &[0; 64]).is_none());
    }

    #[test]
    fn branch_names_follow_the_servers_rules() {
        for ok in [crate::known_names::DEFAULT_BRANCH, "matt/login", "matt/b2/fix-1", "ana_b/v1.2"] {
            assert!(valid_branch_name(ok), "{ok}");
        }
        for bad in [
            "", "matt", "matt/", "Matt/x", "ma/x", "matt/../x", "matt/.hidden", "matt/x.lock", "matt//x",
            "matt/x y", "matt/-x",
        ] {
            assert!(!valid_branch_name(bad), "{bad}");
        }
        assert_eq!(branch_owner("matt/login"), Some("matt"));
        assert_eq!(branch_owner(crate::known_names::DEFAULT_BRANCH), None);
    }
}
