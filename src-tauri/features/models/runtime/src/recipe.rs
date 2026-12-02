//! How to run one model, as its registry entry says, so a new model needs a registry entry and no
//! new Misty: which of its files embeds text and which pictures, how text is marked, cut and
//! padded, which output to read and how to pool it, how a picture is sized and scaled, and which
//! encoder and decoder caption a picture, and how a voice model speaks: its talker, code predictor and
//! codec decoder, how it samples, and the voices it has. What a recipe leaves out comes from the model's
//! own configs (`config`, `tokenizer_config`, `preprocessor`), then from the common defaults below.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Pooling {
    #[default]
    Mean,
    First,
    Pooled,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TextRecipe {
    #[serde(default = "model_role")]
    pub model: String,
    #[serde(default)]
    pub query_prefix: String,
    #[serde(default)]
    pub passage_prefix: String,
    #[serde(default = "max_tokens")]
    pub max_tokens: usize,
    #[serde(default)]
    pub pad_to_max: bool,
    #[serde(default)]
    pub attend_padding: bool,
    #[serde(default = "hidden_state")]
    pub output: String,
    #[serde(default)]
    pub pooling: Pooling,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PictureRecipe {
    #[serde(default = "model_role")]
    pub model: String,
    #[serde(default = "pixel_values")]
    pub input: String,
    #[serde(default = "pooler_output")]
    pub output: String,
    #[serde(default = "pooled")]
    pub pooling: Pooling,
    #[serde(default)]
    pub size: Option<u32>,
    #[serde(default)]
    pub mean: Option<[f32; 3]>,
    #[serde(default)]
    pub std: Option<[f32; 3]>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct CaptionRecipe {
    #[serde(default = "encoder_role")]
    pub encoder: String,
    #[serde(default = "decoder_role")]
    pub decoder: String,
    #[serde(default = "caption_tokens")]
    pub max_tokens: usize,
    pub start_token: i64,
    pub end_token: i64,
    #[serde(default)]
    pub size: Option<u32>,
    #[serde(default)]
    pub mean: Option<[f32; 3]>,
    #[serde(default)]
    pub std: Option<[f32; 3]>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Voice {
    pub key: String,
    pub speaker: String,
    pub name: String,
    #[serde(default)]
    pub gender: String,
    #[serde(default)]
    pub language: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SpeechRecipe {
    #[serde(default = "prefill_role")]
    pub prefill: String,
    #[serde(default = "decode_role")]
    pub decode: String,
    #[serde(default = "predictor_role")]
    pub predictor: String,
    #[serde(default = "codec_role")]
    pub codec: String,
    #[serde(default = "speech_rate")]
    pub rate: u32,
    #[serde(default = "most_frames")]
    pub max_frames: usize,
    #[serde(default = "temperature")]
    pub temperature: f32,
    #[serde(default = "top_k")]
    pub top_k: usize,
    #[serde(default = "repetition_penalty")]
    pub repetition_penalty: f32,
    pub voices: Vec<Voice>,
    #[serde(default)]
    pub languages: BTreeMap<String, String>,
}

impl SpeechRecipe {
    pub fn voice(&self, key: &str) -> Option<&Voice> {
        self.voices.iter().find(|voice| voice.key == key)
    }

    pub fn language(&self, code: Option<&str>) -> Option<&str> {
        let code = code?.split(['-', '_']).next()?.to_ascii_lowercase();
        self.languages.get(&code).map(String::as_str)
    }

    fn problem(&self) -> bool {
        let mut keys: Vec<&str> = self.voices.iter().map(|voice| voice.key.as_str()).collect();
        keys.sort_unstable();
        keys.dedup();
        [&self.prefill, &self.decode, &self.predictor, &self.codec]
            .iter()
            .any(|role| role.is_empty())
            || !(8_000..=48_000).contains(&self.rate)
            || !(1..=4096).contains(&self.max_frames)
            || !(self.temperature > 0.0 && self.temperature <= 2.0)
            || !(1..=1024).contains(&self.top_k)
            || !(1.0..=2.0).contains(&self.repetition_penalty)
            || self.voices.is_empty()
            || keys.len() != self.voices.len()
            || self.voices.iter().any(|voice| {
                voice.key.is_empty() || voice.speaker.is_empty() || voice.name.is_empty()
            })
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    #[serde(default)]
    pub text: Option<TextRecipe>,
    #[serde(default)]
    pub picture: Option<PictureRecipe>,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub caption: Option<CaptionRecipe>,
    #[serde(default)]
    pub speech: Option<SpeechRecipe>,
}

fn model_role() -> String {
    "model".into()
}

fn max_tokens() -> usize {
    512
}

fn hidden_state() -> String {
    "last_hidden_state".into()
}

fn pixel_values() -> String {
    "pixel_values".into()
}

fn pooler_output() -> String {
    "pooler_output".into()
}

fn pooled() -> Pooling {
    Pooling::Pooled
}

fn encoder_role() -> String {
    "encoder".into()
}

fn decoder_role() -> String {
    "decoder".into()
}

fn caption_tokens() -> usize {
    20
}

fn prefill_role() -> String {
    "prefill".into()
}

fn decode_role() -> String {
    "decode".into()
}

fn predictor_role() -> String {
    "predictor".into()
}

fn codec_role() -> String {
    "codec".into()
}

fn speech_rate() -> u32 {
    24_000
}

fn most_frames() -> usize {
    2048
}

fn temperature() -> f32 {
    0.9
}

fn top_k() -> usize {
    50
}

fn repetition_penalty() -> f32 {
    1.05
}

impl Recipe {
    pub fn problem(&self) -> Option<&'static str> {
        if self.text.is_none()
            && self.picture.is_none()
            && self.caption.is_none()
            && self.speech.is_none()
        {
            return Some("kind");
        }
        if self.speech.is_some()
            && (self.text.is_some()
                || self.picture.is_some()
                || self.caption.is_some()
                || self.label.is_some())
        {
            return Some("kind");
        }
        if self.speech.as_ref().is_some_and(SpeechRecipe::problem) {
            return Some("model");
        }
        if self.label.is_some() && (self.text.is_none() || self.picture.is_none()) {
            return Some("kind");
        }
        if let Some(label) = &self.label {
            if !label.contains("{}") {
                return Some("model");
            }
        }
        if let Some(text) = &self.text {
            if text.max_tokens == 0 || text.max_tokens > 8192 || text.output.is_empty() {
                return Some("model");
            }
        }
        if let Some(picture) = &self.picture {
            if picture
                .size
                .is_some_and(|size| !(16..=1024).contains(&size))
                || picture
                    .std
                    .is_some_and(|std| std.iter().any(|value| *value <= 0.0))
            {
                return Some("model");
            }
        }
        if let Some(caption) = &self.caption {
            if caption.encoder.is_empty()
                || caption.decoder.is_empty()
                || caption.max_tokens == 0
                || caption.max_tokens > 256
                || caption.start_token < 0
                || caption.end_token < 0
                || caption
                    .size
                    .is_some_and(|size| !(16..=1024).contains(&size))
                || caption
                    .std
                    .is_some_and(|std| std.iter().any(|value| *value <= 0.0))
            {
                return Some("model");
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_registry_recipe_reads_with_its_defaults() {
        let recipe: Recipe = serde_json::from_str(
            r#"{"text": {"query_prefix": "query: ", "passage_prefix": "passage: "}}"#,
        )
        .unwrap();
        let text = recipe.text.unwrap();
        assert_eq!(text.model, "model");
        assert_eq!(text.max_tokens, 512);
        assert_eq!(text.pooling, Pooling::Mean);
        assert!(recipe.picture.is_none());
    }

    #[test]
    fn labels_need_both_halves() {
        let recipe = Recipe {
            text: None,
            picture: Some(serde_json::from_str("{}").unwrap()),
            label: Some("a photo of a {}.".into()),
            ..Recipe::default()
        };
        assert_eq!(recipe.problem(), Some("kind"));
    }

    #[test]
    fn a_caption_alone_makes_a_recipe() {
        let caption: Recipe =
            serde_json::from_str(r#"{"caption": {"start_token": 50256, "end_token": 50256}}"#)
                .unwrap();
        assert_eq!(caption.caption.as_ref().unwrap().max_tokens, 20);
        assert_eq!(caption.problem(), None);
        assert_eq!(Recipe::default().problem(), Some("kind"));
    }

    #[test]
    fn a_voice_model_names_its_voices_and_languages() {
        let recipe: Recipe = serde_json::from_str(
            r#"{"speech": {"voices": [{"key": "qwen-ryan", "speaker": "ryan", "name": "Ryan"}],
                "languages": {"en": "english"}}}"#,
        )
        .unwrap();
        assert_eq!(recipe.problem(), None);
        let speech = recipe.speech.unwrap();
        assert_eq!((speech.rate, speech.top_k), (24_000, 50));
        assert_eq!(speech.voice("qwen-ryan").unwrap().speaker, "ryan");
        assert_eq!(speech.language(Some("en-GB")), Some("english"));
        assert_eq!(speech.language(Some("sw")), None);
        let silent: Recipe = serde_json::from_str(r#"{"speech": {"voices": []}}"#).unwrap();
        assert_eq!(silent.problem(), Some("model"));
    }
}
