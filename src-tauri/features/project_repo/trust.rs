use std::collections::{BTreeMap, BTreeSet};

use ed25519_dalek::{Signature, VerifyingKey};

pub const CERTIFICATE_DOMAIN: &str = "misty.device.certificate.v1";
pub const SIGNER_SELF: &str = "self";
pub const SIGNER_DEVICE: &str = "device";
pub const SIGNER_RECOVERY: &str = "recovery";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Certificate {
    pub user_id: String,
    pub device_id: String,
    pub public_key: [u8; 32],
    pub signer_kind: String,
    pub signer_id: String,
    pub created_ms: u64,
}

fn push(buf: &mut Vec<u8>, part: &[u8]) {
    buf.extend_from_slice(&(part.len() as u32).to_be_bytes());
    buf.extend_from_slice(part);
}

impl Certificate {
    pub fn bytes(&self) -> Vec<u8> {
        let mut buf = Vec::new();
        push(&mut buf, CERTIFICATE_DOMAIN.as_bytes());
        push(&mut buf, self.user_id.as_bytes());
        push(&mut buf, self.device_id.as_bytes());
        push(&mut buf, &self.public_key);
        push(&mut buf, self.signer_kind.as_bytes());
        push(&mut buf, self.signer_id.as_bytes());
        buf.extend_from_slice(&self.created_ms.to_be_bytes());
        buf
    }

    pub fn decode(raw: &[u8]) -> Option<Self> {
        let mut rest = raw;
        let mut field = || -> Option<Vec<u8>> {
            let n = u32::from_be_bytes(rest.get(..4)?.try_into().ok()?) as usize;
            rest = rest.get(4..)?;
            if n > 128 {
                return None;
            }
            let out = rest.get(..n)?.to_vec();
            rest = rest.get(n..)?;
            Some(out)
        };
        let domain = field()?;
        let user = field()?;
        let device = field()?;
        let key = field()?;
        let kind = field()?;
        let signer = field()?;
        if domain != CERTIFICATE_DOMAIN.as_bytes() || rest.len() != 8 {
            return None;
        }
        let cert = Self {
            user_id: String::from_utf8(user).ok()?,
            device_id: String::from_utf8(device).ok()?,
            public_key: key.try_into().ok()?,
            signer_kind: String::from_utf8(kind).ok()?,
            signer_id: String::from_utf8(signer).ok()?,
            created_ms: u64::from_be_bytes(rest.try_into().ok()?),
        };
        (cert.bytes() == raw).then_some(cert)
    }
}

pub fn verify(key: &[u8], message: &[u8], signature: &[u8]) -> bool {
    let (Ok(key), Ok(signature)) = (<[u8; 32]>::try_from(key), <[u8; 64]>::try_from(signature)) else {
        return false;
    };
    let Ok(key) = VerifyingKey::from_bytes(&key) else {
        return false;
    };
    key.verify_strict(message, &Signature::from_bytes(&signature)).is_ok()
}

#[derive(Clone, Debug)]
pub struct RosterDevice {
    pub user_id: String,
    pub device_id: String,
    pub public_key: [u8; 32],
    pub certificate: Vec<u8>,
    pub signature: Vec<u8>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pins {
    pub trusted: BTreeMap<String, BTreeSet<[u8; 32]>>,
    pub recovery: BTreeMap<String, [u8; 32]>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Verdict {
    pub trusted: Vec<(String, String, [u8; 32])>,
    pub refused: Vec<(String, String)>,
    pub pins_changed: bool,
}

pub fn judge(roster: &[RosterDevice], recovery: &BTreeMap<String, [u8; 32]>, pins: &mut Pins) -> Verdict {
    let mut verdict = Verdict::default();
    let mut users: BTreeMap<&str, Vec<&RosterDevice>> = BTreeMap::new();
    for device in roster {
        users.entry(device.user_id.as_str()).or_default().push(device);
    }
    for (user, devices) in users {
        let mut certs: Vec<(&RosterDevice, Certificate)> = Vec::new();
        for device in &devices {
            match Certificate::decode(&device.certificate) {
                Some(cert) if cert.user_id == user && cert.device_id == device.device_id && cert.public_key == device.public_key => {
                    certs.push((device, cert));
                }
                _ => verdict.refused.push((user.to_owned(), device.device_id.clone())),
            }
        }
        if let Some(key) = recovery.get(user) {
            match pins.recovery.get(user) {
                Some(pinned) if pinned != key => {}
                Some(_) => {}
                None => {
                    pins.recovery.insert(user.to_owned(), *key);
                    verdict.pins_changed = true;
                }
            }
        }
        let first_meeting = !pins.trusted.contains_key(user);
        let mut trusted = pins.trusted.get(user).cloned().unwrap_or_default();
        let mut accepted: BTreeSet<String> = BTreeSet::new();
        loop {
            let mut progress = false;
            for (device, cert) in &certs {
                if accepted.contains(&device.device_id) {
                    continue;
                }
                let signer: Option<[u8; 32]> = match cert.signer_kind.as_str() {
                    SIGNER_SELF if first_meeting && trusted.is_empty() => Some(cert.public_key),
                    SIGNER_SELF => trusted.contains(&cert.public_key).then_some(cert.public_key),
                    SIGNER_DEVICE => certs
                        .iter()
                        .find(|(other, _)| other.device_id == cert.signer_id && trusted.contains(&other.public_key))
                        .map(|(other, _)| other.public_key),
                    SIGNER_RECOVERY => pins.recovery.get(user).copied(),
                    _ => None,
                };
                let ok = signer.is_some_and(|key| verify(&key, &device.certificate, &device.signature))
                    || trusted.contains(&cert.public_key);
                if ok {
                    accepted.insert(device.device_id.clone());
                    if trusted.insert(cert.public_key) {
                        verdict.pins_changed = true;
                    }
                    verdict.trusted.push((user.to_owned(), device.device_id.clone(), cert.public_key));
                    progress = true;
                }
            }
            if !progress {
                break;
            }
        }
        for (device, _) in &certs {
            if !accepted.contains(&device.device_id) {
                verdict.refused.push((user.to_owned(), device.device_id.clone()));
            }
        }
        if !trusted.is_empty() {
            pins.trusted.insert(user.to_owned(), trusted);
        }
    }
    verdict
}

pub fn device_code(user_id: &str, device_id: &str, key: &[u8; 32]) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    for part in [b"misty.device.code.v1".as_slice(), user_id.as_bytes(), device_id.as_bytes(), key] {
        hasher.update((part.len() as u32).to_be_bytes());
        hasher.update(part);
    }
    let digest = hasher.finalize();
    digest
        .chunks(4)
        .take(5)
        .map(|chunk| format!("{:05}", u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]) % 100_000))
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn same_code(typed: &str, expected: &str) -> bool {
    let digits = |text: &str| text.chars().filter(char::is_ascii_digit).collect::<String>();
    let (typed, expected) = (digits(typed), digits(expected));
    typed.len() == 25 && typed == expected
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    fn cert(user: &str, device: &str, key: &SigningKey, kind: &str, signer_id: &str) -> Certificate {
        Certificate {
            user_id: user.into(),
            device_id: device.into(),
            public_key: key.verifying_key().to_bytes(),
            signer_kind: kind.into(),
            signer_id: signer_id.into(),
            created_ms: 1,
        }
    }

    fn entry(cert: &Certificate, signer: &SigningKey) -> RosterDevice {
        RosterDevice {
            user_id: cert.user_id.clone(),
            device_id: cert.device_id.clone(),
            public_key: cert.public_key,
            certificate: cert.bytes(),
            signature: signer.sign(&cert.bytes()).to_bytes().to_vec(),
        }
    }

    #[test]
    fn matches_the_servers_certificate_bytes() {
        let cert = Certificate {
            user_id: "usr_matt".into(),
            device_id: "dev_new".into(),
            public_key: [1; 32],
            signer_kind: SIGNER_DEVICE.into(),
            signer_id: "dev_old".into(),
            created_ms: 1_765_000_000_000,
        };
        assert_eq!(hex::encode(cert.bytes()), "0000001b6d697374792e6465766963652e63657274696669636174652e7631000000087573725f6d617474000000076465765f6e657700000020010101010101010101010101010101010101010101010101010101010101010100000006646576696365000000076465765f6f6c640000019af232b200");
        let key = SigningKey::from_bytes(&[7; 32]);
        assert_eq!(hex::encode(key.sign(&cert.bytes()).to_bytes()), "2c6266eb8251a1810769282cce4ecfd6a00b8addb926d9d1a3cab11fb8067a421f2ff9f74fbec569cd40449443e7a252db24222d457b2be7d57bc2d9fbd1f100");
        assert_eq!(Certificate::decode(&cert.bytes()), Some(cert));
    }

    #[test]
    fn devices_chain_back_to_a_pinned_key_and_forgeries_are_refused() {
        let first = SigningKey::from_bytes(&[1; 32]);
        let second = SigningKey::from_bytes(&[2; 32]);
        let forged = SigningKey::from_bytes(&[9; 32]);
        let root = cert("usr_ana", "dev_a", &first, SIGNER_SELF, "");
        let child = cert("usr_ana", "dev_b", &second, SIGNER_DEVICE, "dev_a");
        let mut pins = Pins::default();
        let verdict = judge(&[entry(&child, &first), entry(&root, &first)], &BTreeMap::new(), &mut pins);
        assert_eq!(verdict.trusted.len(), 2);
        assert!(verdict.refused.is_empty());

        let impostor = cert("usr_ana", "dev_x", &forged, SIGNER_SELF, "");
        let verdict = judge(&[entry(&root, &first), entry(&impostor, &forged)], &BTreeMap::new(), &mut pins);
        assert_eq!(verdict.refused, vec![("usr_ana".to_owned(), "dev_x".to_owned())]);

        let lying = cert("usr_ana", "dev_y", &forged, SIGNER_DEVICE, "dev_a");
        let verdict = judge(&[entry(&root, &first), entry(&lying, &forged)], &BTreeMap::new(), &mut pins);
        assert!(verdict.refused.contains(&("usr_ana".to_owned(), "dev_y".to_owned())));

        let mut fresh = Pins::default();
        let swapped = RosterDevice { public_key: forged.verifying_key().to_bytes(), ..entry(&root, &first) };
        assert!(!judge(&[swapped], &BTreeMap::new(), &mut fresh).refused.is_empty());
    }

    #[test]
    fn the_recovery_key_confirms_a_device_once_pinned() {
        let recovery = SigningKey::from_bytes(&[5; 32]);
        let phone = SigningKey::from_bytes(&[6; 32]);
        let recovered = cert("usr_bob", "dev_new", &phone, SIGNER_RECOVERY, "");
        let keys: BTreeMap<String, [u8; 32]> = [("usr_bob".to_owned(), recovery.verifying_key().to_bytes())].into();
        let mut pins = Pins::default();
        assert_eq!(judge(&[entry(&recovered, &recovery)], &keys, &mut pins).trusted.len(), 1);
        let other: BTreeMap<String, [u8; 32]> = [("usr_bob".to_owned(), phone.verifying_key().to_bytes())].into();
        let again = cert("usr_bob", "dev_newer", &SigningKey::from_bytes(&[8; 32]), SIGNER_RECOVERY, "");
        let verdict = judge(&[entry(&again, &phone)], &other, &mut pins);
        assert!(!verdict.refused.is_empty(), "a recovery key swapped by the server was trusted");
    }

    #[test]
    fn a_device_code_names_one_key_of_one_device() {
        let code = device_code("u1", "dev_a", &[3; 32]);
        assert_eq!(code.len(), 29);
        assert_eq!(code, device_code("u1", "dev_a", &[3; 32]));
        assert_ne!(code, device_code("u1", "dev_a", &[4; 32]));
        assert_ne!(code, device_code("u1", "dev_b", &[3; 32]));
        assert_ne!(code, device_code("u2", "dev_a", &[3; 32]));
        assert!(same_code(&code.replace(' ', "-"), &code));
        assert!(!same_code(&code[..20], &code));
        assert!(!same_code("", ""));
    }
}
