use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use p256::ecdsa::{
    signature::{Signer, Verifier},
    Signature, VerifyingKey,
};
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::auth::{HostProofError, KeyError, ProofKey, PublicKey};

pub const SIGNED_RECORD_TYPE: &str = "misty-record+jwt";
pub const SIGNED_RECORD_MAX_BYTES: usize = 8192;

pub const DOMAIN_DEVICE_CONFIRM: &str = "misty.device.confirm.v1";
pub const DOMAIN_DEVICE_REVOKE: &str = "misty.device.revoke.v1";
pub const DOMAIN_BOT_CARD: &str = "misty.bot.card.v1";
pub const DOMAIN_AUTOMATION_SCRIPT: &str = "misty.bot.automation.script.v1";
pub const DOMAIN_TURN_TAINT: &str = "misty.bot.taint.v1";
pub const DOMAIN_APPROVAL_ANSWER: &str = "misty.bot.approval.v1";
pub const DOMAIN_PERMISSIONS: &str = "misty.permissions.v1";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedSignedRecord {
    pub domain: String,
    pub payload_hash: String,
    pub version: i64,
    pub jkt: String,
    pub issued_at: u64,
}

pub fn payload_hash(payload: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(payload))
}

impl PublicKey {
    pub fn sign_record_with(
        &self,
        domain: &str,
        payload: &[u8],
        version: i64,
        issued_at: u64,
        sign: impl FnOnce(&[u8]) -> Result<[u8; 64], KeyError>,
    ) -> Result<String, KeyError> {
        if domain.trim().is_empty() {
            return Err(KeyError::Damaged);
        }
        let header = json!({
            "typ": SIGNED_RECORD_TYPE,
            "alg": "ES256",
            "jwk": self.jwk,
        });
        let mut claims = json!({
            "iat": issued_at,
            "dom": domain,
            "psh": payload_hash(payload),
        });
        if version > 0 {
            claims["ver"] = json!(version);
        }
        let signed = format!(
            "{}.{}",
            URL_SAFE_NO_PAD.encode(header.to_string()),
            URL_SAFE_NO_PAD.encode(claims.to_string())
        );
        let signature = sign(signed.as_bytes())?;
        Ok(format!("{signed}.{}", URL_SAFE_NO_PAD.encode(signature)))
    }
}

impl ProofKey {
    pub fn sign_record(
        &self,
        domain: &str,
        payload: &[u8],
        version: i64,
        issued_at: u64,
    ) -> Result<String, KeyError> {
        self.public
            .sign_record_with(domain, payload, version, issued_at, |signed| {
                let signature: Signature = self.signing.sign(signed);
                let mut raw = [0u8; 64];
                raw.copy_from_slice(&signature.to_bytes());
                Ok(raw)
            })
    }
}

/// Verifies a long-lived domain-separated JWS record (no 15-day expiry).
/// Used for signed Bot cards, device confirmations, device revocations, script approvals,
/// turn taint marks, and approval answers.
pub fn verify_signed_record(
    raw: &str,
    expected_domain: &str,
    payload: &[u8],
    expected_jkt: &str,
) -> Result<VerifiedSignedRecord, HostProofError> {
    let raw = raw.trim();
    if raw.is_empty()
        || raw.len() > SIGNED_RECORD_MAX_BYTES
        || expected_domain.trim().is_empty()
        || expected_jkt.is_empty()
    {
        return Err(HostProofError::Invalid);
    }
    let mut parts = raw.split('.');
    let (Some(header_b64), Some(claims_b64), Some(sig_b64), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(HostProofError::Invalid);
    };
    let header_bytes = URL_SAFE_NO_PAD
        .decode(header_b64)
        .map_err(|_| HostProofError::Invalid)?;
    let header: serde_json::Value =
        serde_json::from_slice(&header_bytes).map_err(|_| HostProofError::Invalid)?;
    if header.get("typ").and_then(|v| v.as_str()) != Some(SIGNED_RECORD_TYPE)
        || header.get("alg").and_then(|v| v.as_str()) != Some("ES256")
    {
        return Err(HostProofError::Invalid);
    }
    let jwk = header.get("jwk").ok_or(HostProofError::Invalid)?;
    if jwk.get("kty").and_then(|v| v.as_str()) != Some("EC")
        || jwk.get("crv").and_then(|v| v.as_str()) != Some("P-256")
        || jwk.get("d").is_some()
    {
        return Err(HostProofError::Invalid);
    }
    let x = URL_SAFE_NO_PAD
        .decode(
            jwk.get("x")
                .and_then(|v| v.as_str())
                .ok_or(HostProofError::Invalid)?,
        )
        .map_err(|_| HostProofError::Invalid)?;
    let y = URL_SAFE_NO_PAD
        .decode(
            jwk.get("y")
                .and_then(|v| v.as_str())
                .ok_or(HostProofError::Invalid)?,
        )
        .map_err(|_| HostProofError::Invalid)?;
    if x.len() != 32 || y.len() != 32 {
        return Err(HostProofError::Invalid);
    }
    let mut sec1 = [0u8; 65];
    sec1[0] = 0x04;
    sec1[1..33].copy_from_slice(&x);
    sec1[33..65].copy_from_slice(&y);
    let verifying = VerifyingKey::from_sec1_bytes(&sec1).map_err(|_| HostProofError::Invalid)?;
    let public = PublicKey::of(&verifying).map_err(|_| HostProofError::Invalid)?;
    if public.thumbprint() != expected_jkt {
        return Err(HostProofError::Invalid);
    }
    let sig_bytes = URL_SAFE_NO_PAD
        .decode(sig_b64)
        .map_err(|_| HostProofError::Invalid)?;
    let signature = Signature::from_slice(&sig_bytes).map_err(|_| HostProofError::Invalid)?;
    let signing_input = format!("{header_b64}.{claims_b64}");
    verifying
        .verify(signing_input.as_bytes(), &signature)
        .map_err(|_| HostProofError::Invalid)?;

    let claims_bytes = URL_SAFE_NO_PAD
        .decode(claims_b64)
        .map_err(|_| HostProofError::Invalid)?;
    let claims: serde_json::Value =
        serde_json::from_slice(&claims_bytes).map_err(|_| HostProofError::Invalid)?;
    let domain = claims
        .get("dom")
        .and_then(|v| v.as_str())
        .ok_or(HostProofError::Invalid)?;
    if domain != expected_domain {
        return Err(HostProofError::Invalid);
    }
    let hash = claims
        .get("psh")
        .and_then(|v| v.as_str())
        .ok_or(HostProofError::Invalid)?;
    if hash != payload_hash(payload) {
        return Err(HostProofError::Invalid);
    }
    let issued_at = claims
        .get("iat")
        .and_then(|v| v.as_u64())
        .ok_or(HostProofError::Invalid)?;
    let version = claims.get("ver").and_then(|v| v.as_i64()).unwrap_or(0);
    Ok(VerifiedSignedRecord {
        domain: domain.to_owned(),
        payload_hash: hash.to_owned(),
        version,
        jkt: public.thumbprint().to_owned(),
        issued_at,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signed_record_round_trips_and_rejects_tampering() {
        let key = ProofKey::generate().unwrap();
        let payload = br#"{"bot_id":"bot_1","card_version":4,"mode":"ask"}"#;
        let token = key
            .sign_record(DOMAIN_BOT_CARD, payload, 4, 1_790_000_000)
            .unwrap();
        let verified =
            verify_signed_record(&token, DOMAIN_BOT_CARD, payload, key.thumbprint()).unwrap();
        assert_eq!(verified.version, 4);
        assert_eq!(verified.domain, DOMAIN_BOT_CARD);
        assert_eq!(verified.jkt, key.thumbprint());

        assert!(verify_signed_record(
            &token,
            DOMAIN_BOT_CARD,
            br#"{"bot_id":"bot_1","card_version":4,"mode":"bypass"}"#,
            key.thumbprint()
        )
        .is_err());
        assert!(
            verify_signed_record(&token, DOMAIN_DEVICE_CONFIRM, payload, key.thumbprint()).is_err()
        );
        let other = ProofKey::generate().unwrap();
        assert!(
            verify_signed_record(&token, DOMAIN_BOT_CARD, payload, other.thumbprint()).is_err()
        );
    }
}
