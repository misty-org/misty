// Model file identities from the ggerganov/whisper.cpp LFS manifest.
// Keep English first to preserve the existing fallback order. Only reviewed
// catalog entries can be downloaded, never a URL or path from the renderer.
use sha2::{Digest, Sha256};

pub(super) struct ModelCatalogEntry {
    pub id: &'static str,
    pub name: &'static str,
    pub filename: &'static str,
    pub size_mb: u32,
    pub url: &'static str,
    pub bytes: u64,
    pub sha256: &'static str,
    pub multilingual: bool,
}

pub(super) const WHISPER_MODELS: &[ModelCatalogEntry] = &[
    ModelCatalogEntry {
        id: "ggml-base.en",
        name: "Whisper Base (English)",
        filename: "ggml-base.en.bin",
        size_mb: 142,
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-base.en.bin",
        bytes: 147964211,
        sha256: "a03779c86df3323075f5e796cb2ce5029f00ec8869eee3fdfb897afe36c6d002",
        multilingual: false,
    },
    ModelCatalogEntry {
        id: "ggml-small.en",
        name: "Whisper Small (English)",
        filename: "ggml-small.en.bin",
        size_mb: 466,
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-small.en.bin",
        bytes: 487614201,
        sha256: "c6138d6d58ecc8322097e0f987c32f1be8bb0a18532a3f88f734d1bbf9c41e5d",
        multilingual: false,
    },
    ModelCatalogEntry {
        id: "ggml-base",
        name: "Whisper Base (Multilingual)",
        filename: "ggml-base.bin",
        size_mb: 142,
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-base.bin",
        bytes: 147951465,
        sha256: "60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe",
        multilingual: true,
    },
    ModelCatalogEntry {
        id: "ggml-small",
        name: "Whisper Small (Multilingual)",
        filename: "ggml-small.bin",
        size_mb: 466,
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-small.bin",
        bytes: 487601967,
        sha256: "1be3a9b2063867b937e64e2ec7483364a79917e157fa98c5d94b5c1fffea987b",
        multilingual: true,
    },
    ModelCatalogEntry {
        id: "ggml-large-v3-turbo-q5_0",
        name: "Whisper Large v3 Turbo Q5 (Multilingual, Fast)",
        filename: "ggml-large-v3-turbo-q5_0.bin",
        size_mb: 547,
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-large-v3-turbo-q5_0.bin",
        bytes: 574041195,
        sha256: "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2",
        multilingual: true,
    },
    ModelCatalogEntry {
        id: "ggml-large-v3-turbo",
        name: "Whisper Large v3 Turbo (Multilingual, Best)",
        filename: "ggml-large-v3-turbo.bin",
        size_mb: 1549,
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-large-v3-turbo.bin",
        bytes: 1624555275,
        sha256: "1fc70f774d38eb169993ac391eea357ef47c88757ef72ee5943879b7e8e2bc69",
        multilingual: true,
    },
 ];

pub(in crate::audio::voice) fn multilingual(id: &str) -> bool {
    WHISPER_MODELS.iter().any(|m| m.id == id && m.multilingual)
}

pub(super) fn verify_download(
    entry: &ModelCatalogEntry,
    bytes: u64,
    hash: Sha256,
) -> Result<(), String> {
    if bytes != entry.bytes || hex::encode(hash.finalize()) != entry.sha256 {
        return Err("The downloaded speech model did not match the catalog.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_all_catalog_pins_and_capabilities() {
        for entry in WHISPER_MODELS {
            assert_eq!(hex::decode(entry.sha256).unwrap().len(), 32);
            assert!(entry.url.ends_with(entry.filename));
            assert!(entry
                .url
                .starts_with("https://huggingface.co/ggerganov/whisper.cpp/resolve/"));
            assert!(!entry.url.contains("/main/"));
            assert_eq!(multilingual(entry.id), !entry.id.ends_with(".en"));
        }
        assert!(!multilingual("custom-model"));
    }

    #[test]
    fn rejects_incomplete_and_substituted_downloads() {
        let sample = ModelCatalogEntry {
            bytes: 3,
            sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            ..WHISPER_MODELS[0]
        };
        assert!(verify_download(&sample, 3, Sha256::new_with_prefix(b"abc")).is_ok());
        assert!(verify_download(&sample, 2, Sha256::new_with_prefix(b"abc")).is_err());
        assert!(verify_download(&sample, 3, Sha256::new_with_prefix(b"def")).is_err());
    }
}
