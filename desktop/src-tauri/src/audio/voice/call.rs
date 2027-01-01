//! What a voice call with an agent needs from this computer: the words in a recording, and a
//! recording of some words. The window holds the microphone and plays the voice, because its echo
//! cancellation only knows sound the window plays itself. That is what lets a person talk over it.
//!
//! The voice is always the operating system's own. Nothing said in a call goes to a cloud voice.

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use serde::Serialize;
use tauri::ipc::{InvokeBody, Request, Response};
use tauri::{AppHandle, Webview};
use tokio::process::Command;

use crate::audio::SAMPLE_RATE;
use crate::project::person_window;

const MOST_SECONDS: usize = 60;
const MOST_SPOKEN_CHARS: usize = 1_000;
const MOST_WAIT: Duration = Duration::from_secs(20);
const NO_VOICE: &str = "This computer has no voice to speak with.";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CallVoice {
    pub name: String,
    pub language: String,
}

/// The words in one stretch of speech: 16 kHz mono PCM, two bytes a sample.
#[tauri::command]
pub async fn voice_call_transcribe(
    app: AppHandle,
    webview: Webview,
    request: Request<'_>,
) -> Result<String, String> {
    person_window(&webview)?;
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err("The recording didn't arrive.".into());
    };
    if bytes.len() > MOST_SECONDS * SAMPLE_RATE as usize * 2 {
        return Err("That was too long to understand in one go.".into());
    }
    let samples: Vec<i16> = bytes
        .chunks_exact(2)
        .map(|pair| i16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    let language = request
        .headers()
        .get("x-language")
        .and_then(|value| value.to_str().ok())
        .filter(|code| {
            (2..=3).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_lowercase())
        })
        .map(str::to_owned);
    let (text, _) =
        super::dictation::transcribe_pcm_local(&app, &samples, language.as_deref()).await?;
    Ok(text)
}

/// A few sentences as a WAV file, in the voice the person picked or the computer's own.
#[tauri::command]
pub async fn voice_call_speech(
    webview: Webview,
    text: String,
    voice: Option<String>,
) -> Result<Response, String> {
    person_window(&webview)?;
    let text: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(MOST_SPOKEN_CHARS)
        .collect();
    let text = text.trim();
    if text.is_empty() {
        return Err("There is nothing to say.".into());
    }
    let voice = voice.map(|name| name.trim().to_owned()).filter(|name| {
        !name.is_empty() && name.len() <= 120 && !name.chars().any(char::is_control)
    });
    let folder = tempfile::Builder::new()
        .prefix("misty-call-")
        .tempdir()
        .map_err(|error| format!("Couldn't prepare the voice: {error}"))?;
    let file = folder.path().join("speech.wav");
    run(speech_command(text, voice.as_deref(), &file)?).await?;
    tokio::fs::read(&file)
        .await
        .map(Response::new)
        .map_err(|_| NO_VOICE.to_owned())
}

/// The voices this computer has, or none where it can't list them.
#[tauri::command]
pub async fn voice_call_voices(webview: Webview) -> Result<Vec<CallVoice>, String> {
    person_window(&webview)?;
    let Some(command) = voices_command() else {
        return Ok(Vec::new());
    };
    let listed = run(command).await?;
    Ok(read_voices(&String::from_utf8_lossy(&listed)))
}

async fn run(mut command: Command) -> Result<Vec<u8>, String> {
    let output = command
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .output();
    let output = tokio::time::timeout(MOST_WAIT, output)
        .await
        .map_err(|_| "The voice took too long.".to_owned())?
        .map_err(|_| NO_VOICE.to_owned())?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(NO_VOICE.into())
    }
}

#[cfg(target_os = "macos")]
fn speech_command(text: &str, voice: Option<&str>, file: &Path) -> Result<Command, String> {
    let mut command = Command::new("/usr/bin/say");
    command.arg("-o").arg(file).args([
        "--file-format=WAVE",
        "--data-format=LEI16@22050",
        "-r",
        "190",
    ]);
    if let Some(voice) = voice {
        command.args(["-v", voice]);
    }
    command.args(["--", text]);
    Ok(command)
}

#[cfg(target_os = "macos")]
fn voices_command() -> Option<Command> {
    let mut command = Command::new("/usr/bin/say");
    command.args(["-v", "?"]);
    Some(command)
}

/// Lines such as `Eddy (English (US)) en_US    # Hello! My name is Eddy.`
#[cfg(target_os = "macos")]
fn read_voices(listed: &str) -> Vec<CallVoice> {
    listed
        .lines()
        .filter_map(|line| {
            let (name, language) = line
                .split('#')
                .next()?
                .trim_end()
                .rsplit_once(char::is_whitespace)?;
            Some(CallVoice {
                name: name.trim().to_owned(),
                language: language.replace('_', "-"),
            })
        })
        .collect()
}

#[cfg(windows)]
fn powershell(script: &str) -> Command {
    let mut command = Command::new("powershell");
    command.args([
        "-NoProfile",
        "-NonInteractive",
        "-WindowStyle",
        "Hidden",
        "-Command",
        script,
    ]);
    command
}

#[cfg(windows)]
fn speech_command(text: &str, voice: Option<&str>, file: &Path) -> Result<Command, String> {
    let mut command = powershell(
        "Add-Type -AssemblyName System.Speech; \
         $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; \
         if ($env:MISTY_CALL_VOICE) { try { $s.SelectVoice($env:MISTY_CALL_VOICE) } catch {} }; \
         $s.SetOutputToWaveFile($env:MISTY_CALL_FILE); \
         $s.Speak($env:MISTY_CALL_TEXT); \
         $s.Dispose()",
    );
    command
        .env("MISTY_CALL_TEXT", text)
        .env("MISTY_CALL_VOICE", voice.unwrap_or_default())
        .env("MISTY_CALL_FILE", file);
    Ok(command)
}

#[cfg(windows)]
fn voices_command() -> Option<Command> {
    Some(powershell(
        "Add-Type -AssemblyName System.Speech; \
         [Console]::OutputEncoding = [System.Text.Encoding]::UTF8; \
         (New-Object System.Speech.Synthesis.SpeechSynthesizer).GetInstalledVoices() | \
         ForEach-Object { $_.VoiceInfo.Name + \"`t\" + $_.VoiceInfo.Culture.Name }",
    ))
}

#[cfg(windows)]
fn read_voices(listed: &str) -> Vec<CallVoice> {
    listed
        .lines()
        .filter_map(|line| line.trim().split_once('\t'))
        .map(|(name, language)| CallVoice {
            name: name.to_owned(),
            language: language.to_owned(),
        })
        .collect()
}

#[cfg(not(any(target_os = "macos", windows)))]
fn speech_command(text: &str, voice: Option<&str>, file: &Path) -> Result<Command, String> {
    let program = ["espeak-ng", "espeak"]
        .into_iter()
        .find_map(|name| which::which(name).ok())
        .ok_or("Install espeak-ng to hear agents in a call.")?;
    let mut command = Command::new(program);
    command.arg("-w").arg(file);
    if let Some(voice) = voice {
        command.args(["-v", voice]);
    }
    command.args(["--", text]);
    Ok(command)
}

#[cfg(not(any(target_os = "macos", windows)))]
fn voices_command() -> Option<Command> {
    None
}

#[cfg(not(any(target_os = "macos", windows)))]
fn read_voices(_listed: &str) -> Vec<CallVoice> {
    Vec::new()
}
