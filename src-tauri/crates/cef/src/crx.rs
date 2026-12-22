//! Checks that a Chrome Web Store package is the one the store signed.
//!
//! A CRX3 file is a small header of keys and signatures, then a zip. The store's own key and the
//! extension's key both have to sign the zip, and the extension's id is the hash of its key.

use ring::digest::{digest, SHA256};
use ring::signature::{
    UnparsedPublicKey, VerificationAlgorithm, ECDSA_P256_SHA256_ASN1,
    RSA_PKCS1_1024_8192_SHA256_FOR_LEGACY_USE_ONLY,
};

const INVALID: &str = "This extension's package is damaged.";
const UNTRUSTED: &str = "This extension wasn't signed by the Chrome Web Store.";

/// SHA-256 of the key the Chrome Web Store signs every package with, as Chromium pins it.
const STORE_KEY: [u8; 32] = [
    0x61, 0xf7, 0xf2, 0xa6, 0xbf, 0xcf, 0x74, 0xcd, 0x0b, 0xc1, 0xfe, 0x24, 0x97, 0xcc, 0x9b, 0x04,
    0x25, 0x4c, 0x65, 0x8f, 0x79, 0xf2, 0x14, 0x53, 0x92, 0x86, 0x7e, 0xa8, 0x36, 0x63, 0x67, 0xcf,
];

pub struct Package<'a> {
    pub zip: &'a [u8],
    /// The extension's public key. In its manifest, it gives the extension its store id.
    pub key: Vec<u8>,
}

fn varint(bytes: &mut &[u8]) -> Option<u64> {
    let mut value = 0u64;
    for shift in (0..64).step_by(7) {
        let (&byte, rest) = bytes.split_first()?;
        *bytes = rest;
        value |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}

/// The length-delimited fields of a protobuf message. A package holds no other kind.
fn fields(mut bytes: &[u8]) -> Option<Vec<(u64, &[u8])>> {
    let mut out = Vec::new();
    while !bytes.is_empty() {
        let tag = varint(&mut bytes)?;
        if tag & 7 != 2 {
            return None;
        }
        let length = usize::try_from(varint(&mut bytes)?).ok()?;
        if length > bytes.len() {
            return None;
        }
        let (value, rest) = bytes.split_at(length);
        out.push((tag >> 3, value));
        bytes = rest;
    }
    Some(out)
}

fn field<'a>(fields: &[(u64, &'a [u8])], number: u64) -> Option<&'a [u8]> {
    fields
        .iter()
        .find(|(found, _)| *found == number)
        .map(|(_, value)| *value)
}

fn der(bytes: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let (&tag, rest) = bytes.split_first()?;
    let (&first, rest) = rest.split_first()?;
    let (length, rest) = if first < 0x80 {
        (usize::from(first), rest)
    } else {
        let count = usize::from(first & 0x7f);
        if count == 0 || count > 4 || rest.len() < count {
            return None;
        }
        let (size, rest) = rest.split_at(count);
        let length = size.iter().fold(0usize, |all, &byte| all << 8 | usize::from(byte));
        (length, rest)
    };
    if length > rest.len() {
        return None;
    }
    let (value, rest) = rest.split_at(length);
    Some((tag, value, rest))
}

/// The bare key inside a SubjectPublicKeyInfo, which is what `ring` reads.
fn bare_key(spki: &[u8]) -> Option<&[u8]> {
    let (0x30, body, _) = der(spki)? else {
        return None;
    };
    let (0x30, _, rest) = der(body)? else {
        return None;
    };
    let (0x03, bits, _) = der(rest)? else {
        return None;
    };
    bits.strip_prefix(&[0])
}

pub fn id_of(key: &[u8]) -> String {
    digest(&SHA256, key).as_ref()[..16]
        .iter()
        .flat_map(|byte| [byte >> 4, byte & 15])
        .map(|half| char::from(b'a' + half))
        .collect()
}

/// The zip inside a Web Store package, once its signatures and its id hold.
pub fn verify<'a>(bytes: &'a [u8], id: &str) -> Result<Package<'a>, String> {
    verify_signed_by(bytes, id, &STORE_KEY)
}

fn verify_signed_by<'a>(
    bytes: &'a [u8],
    id: &str,
    store_key: &[u8; 32],
) -> Result<Package<'a>, String> {
    if bytes.get(..8) != Some(b"Cr24\x03\0\0\0".as_slice()) {
        return Err(INVALID.to_owned());
    }
    let length = bytes
        .get(8..12)
        .and_then(|size| size.try_into().ok())
        .map(|size| u32::from_le_bytes(size) as usize)
        .ok_or(INVALID)?;
    let header = length
        .checked_add(12)
        .and_then(|end| bytes.get(12..end))
        .ok_or(INVALID)?;
    let zip = &bytes[12 + length..];
    let header = fields(header).ok_or(INVALID)?;
    let signed = field(&header, 10_000).ok_or(INVALID)?;
    let crx_id = fields(signed)
        .and_then(|signed| field(&signed, 1).map(<[u8]>::to_vec))
        .ok_or(INVALID)?;

    let mut message = b"CRX3 SignedData\0".to_vec();
    message.extend_from_slice(&(signed.len() as u32).to_le_bytes());
    message.extend_from_slice(signed);
    message.extend_from_slice(zip);

    let mut store = false;
    let mut own = None;
    for (number, proof) in &header {
        let algorithm: &dyn VerificationAlgorithm = match number {
            2 => &RSA_PKCS1_1024_8192_SHA256_FOR_LEGACY_USE_ONLY,
            3 => &ECDSA_P256_SHA256_ASN1,
            _ => continue,
        };
        let proof = fields(proof).ok_or(INVALID)?;
        let key = field(&proof, 1).ok_or(INVALID)?;
        let signature = field(&proof, 2).ok_or(INVALID)?;
        UnparsedPublicKey::new(algorithm, bare_key(key).ok_or(INVALID)?)
            .verify(&message, signature)
            .map_err(|_| UNTRUSTED)?;
        let hash = digest(&SHA256, key);
        store |= hash.as_ref() == store_key;
        if hash.as_ref()[..16] == crx_id[..] {
            own = Some(key.to_vec());
        }
    }
    let key = own.filter(|_| store).ok_or(UNTRUSTED)?;
    if id_of(&key) != id {
        return Err("The store sent a different extension than the one asked for.".to_owned());
    }
    Ok(Package { zip, key })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::rand::SystemRandom;
    use ring::signature::{EcdsaKeyPair, KeyPair, ECDSA_P256_SHA256_ASN1_SIGNING};

    fn block(number: u64, value: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        for mut part in [number << 3 | 2, value.len() as u64] {
            while part >= 0x80 {
                out.push(part as u8 | 0x80);
                part >>= 7;
            }
            out.push(part as u8);
        }
        out.extend_from_slice(value);
        out
    }

    struct Signer(EcdsaKeyPair, SystemRandom);

    impl Signer {
        fn new() -> Self {
            let random = SystemRandom::new();
            let pkcs8 =
                EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &random).unwrap();
            let pair = EcdsaKeyPair::from_pkcs8(
                &ECDSA_P256_SHA256_ASN1_SIGNING,
                pkcs8.as_ref(),
                &random,
            )
            .unwrap();
            Self(pair, random)
        }

        fn key(&self) -> Vec<u8> {
            let point = self.0.public_key().as_ref();
            let mut key = vec![
                0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06,
                0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
            ];
            key.extend_from_slice(point);
            key
        }

        fn proof(&self, message: &[u8]) -> Vec<u8> {
            let signature = self.0.sign(&self.1, message).unwrap();
            let inner = [block(1, &self.key()), block(2, signature.as_ref())].concat();
            block(3, &inner)
        }
    }

    fn package(store: &Signer, own: &Signer, zip: &[u8]) -> Vec<u8> {
        let signed = block(1, &digest(&SHA256, &own.key()).as_ref()[..16]);
        let mut message = b"CRX3 SignedData\0".to_vec();
        message.extend_from_slice(&(signed.len() as u32).to_le_bytes());
        message.extend_from_slice(&signed);
        message.extend_from_slice(zip);
        let header = [
            store.proof(&message),
            own.proof(&message),
            block(10_000, &signed),
        ]
        .concat();
        let mut out = b"Cr24\x03\0\0\0".to_vec();
        out.extend_from_slice(&(header.len() as u32).to_le_bytes());
        out.extend_from_slice(&header);
        out.extend_from_slice(zip);
        out
    }

    #[test]
    fn only_a_package_signed_by_the_store_for_this_id_opens() {
        let (store, own, other) = (Signer::new(), Signer::new(), Signer::new());
        let pinned: [u8; 32] = digest(&SHA256, &store.key()).as_ref().try_into().unwrap();
        let id = id_of(&own.key());
        let good = package(&store, &own, b"PK zip");
        let opened = verify_signed_by(&good, &id, &pinned).unwrap();
        assert_eq!((opened.zip, opened.key), (b"PK zip".as_slice(), own.key()));

        let mut changed = good.clone();
        *changed.last_mut().unwrap() ^= 1;
        assert!(verify_signed_by(&changed, &id, &pinned).is_err());
        assert!(verify_signed_by(&good, &id_of(&other.key()), &pinned).is_err());
        assert!(verify_signed_by(&package(&other, &own, b"PK zip"), &id, &pinned).is_err());
        assert!(verify_signed_by(b"PK\x03\x04 a bare zip", &id, &pinned).is_err());
        for length in 0..good.len() {
            assert!(verify_signed_by(&good[..length], &id, &pinned).is_err());
        }
    }
}
