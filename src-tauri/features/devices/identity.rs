use base64::{engine::general_purpose::STANDARD, Engine as _};
use ed25519_dalek::{Signer, SigningKey, Verifier, VerifyingKey};

use crate::app::error::{APIError, APIResult};
use crate::devices::key;

pub const RUN_GRANT_DOMAIN: &str = "misty.device.run-grant.v1";

const RECORD_DOMAINS: [&str; 1] = [RUN_GRANT_DOMAIN];

pub struct DeviceIdentity {
    signing: SigningKey,
}

impl DeviceIdentity {
    pub fn load(account_id: &str, local_device_id: &str) -> APIResult<Self> {
        let seed = key::load_or_create(account_id, local_device_id)?;
        Ok(Self {
            signing: SigningKey::from_bytes(&seed),
        })
    }

    #[cfg(test)]
    pub fn from_bytes(seed: [u8; 32]) -> Self {
        Self {
            signing: SigningKey::from_bytes(&seed),
        }
    }

    pub fn public_key(&self) -> String {
        STANDARD.encode(self.signing.verifying_key().as_bytes())
    }

    pub fn sign_record(&self, payload: &[u8]) -> APIResult<String> {
        let allowed = RECORD_DOMAINS
            .iter()
            .any(|domain| payload.starts_with(format!("[\"{domain}\",").as_bytes()));
        if !allowed || payload.len() > 65536 {
            return Err(APIError::Message(
                "This device does not sign that record.".to_owned(),
            ));
        }
        Ok(STANDARD.encode(self.signing.sign(payload).to_bytes()))
    }
}

const BINARY_DOMAINS: [&str; 2] = [
    crate::project_repo::record::UPDATE_DOMAIN,
    crate::project_repo::record::APPROVAL_DOMAIN,
];

impl DeviceIdentity {
    pub fn public_key_bytes(&self) -> [u8; 32] {
        self.signing.verifying_key().to_bytes()
    }

    pub fn sign_project_record(&self, payload: &[u8]) -> APIResult<Vec<u8>> {
        let allowed = BINARY_DOMAINS.iter().any(|domain| {
            let mut prefix = (domain.len() as u32).to_be_bytes().to_vec();
            prefix.extend_from_slice(domain.as_bytes());
            payload.starts_with(&prefix)
        });
        if !allowed || payload.len() > 65536 {
            return Err(APIError::Message(
                "This device does not sign that record.".to_owned(),
            ));
        }
        Ok(self.signing.sign(payload).to_bytes().to_vec())
    }
}

pub fn verify_device_signature(public_key: &str, payload: &[u8], signature: &str) -> bool {
    let (Ok(key), Ok(signature)) = (STANDARD.decode(public_key), STANDARD.decode(signature)) else {
        return false;
    };
    let (Ok(key), Ok(signature)) = (<[u8; 32]>::try_from(key), <[u8; 64]>::try_from(signature))
    else {
        return false;
    };
    let Ok(key) = VerifyingKey::from_bytes(&key) else {
        return false;
    };
    key.verify(payload, &ed25519_dalek::Signature::from_bytes(&signature))
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signs_only_allowed_record_domains() {
        let identity = DeviceIdentity {
            signing: SigningKey::from_bytes(&[3; 32]),
        };
        let grant = serde_json::to_vec(&(RUN_GRANT_DOMAIN, "acct", 1)).unwrap();
        let signature = identity.sign_record(&grant).unwrap();
        assert!(verify_device_signature(
            &identity.public_key(),
            &grant,
            &signature
        ));
        for domain in [
            "misty.device.grant.v2",
            "misty.device.list.v1",
            "misty.device.admission.v1",
            "misty.device.register.v1",
            "misty.device.policy.v1",
            "misty.sync.device.v1",
        ] {
            let payload = serde_json::to_vec(&(domain, "acct")).unwrap();
            assert!(identity.sign_record(&payload).is_err());
        }
    }

    #[test]
    fn signs_project_records_and_nothing_dressed_as_one() {
        let identity = DeviceIdentity {
            signing: SigningKey::from_bytes(&[3; 32]),
        };
        let update = crate::project_repo::record::Update {
            project_id: "prj_a".into(),
            branch: "matt/x".into(),
            seq: 1,
            ..Default::default()
        };
        assert!(identity.sign_project_record(&update.signed_bytes()).is_ok());
        let grant = serde_json::to_vec(&(RUN_GRANT_DOMAIN, "acct", 1)).unwrap();
        assert!(identity.sign_project_record(&grant).is_err());
        assert!(identity
            .sign_project_record(b"misty.project.branch-update.v1")
            .is_err());
    }
}
