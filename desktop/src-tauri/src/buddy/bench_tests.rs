//! Deterministic latency tests and hardware microbenchmarks for the Buddy pipeline:
//! `finished speech -> start of action -> completed action`.

use std::time::{Duration, Instant};

use crate::audio::SAMPLE_RATE;

use super::annotations::{self, AnnotationKind};
use super::bar::{
    SpeechEndpointDetector, VadDecision, VAD_EARLY_TRANSCRIBE_MS, VAD_SILENCE_STOP_MS,
};
use super::local_commands::LocalCommandMatcher;

const BLOCK_SAMPLES_20MS: usize = (SAMPLE_RATE as usize) / 50; // 320 samples @ 16 kHz = 20 ms

fn voiced_block_20ms() -> Vec<i16> {
    (0..BLOCK_SAMPLES_20MS)
        .map(|i| {
            let phase = (i as f64) * 2.0 * std::f64::consts::PI * 220.0 / f64::from(SAMPLE_RATE);
            (phase.sin() * 4000.0) as i16
        })
        .collect()
}

fn silence_block_20ms() -> Vec<i16> {
    vec![0i16; BLOCK_SAMPLES_20MS]
}

fn percentile_us(sorted: &[u128], pct: usize) -> u128 {
    if sorted.is_empty() {
        return 0;
    }
    let idx = ((sorted.len() - 1) * pct) / 100;
    sorted[idx]
}

#[test]
fn vad_endpoint_latency_matches_260ms_budget_and_triggers_early_transcribe() {
    let mut detector = SpeechEndpointDetector::new();
    let voiced = voiced_block_20ms();
    let quiet = silence_block_20ms();
    let t0 = Instant::now();

    // 40 ms pre-roll silence -> Idle
    for b in 0..2 {
        assert_eq!(
            detector.push_chunk(&quiet, t0 + Duration::from_millis(b * 20)),
            VadDecision::Idle
        );
    }

    // 200 ms voiced ("scroll") -> Speaking
    let mut cursor_ms = 40;
    for _ in 0..10 {
        assert_eq!(
            detector.push_chunk(&voiced, t0 + Duration::from_millis(cursor_ms)),
            VadDecision::Speaking
        );
        cursor_ms += 20;
    }

    // 60 ms brief intra-word gap -> still Speaking, does NOT fire early or end
    for _ in 0..3 {
        assert_eq!(
            detector.push_chunk(&quiet, t0 + Duration::from_millis(cursor_ms)),
            VadDecision::Speaking
        );
        cursor_ms += 20;
    }

    // 160 ms voiced ("down") -> Speaking
    for _ in 0..8 {
        assert_eq!(
            detector.push_chunk(&voiced, t0 + Duration::from_millis(cursor_ms)),
            VadDecision::Speaking
        );
        cursor_ms += 20;
    }
    let finished_speech_at = detector.last_voiced_at().expect("last voiced timestamp");

    // Trailing silence: verify EarlyTranscribe at 120 ms and EndOfSpeech at 260 ms.
    let mut early_ms = None;
    let mut end_ms = None;
    for step in 1..=20 {
        let now = t0 + Duration::from_millis(cursor_ms);
        let decision = detector.push_chunk(&quiet, now);
        let elapsed_since_speech = step * 20;
        if decision == VadDecision::EarlyTranscribe {
            early_ms = Some(elapsed_since_speech);
        }
        if decision == VadDecision::EndOfSpeech {
            end_ms = Some(elapsed_since_speech);
            let wall_delta = now.duration_since(finished_speech_at).as_millis() as u64;
            assert_eq!(wall_delta, VAD_SILENCE_STOP_MS);
            break;
        }
        cursor_ms += 20;
    }

    assert_eq!(early_ms, Some(VAD_EARLY_TRANSCRIBE_MS));
    assert_eq!(end_ms, Some(VAD_SILENCE_STOP_MS));
    assert_eq!(detector.silence_ms(), VAD_SILENCE_STOP_MS);
}

#[test]
fn local_command_router_stays_sub_millisecond() {
    let inputs = [
        "Hey Misty, scroll down please!",
        "a little more",
        "open Slack",
        "press primary+l",
        "clear labels",
        "Point to the mute button",
    ];
    let mut matcher = LocalCommandMatcher::new();
    let mut samples_us = Vec::with_capacity(inputs.len() * 200);

    for _ in 0..200 {
        for input in inputs {
            let start = Instant::now();
            let matched = matcher.match_input(input);
            let elapsed = start.elapsed().as_micros();
            if let Some(cmd) = matched {
                matcher.record_completed(&cmd);
            }
            samples_us.push(elapsed);
        }
    }
    samples_us.sort_unstable();
    let p50 = percentile_us(&samples_us, 50);
    let p95 = percentile_us(&samples_us, 95);
    let p99 = percentile_us(&samples_us, 99);
    eprintln!(
        "[bench] local_command_router (n={}): p50={} µs, p95={} µs, p99={} µs",
        samples_us.len(),
        p50,
        p95,
        p99
    );
    assert!(p95 < 1_000, "local router p95 exceeded 1 ms: {p95} µs");
}

#[test]
fn annotation_dispatch_latency_stays_fast() {
    let mut samples_us = Vec::with_capacity(20);
    for i in 0..20 {
        let start = Instant::now();
        let _ = annotations::add_from_frame(annotations::DrawInput {
            kind: AnnotationKind::Label,
            x: 400.0 + f64::from(i),
            y: 300.0,
            text: Some("Mute button".into()),
            clear_previous: true,
            ..annotations::DrawInput::default()
        });
        samples_us.push(start.elapsed().as_micros());
    }
    annotations::clear();
    samples_us.sort_unstable();
    let p50 = percentile_us(&samples_us, 50);
    eprintln!(
        "[bench] annotation_add_from_frame (n={}): p50={} µs ({:.2} ms)",
        samples_us.len(),
        p50,
        p50 as f64 / 1000.0
    );
}

#[test]
#[ignore = "Hardware benchmark: measures real display capture + JPEG encode + macOS AX tree"]
fn benchmark_screen_capture_and_ax_tree_overhead() {
    let mut capture_ms = Vec::new();
    let mut ax_ms = Vec::new();

    // Warm-up
    let _ = super::driver::capture_frame(None);
    let _ = super::ax::app_state();

    for i in 0..5 {
        let t0 = Instant::now();
        let frame = super::driver::capture_frame(None);
        let cap = t0.elapsed().as_millis();
        capture_ms.push(cap);

        let t1 = Instant::now();
        let ax = super::ax::app_state();
        let ax_t = t1.elapsed().as_millis();
        ax_ms.push(ax_t);

        eprintln!(
            "[bench] trial {}: capture_frame={} ms ({}), ax_app_state={} ms ({})",
            i + 1,
            cap,
            match &frame {
                Ok(f) => format!(
                    "{}x{}, {} KB b64",
                    f.width,
                    f.height,
                    f.jpeg_b64.len() / 1024
                ),
                Err(e) => format!("err: {e}"),
            },
            ax_t,
            match &ax {
                Ok(s) => format!("{} chars", s.len()),
                Err(e) => format!("err: {e}"),
            }
        );
    }

    capture_ms.sort_unstable();
    ax_ms.sort_unstable();
    eprintln!(
        "[bench] SUMMARY: capture_frame median={} ms (min={}, max={}) | ax_app_state median={} ms (min={}, max={})",
        capture_ms[capture_ms.len() / 2],
        capture_ms[0],
        capture_ms[capture_ms.len() - 1],
        ax_ms[ax_ms.len() / 2],
        ax_ms[0],
        ax_ms[ax_ms.len() - 1],
    );
}
