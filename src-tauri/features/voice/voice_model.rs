//! Everything Misty says aloud, spoken by the voice model the person got in Explore (Speech › Voices),
//! a model entry in Misty's registry like the hearing and search models, run in the confined
//! `misty-models` helper as its recipe says. Its voices are the recipe's, each under a key an agent
//! keeps (`qwen-ryan`); a key the model doesn't have speaks in its first voice. One helper stays open
//! for the model in use, and is opened again when the person picks another or removes it.

use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

use models_runtime::{ModelsClient, SpeechRecipe};
use serde::Serialize;
use tauri::{AppHandle, Webview};
use voice_speech::Speech;

use crate::models::{self, Group, InUse};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceOption {
    pub key: String,
    pub name: String,
    pub gender: String,
    pub language: String,
}

static OPEN: LazyLock<Mutex<Option<(PathBuf, ModelsClient)>>> =
    LazyLock::new(|| Mutex::new(None));

fn missing() -> String {
    "No voice is set up on this computer. Get one in Explore › Speech to hear Misty.".into()
}

fn chosen(app: &AppHandle) -> Option<InUse> {
    models::in_use(app, Group::Voice).filter(|chosen| chosen.entry.recipe.speech.is_some())
}

pub fn usable(app: &AppHandle) -> bool {
    chosen(app).is_some()
}

fn recipe(chosen: &InUse) -> Result<&SpeechRecipe, String> {
    chosen.entry.recipe.speech.as_ref().ok_or_else(missing)
}

pub fn voices(app: &AppHandle) -> Vec<VoiceOption> {
    let Some(chosen) = chosen(app) else {
        return Vec::new();
    };
    recipe(&chosen)
        .map(|recipe| {
            recipe
                .voices
                .iter()
                .map(|voice| VoiceOption {
                    key: voice.key.clone(),
                    name: voice.name.clone(),
                    gender: voice.gender.clone(),
                    language: voice.language.clone(),
                })
                .collect()
        })
        .unwrap_or_default()
}

fn key_in(recipe: &SpeechRecipe, wanted: Option<&str>) -> Result<String, String> {
    wanted
        .and_then(|key| recipe.voice(key))
        .or_else(|| recipe.voices.first())
        .map(|voice| voice.key.clone())
        .ok_or_else(missing)
}

pub fn other_voice(app: &AppHandle, key: Option<&str>) -> Option<String> {
    let chosen = chosen(app)?;
    let recipe = recipe(&chosen).ok()?;
    let first = recipe.voice(&key_in(recipe, key).ok()?)?.clone();
    recipe
        .voices
        .iter()
        .find(|voice| voice.key != first.key && voice.gender != first.gender)
        .or_else(|| recipe.voices.iter().find(|voice| voice.key != first.key))
        .map(|voice| voice.key.clone())
}

fn with_model<T>(
    app: &AppHandle,
    work: impl FnOnce(&mut ModelsClient, &SpeechRecipe) -> Result<T, String>,
) -> Result<T, String> {
    let chosen = chosen(app);
    let mut open = OPEN
        .lock()
        .map_err(|_| voice_speech::reason("failed"))?;
    let Some(chosen) = chosen else {
        open.take();
        return Err(missing());
    };
    let current = open.as_ref().is_some_and(|(dir, _)| *dir == chosen.dir);
    if !current {
        open.take();
        let client = ModelsClient::start(&chosen.dir, &chosen.entry.recipe, &chosen.entry.files)?;
        *open = Some((chosen.dir.clone(), client));
    }
    let (_, client) = open.as_mut().ok_or_else(missing)?;
    work(client, recipe(&chosen)?)
}

pub fn warm(app: &AppHandle) -> Result<(), String> {
    with_model(app, |_, _| Ok(()))
}

pub fn speak(
    app: &AppHandle,
    text: &str,
    voice: Option<&str>,
    language: Option<&str>,
    speed: f32,
) -> Result<Speech, String> {
    with_model(app, |client, recipe| {
        let key = key_in(recipe, voice)?;
        let (samples, rate) = client.speak(text, &key, language, speed)?;
        Ok(Speech { samples, rate })
    })
}

pub struct Speaker {
    app: AppHandle,
    voice: Option<String>,
    language: Option<String>,
}

impl Speaker {
    pub fn new(
        app: &AppHandle,
        voice: Option<String>,
        language: Option<String>,
    ) -> Result<Self, String> {
        if !usable(app) {
            return Err(missing());
        }
        Ok(Self {
            app: app.clone(),
            voice,
            language,
        })
    }

    pub fn voice(&self) -> Option<&str> {
        self.voice.as_deref()
    }

    pub fn speak(&self, text: &str, speed: f32) -> Result<Speech, String> {
        speak(
            &self.app,
            text,
            self.voice.as_deref(),
            self.language.as_deref(),
            speed,
        )
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceModelState {
    runs_here: bool,
    installed: bool,
}

#[tauri::command]
pub fn voice_model_state(app: AppHandle, webview: Webview) -> Result<VoiceModelState, String> {
    super::speech::require_person(&webview)?;
    Ok(VoiceModelState {
        runs_here: models::RUNS_HERE,
        installed: usable(&app),
    })
}

#[tauri::command]
pub fn voice_model_voices(app: AppHandle, webview: Webview) -> Result<Vec<VoiceOption>, String> {
    super::speech::require_person(&webview)?;
    Ok(voices(&app))
}

#[tauri::command]
pub async fn voice_model_warm(app: AppHandle, webview: Webview) -> Result<(), String> {
    super::speech::require_person(&webview)?;
    tokio::task::spawn_blocking(move || warm(&app))
        .await
        .map_err(|_| voice_speech::reason("failed"))?
}

#[cfg(test)]
#[path = "voice_model/tests.rs"]
mod tests;
