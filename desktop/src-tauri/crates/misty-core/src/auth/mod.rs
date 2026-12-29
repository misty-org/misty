use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use p256::ecdsa::{
    signature::{Signer, Verifier},
    Signature, SigningKey, VerifyingKey,
};
use serde_json::json;
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

pub mod signed_record;
pub use signed_record::{
    payload_hash, verify_signed_record, VerifiedSignedRecord, DOMAIN_APPROVAL_ANSWER,
    DOMAIN_AUTOMATION_SCRIPT, DOMAIN_BOT_CARD, DOMAIN_DEVICE_CONFIRM, DOMAIN_DEVICE_REVOKE,
    DOMAIN_PERMISSIONS, DOMAIN_TURN_TAINT, SIGNED_RECORD_MAX_BYTES, SIGNED_RECORD_TYPE,
};

pub const SCHEME: &str = "DPoP";
pub const HEADER: &str = "DPoP";
pub const NONCE_HEADER: &str = "DPoP-Nonce";
pub const HOST_PROOF_TYPE: &str = "misty-host+jwt";
pub const HOST_PROOF_MAX_BYTES: usize = 2048;
pub const HOST_PROOF_MAX_AGE_SECS: u64 = 60;

#[derive(Debug, PartialEq, Eq)]
pub enum KeyError {
    Damaged,
    NoRandomness,
}

impl std::fmt::Display for KeyError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Damaged => "This device's sign-in key is damaged.",
            Self::NoRandomness => "This device couldn't make a sign-in key.",
        })
    }
}

impl std::error::Error for KeyError {}

pub struct ProofKey {
    signing: SigningKey,
    public: PublicKey,
}

pub struct PublicKey {
    jwk: serde_json::Value,
    thumbprint: String,
}

impl PublicKey {
    pub fn from_sec1(point: &[u8]) -> Result<Self, KeyError> {
        let key = VerifyingKey::from_sec1_bytes(point).map_err(|_| KeyError::Damaged)?;
        Self::of(&key)
    }

    fn of(key: &VerifyingKey) -> Result<Self, KeyError> {
        let point = key.to_encoded_point(false);
        let (Some(x), Some(y)) = (point.x(), point.y()) else {
            return Err(KeyError::Damaged);
        };
        let (x, y) = (URL_SAFE_NO_PAD.encode(x), URL_SAFE_NO_PAD.encode(y));
        let canonical = format!(r#"{{"crv":"P-256","kty":"EC","x":"{x}","y":"{y}"}}"#);
        let thumbprint = URL_SAFE_NO_PAD.encode(Sha256::digest(canonical.as_bytes()));
        Ok(Self {
            jwk: json!({ "kty": "EC", "crv": "P-256", "x": x, "y": y }),
            thumbprint,
        })
    }

    pub fn thumbprint(&self) -> &str {
        &self.thumbprint
    }

    pub fn jwk(&self) -> &serde_json::Value {
        &self.jwk
    }

    pub fn proof(
        &self,
        request: &Request<'_>,
        sign: impl FnOnce(&[u8]) -> Result<[u8; 64], KeyError>,
    ) -> Result<String, KeyError> {
        let mut id = [0u8; 24];
        getrandom::fill(&mut id).map_err(|_| KeyError::NoRandomness)?;
        let header = json!({ "typ": "dpop+jwt", "alg": "ES256", "jwk": self.jwk });
        let mut claims = json!({
            "jti": URL_SAFE_NO_PAD.encode(id),
            "htm": request.method.to_ascii_uppercase(),
            "htu": target(request.url),
            "iat": request.issued_at,
        });
        if let Some(token) = request.access_token {
            claims["ath"] = json!(token_hash(token));
        }
        if let Some(nonce) = request.nonce.filter(|nonce| !nonce.is_empty()) {
            claims["nonce"] = json!(nonce);
        }
        let signed = format!(
            "{}.{}",
            URL_SAFE_NO_PAD.encode(header.to_string()),
            URL_SAFE_NO_PAD.encode(claims.to_string())
        );
        let signature = sign(signed.as_bytes())?;
        Ok(format!("{signed}.{}", URL_SAFE_NO_PAD.encode(signature)))
    }

    pub fn host_proof(
        &self,
        request: &HostRequest<'_>,
        sign: impl FnOnce(&[u8]) -> Result<[u8; 64], KeyError>,
    ) -> Result<String, KeyError> {
        let mut id = [0u8; 24];
        getrandom::fill(&mut id).map_err(|_| KeyError::NoRandomness)?;
        let header = json!({ "typ": HOST_PROOF_TYPE, "alg": "ES256", "jwk": self.jwk });
        let claims = json!({
            "jti": URL_SAFE_NO_PAD.encode(id),
            "iat": request.issued_at,
            "rid": request.request_id,
            "dev": request.target_device_id,
            "op": request.op,
            "ash": host_args_hash(request.args),
        });
        let signed = format!(
            "{}.{}",
            URL_SAFE_NO_PAD.encode(header.to_string()),
            URL_SAFE_NO_PAD.encode(claims.to_string())
        );
        let signature = sign(signed.as_bytes())?;
        Ok(format!("{signed}.{}", URL_SAFE_NO_PAD.encode(signature)))
    }
}

pub struct HostRequest<'a> {
    pub request_id: &'a str,
    pub target_device_id: &'a str,
    pub op: &'a str,
    pub args: &'a [u8],
    pub issued_at: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub struct VerifiedHostProof {
    pub jkt: String,
    pub jti: String,
    pub issued_at: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum HostProofError {
    Invalid,
}

impl std::fmt::Display for HostProofError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("The request's proof is not valid.")
    }
}

impl std::error::Error for HostProofError {}

pub struct Request<'a> {
    pub method: &'a str,
    pub url: &'a str,
    pub access_token: Option<&'a str>,
    pub nonce: Option<&'a str>,
    pub issued_at: u64,
}

impl ProofKey {
    pub fn generate() -> Result<Self, KeyError> {
        for _ in 0..8 {
            let mut secret = Zeroizing::new([0u8; 32]);
            getrandom::fill(secret.as_mut()).map_err(|_| KeyError::NoRandomness)?;
            if let Ok(key) = Self::from_secret(secret.as_ref()) {
                return Ok(key);
            }
        }
        Err(KeyError::NoRandomness)
    }

    pub fn from_secret(secret: &[u8]) -> Result<Self, KeyError> {
        let signing = SigningKey::from_slice(secret).map_err(|_| KeyError::Damaged)?;
        let public = PublicKey::of(signing.verifying_key())?;
        Ok(Self { signing, public })
    }

    pub fn secret(&self) -> Zeroizing<Vec<u8>> {
        Zeroizing::new(self.signing.to_bytes().to_vec())
    }

    pub fn thumbprint(&self) -> &str {
        self.public.thumbprint()
    }

    pub fn jwk(&self) -> &serde_json::Value {
        self.public.jwk()
    }

    pub fn proof(&self, request: &Request<'_>) -> Result<String, KeyError> {
        self.public.proof(request, |signed| {
            let signature: Signature = self.signing.sign(signed);
            let mut raw = [0u8; 64];
            raw.copy_from_slice(&signature.to_bytes());
            Ok(raw)
        })
    }

    pub fn host_proof(&self, request: &HostRequest<'_>) -> Result<String, KeyError> {
        self.public.host_proof(request, |signed| {
            let signature: Signature = self.signing.sign(signed);
            let mut raw = [0u8; 64];
            raw.copy_from_slice(&signature.to_bytes());
            Ok(raw)
        })
    }
}

pub fn raw_signature(der: &[u8]) -> Result<[u8; 64], KeyError> {
    let rest = match der {
        [0x30, length, rest @ ..] if usize::from(*length) == rest.len() && *length < 0x80 => rest,
        _ => return Err(KeyError::Damaged),
    };
    let (r, rest) = der_integer(rest)?;
    let (s, rest) = der_integer(rest)?;
    if !rest.is_empty() {
        return Err(KeyError::Damaged);
    }
    let mut raw = [0u8; 64];
    raw[32 - r.len()..32].copy_from_slice(r);
    raw[64 - s.len()..].copy_from_slice(s);
    Ok(raw)
}

fn der_integer(bytes: &[u8]) -> Result<(&[u8], &[u8]), KeyError> {
    let [0x02, length, rest @ ..] = bytes else {
        return Err(KeyError::Damaged);
    };
    let length = usize::from(*length);
    if length == 0 || length > 33 || rest.len() < length || rest[0] & 0x80 != 0 {
        return Err(KeyError::Damaged);
    }
    let (value, rest) = rest.split_at(length);
    let value = match value {
        [0, next, ..] if next & 0x80 == 0 => return Err(KeyError::Damaged),
        [0, tail @ ..] => tail,
        value => value,
    };
    if value.len() > 32 || value.is_empty() {
        return Err(KeyError::Damaged);
    }
    Ok((value, rest))
}

pub fn token_hash(token: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(token.as_bytes()))
}

pub fn host_args_hash(args: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(args))
}

pub fn verify_host_proof(
    raw: &str,
    request: &HostRequest<'_>,
    expected_jkt: &str,
    now: u64,
) -> Result<VerifiedHostProof, HostProofError> {
    verify_queued_proof(raw, request, expected_jkt, now, HOST_PROOF_MAX_AGE_SECS)
}

/// Checks a proof that may have waited up to `max_age` seconds. The caller has to remember what it already ran.
pub fn verify_queued_proof(
    raw: &str,
    request: &HostRequest<'_>,
    expected_jkt: &str,
    now: u64,
    max_age: u64,
) -> Result<VerifiedHostProof, HostProofError> {
    let raw = raw.trim();
    if raw.is_empty() || raw.len() > HOST_PROOF_MAX_BYTES || expected_jkt.is_empty() {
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
    if header.get("typ").and_then(|v| v.as_str()) != Some(HOST_PROOF_TYPE)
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
    let x_b64 = jwk
        .get("x")
        .and_then(|v| v.as_str())
        .ok_or(HostProofError::Invalid)?;
    let y_b64 = jwk
        .get("y")
        .and_then(|v| v.as_str())
        .ok_or(HostProofError::Invalid)?;
    let x = URL_SAFE_NO_PAD
        .decode(x_b64)
        .map_err(|_| HostProofError::Invalid)?;
    let y = URL_SAFE_NO_PAD
        .decode(y_b64)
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
    let jti = claims
        .get("jti")
        .and_then(|v| v.as_str())
        .ok_or(HostProofError::Invalid)?;
    if jti.len() < 16 || jti.len() > 128 {
        return Err(HostProofError::Invalid);
    }
    let issued_at = claims
        .get("iat")
        .and_then(|v| v.as_u64())
        .ok_or(HostProofError::Invalid)?;
    if now.saturating_sub(issued_at) > max_age
        || issued_at.saturating_sub(now) > HOST_PROOF_MAX_AGE_SECS
    {
        return Err(HostProofError::Invalid);
    }
    if claims.get("rid").and_then(|v| v.as_str()) != Some(request.request_id)
        || claims.get("dev").and_then(|v| v.as_str()) != Some(request.target_device_id)
        || claims.get("op").and_then(|v| v.as_str()) != Some(request.op)
        || claims.get("ash").and_then(|v| v.as_str()) != Some(host_args_hash(request.args).as_str())
    {
        return Err(HostProofError::Invalid);
    }
    Ok(VerifiedHostProof {
        jkt: public.thumbprint().to_owned(),
        jti: jti.to_owned(),
        issued_at,
    })
}

pub fn target(url: &str) -> String {
    let cut = url.find(['?', '#']).map_or(url, |at| &url[..at]);
    cut.to_owned()
}

pub fn wants_nonce(www_authenticate: &str) -> bool {
    let lower = www_authenticate.to_ascii_lowercase();
    lower.trim_start().starts_with("dpop") && lower.contains("error=\"use_dpop_nonce\"")
}

#[cfg(test)]
mod tests {
    use super::*;
    use p256::ecdsa::{signature::Verifier, VerifyingKey};

    fn decoded(part: &str) -> serde_json::Value {
        serde_json::from_slice(&URL_SAFE_NO_PAD.decode(part).unwrap()).unwrap()
    }

    #[test]
    fn a_proof_is_a_signed_dpop_jwt_naming_the_request() {
        let key = ProofKey::generate().unwrap();
        let proof = key
            .proof(&Request {
                method: "post",
                url: "https://api.example.com:8443/v1/auth/refresh?x=1#y",
                access_token: Some("token"),
                nonce: Some("n1"),
                issued_at: 1_700_000_000,
            })
            .unwrap();
        let parts: Vec<&str> = proof.split('.').collect();
        assert_eq!(parts.len(), 3);
        let header = decoded(parts[0]);
        assert_eq!(header["typ"], "dpop+jwt");
        assert_eq!(header["alg"], "ES256");
        assert_eq!(&header["jwk"], key.jwk());
        assert!(header["jwk"].get("d").is_none());
        let claims = decoded(parts[1]);
        assert_eq!(claims["htm"], "POST");
        assert_eq!(
            claims["htu"],
            "https://api.example.com:8443/v1/auth/refresh"
        );
        assert_eq!(claims["iat"], 1_700_000_000);
        assert_eq!(claims["ath"], token_hash("token"));
        assert_eq!(claims["nonce"], "n1");
        assert!(claims["jti"].as_str().unwrap().len() >= 16);
        let signature = Signature::from_slice(&URL_SAFE_NO_PAD.decode(parts[2]).unwrap()).unwrap();
        let verifying = VerifyingKey::from(&key.signing);
        verifying
            .verify(format!("{}.{}", parts[0], parts[1]).as_bytes(), &signature)
            .unwrap();
    }

    #[test]
    fn a_sign_in_proof_names_no_token_and_each_proof_is_new() {
        let key = ProofKey::generate().unwrap();
        let request = Request {
            method: "POST",
            url: "http://127.0.0.1:8081/v1/login",
            access_token: None,
            nonce: None,
            issued_at: 5,
        };
        let one = key.proof(&request).unwrap();
        let two = key.proof(&request).unwrap();
        let claims = decoded(one.split('.').nth(1).unwrap());
        assert!(claims.get("ath").is_none());
        assert!(claims.get("nonce").is_none());
        assert_ne!(
            claims["jti"],
            decoded(two.split('.').nth(1).unwrap())["jti"]
        );
    }

    #[test]
    fn a_kept_key_comes_back_with_the_same_thumbprint() {
        let key = ProofKey::generate().unwrap();
        let again = ProofKey::from_secret(&key.secret()).unwrap();
        assert_eq!(key.thumbprint(), again.thumbprint());
        assert_eq!(key.thumbprint().len(), 43);
        assert_ne!(ProofKey::generate().unwrap().thumbprint(), key.thumbprint());
        assert_eq!(
            ProofKey::from_secret(&[0u8; 32]).err(),
            Some(KeyError::Damaged)
        );
        assert_eq!(
            ProofKey::from_secret(b"short").err(),
            Some(KeyError::Damaged)
        );
    }

    #[test]
    fn the_thumbprint_is_rfc_7638s() {
        let jwk = json!({ "x": "l8tFrhx-34tV3hRICRDY9zCkDlpBhF42UQUfWVAWBFs", "y": "9VE4jf_Ok_o64zbTTlcuNJajHmt6v9TDVrU0CdvGRDA" });
        let canonical = format!(
            r#"{{"crv":"P-256","kty":"EC","x":"{}","y":"{}"}}"#,
            jwk["x"].as_str().unwrap(),
            jwk["y"].as_str().unwrap()
        );
        assert_eq!(
            URL_SAFE_NO_PAD.encode(Sha256::digest(canonical.as_bytes())),
            "0ZcOCORZNYy-DWpqq30jZyJGHTN0d2HglBV3uiguA4I"
        );
    }

    const RFC_9449_PROOF: &str = "eyJ0eXAiOiJkcG9wK2p3dCIsImFsZyI6IkVTMjU2IiwiandrIjp7Imt0eSI6IkVDIiwieCI6Imw4dEZyaHgtMzR0VjNoUklDUkRZOXpDa0RscEJoRjQyVVFVZldWQVdCRnMiLCJ5IjoiOVZFNGpmX09rX282NHpiVFRsY3VOSmFqSG10NnY5VERWclUwQ2R2R1JEQSIsImNydiI6IlAtMjU2In19.eyJqdGkiOiItQndDM0VTYzZhY2MybFRjIiwiaHRtIjoiUE9TVCIsImh0dSI6Imh0dHBzOi8vc2VydmVyLmV4YW1wbGUuY29tL3Rva2VuIiwiaWF0IjoxNTYyMjYyNjE2fQ.2-GxA6T8lP4vfrg8v-FdWP0A0zdrj8igiMLvqRMUvwnQg4PtFLbdLXiOSsX0x7NVY-FNyJK70nfbV37xRZT3Lg";

    fn der(raw: &[u8; 64]) -> Vec<u8> {
        let integer = |half: &[u8]| {
            let mut value: Vec<u8> = half.iter().copied().skip_while(|byte| *byte == 0).collect();
            if value.first().is_some_and(|byte| byte & 0x80 != 0) {
                value.insert(0, 0);
            }
            let mut encoded = vec![0x02, value.len() as u8];
            encoded.extend(value);
            encoded
        };
        let mut body = integer(&raw[..32]);
        body.extend(integer(&raw[32..]));
        let mut encoded = vec![0x30, body.len() as u8];
        encoded.extend(body);
        encoded
    }

    fn sec1(jwk: &serde_json::Value) -> Vec<u8> {
        let mut point = vec![4u8];
        point.extend(URL_SAFE_NO_PAD.decode(jwk["x"].as_str().unwrap()).unwrap());
        point.extend(URL_SAFE_NO_PAD.decode(jwk["y"].as_str().unwrap()).unwrap());
        point
    }

    #[test]
    fn the_rfc_9449_example_verifies_through_a_der_signature() {
        let parts: Vec<&str> = RFC_9449_PROOF.split('.').collect();
        let header = decoded(parts[0]);
        let public = PublicKey::from_sec1(&sec1(&header["jwk"])).unwrap();
        assert_eq!(
            public.thumbprint(),
            "0ZcOCORZNYy-DWpqq30jZyJGHTN0d2HglBV3uiguA4I"
        );
        let raw: [u8; 64] = URL_SAFE_NO_PAD
            .decode(parts[2])
            .unwrap()
            .try_into()
            .unwrap();
        assert_eq!(raw_signature(&der(&raw)).unwrap(), raw);
        let verifying = VerifyingKey::from_sec1_bytes(&sec1(&header["jwk"])).unwrap();
        let signature = Signature::from_slice(&raw_signature(&der(&raw)).unwrap()).unwrap();
        verifying
            .verify(format!("{}.{}", parts[0], parts[1]).as_bytes(), &signature)
            .unwrap();
    }

    #[test]
    fn an_outside_signer_makes_the_same_proof_as_a_kept_key() {
        let key = ProofKey::generate().unwrap();
        let public = PublicKey::from_sec1(&sec1(key.jwk())).unwrap();
        assert_eq!(public.thumbprint(), key.thumbprint());
        assert_eq!(public.jwk(), key.jwk());
        let request = Request {
            method: "get",
            url: "https://api.misty.test/v1/me?x=1",
            access_token: Some("a"),
            nonce: Some("n"),
            issued_at: 9,
        };
        let proof = public
            .proof(&request, |signed| {
                let signature: Signature = key.signing.sign(signed);
                let mut raw = [0u8; 64];
                raw.copy_from_slice(&signature.to_bytes());
                raw_signature(&der(&raw))
            })
            .unwrap();
        let parts: Vec<&str> = proof.split('.').collect();
        assert_eq!(decoded(parts[0])["jwk"], *key.jwk());
        let claims = decoded(parts[1]);
        assert_eq!(claims["htm"], "GET");
        assert_eq!(claims["htu"], "https://api.misty.test/v1/me");
        assert_eq!(claims["ath"], token_hash("a"));
        assert_eq!(claims["nonce"], "n");
        let signature = Signature::from_slice(&URL_SAFE_NO_PAD.decode(parts[2]).unwrap()).unwrap();
        VerifyingKey::from(&key.signing)
            .verify(format!("{}.{}", parts[0], parts[1]).as_bytes(), &signature)
            .unwrap();
    }

    #[test]
    fn a_der_signature_is_read_strictly() {
        let mut raw = [0u8; 64];
        raw[0] = 0x80;
        raw[31] = 1;
        raw[63] = 7;
        assert_eq!(raw_signature(&der(&raw)).unwrap(), raw);
        let short = der(&raw);
        assert!(raw_signature(&short[..short.len() - 1]).is_err());
        let mut trailing = short.clone();
        trailing.push(0);
        assert!(raw_signature(&trailing).is_err());
        assert!(raw_signature(&[0x30, 6, 0x02, 1, 0x80, 0x02, 1, 1]).is_err());
        assert!(raw_signature(&[0x30, 7, 0x02, 2, 0, 1, 0x02, 1, 1]).is_err());
        assert!(raw_signature(&[0x30, 6, 0x02, 1, 0, 0x02, 1, 1]).is_err());
        assert!(raw_signature(&[0x31, 6, 0x02, 1, 1, 0x02, 1, 1]).is_err());
        assert!(PublicKey::from_sec1(&[4u8; 65]).is_err());
    }

    #[test]
    fn a_challenge_asks_for_a_nonce_only_when_it_says_so() {
        assert!(wants_nonce(r#"DPoP error="use_dpop_nonce", algs="ES256""#));
        assert!(!wants_nonce(
            r#"DPoP error="invalid_dpop_proof", algs="ES256""#
        ));
        assert!(!wants_nonce(r#"Bearer error="use_dpop_nonce""#));
    }

    #[test]
    fn a_host_proof_signs_and_verifies_its_request_and_refuses_tampering() {
        let key = ProofKey::generate().unwrap();
        let req = HostRequest {
            request_id: "req_0123456789abcdef",
            target_device_id: "dev-target",
            op: "status.get",
            args: br#"{"verbose":true}"#,
            issued_at: 1_700_000_000,
        };
        let proof = key.host_proof(&req).unwrap();
        let verified = verify_host_proof(&proof, &req, key.thumbprint(), 1_700_000_010).unwrap();
        assert_eq!(verified.jkt, key.thumbprint());
        assert_eq!(verified.issued_at, 1_700_000_000);
        assert!(verified.jti.len() >= 16);

        let wrong_op = HostRequest {
            op: "turn.stop",
            ..req
        };
        assert!(verify_host_proof(&proof, &wrong_op, key.thumbprint(), 1_700_000_010).is_err());

        let wrong_args = HostRequest {
            args: br#"{"verbose":false}"#,
            ..req
        };
        assert!(verify_host_proof(&proof, &wrong_args, key.thumbprint(), 1_700_000_010).is_err());

        assert!(verify_host_proof(&proof, &req, key.thumbprint(), 1_700_000_120).is_err());
        let other = ProofKey::generate().unwrap();
        assert!(verify_host_proof(&proof, &req, other.thumbprint(), 1_700_000_010).is_err());
    }
}
