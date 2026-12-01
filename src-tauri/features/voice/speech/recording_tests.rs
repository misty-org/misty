use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use super::*;

fn phrase(text: &str, start: f64, end: f64) -> voice_speech::Phrase {
    voice_speech::Phrase {
        text: text.into(),
        start,
        end,
        words: Vec::new(),
    }
}

#[test]
fn phrases_join_into_one_line_without_blank_ones() {
    let phrases = [
        phrase("  hello there ", 0.0, 1.0),
        phrase("   ", 1.0, 2.0),
        phrase("general kenobi", 2.0, 3.0),
    ];
    assert_eq!(joined(&phrases), "hello there general kenobi");
    assert_eq!(joined(&[]), "");
}

#[test]
fn a_phrase_without_word_times_shares_its_span_by_letters() {
    let words = words_of(phrase("a bbb", 2.0, 4.0));
    let spans: Vec<(&str, f64, f64)> = words
        .iter()
        .map(|word| (word.text.as_str(), word.start, word.end))
        .collect();
    assert_eq!(spans, [("a", 2.0, 2.5), ("bbb", 2.5, 4.0)]);
    assert!(words_of(phrase("   ", 0.0, 1.0)).is_empty());
    let backwards = words_of(phrase("late", 5.0, 3.0));
    assert_eq!((backwards[0].start, backwards[0].end), (5.0, 5.0));
}

#[test]
fn a_phrase_with_its_own_word_times_keeps_them() {
    let timed = voice_speech::Word {
        text: "hi".into(),
        start: 0.25,
        end: 0.5,
    };
    let mut given = phrase("hi there", 0.0, 9.0);
    given.words = vec![timed.clone()];
    let words = words_of(given);
    assert_eq!(words.len(), 1);
    assert_eq!((words[0].start, words[0].end), (timed.start, timed.end));
}

fn seen(audio: &str, mime: &str, limit: usize) -> (Result<Vec<u8>, String>, Option<PathBuf>) {
    let place = Arc::new(Mutex::new(None));
    let noted = place.clone();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let result = runtime.block_on(with_recording(
        audio.into(),
        mime.into(),
        limit,
        move |path| {
            *noted.lock().unwrap() = Some(path.to_path_buf());
            file_access::fs::read(path).map_err(|error| error.to_string())
        },
    ));
    let path = place.lock().unwrap().clone();
    (result, path)
}

#[test]
fn a_recording_is_written_with_its_kind_then_removed() {
    let audio = STANDARD.encode(b"RIFF fake wave");
    for (mime, extension) in [
        ("audio/wav", "wav"),
        ("audio/mp4; codecs=mp4a.40.2", "m4a"),
        ("video/mp4", "m4a"),
        ("audio/mpeg", "mp3"),
        ("audio/ogg;codecs=opus", "ogg"),
        ("audio/flac", "flac"),
        ("audio/webm", "audio"),
    ] {
        let (result, path) = seen(&audio, mime, 1024);
        assert_eq!(result.unwrap(), b"RIFF fake wave");
        let path = path.unwrap();
        assert_eq!(path.extension().unwrap(), extension, "{mime}");
        assert!(path.starts_with(std::env::temp_dir()));
        assert!(!file_access::fs::exists(&path));
    }
}

#[test]
fn a_recording_too_long_or_not_base64_never_reaches_the_work() {
    let (result, path) = seen(&STANDARD.encode([0u8; 64]), "audio/wav", 10);
    assert_eq!(
        result.unwrap_err(),
        "That recording is too long to recognize."
    );
    assert!(path.is_none());
    let (result, path) = seen("not base64 at all!", "audio/wav", 1024);
    assert_eq!(result.unwrap_err(), voice_speech::reason("file"));
    assert!(path.is_none());
}

#[test]
fn the_works_failure_comes_back_and_the_file_still_goes() {
    let place = Arc::new(Mutex::new(None));
    let noted = place.clone();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let result: Result<(), String> = runtime.block_on(with_recording(
        STANDARD.encode(b"x"),
        "audio/wav".into(),
        1024,
        move |path| {
            *noted.lock().unwrap() = Some(path.to_path_buf());
            Err("the recognizer gave up".into())
        },
    ));
    assert_eq!(result.unwrap_err(), "the recognizer gave up");
    assert!(!file_access::fs::exists(
        place.lock().unwrap().as_ref().unwrap()
    ));
}

#[test]
fn nothing_is_recognized_until_a_hearing_model_is_chosen() {
    let state = SpeechState::default();
    let missing = std::env::temp_dir().join("misty-recording-test-missing.wav");
    let error = recognize_path(&state, &missing).unwrap_err();
    assert_eq!(error, voice_speech::reason("no_model"));
}
