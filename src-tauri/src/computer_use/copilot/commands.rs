// Adapted from Freefall (MIT, Copyright (c) 2026 Walid Boulanouar) voice & screen agent architecture.
//! Tauri controls and local Copilot turn handling.
use super::*;

fn check_allowed_window(webview: &Webview) -> Result<(), String> {
    let label = webview.label();
    if label == LABEL
        || annotations::is_annotation_label(label)
        || label == super::super::rich_card::LABEL
        || crate::browser::app_windows::is_person_window(label)
    {
        Ok(())
    } else {
        Err("Only Misty windows can control Buddy.".into())
    }
}

struct TurnOrigin {
    speech_ended_at: Instant,
    vad_pause_ms: u64,
    transcribe_ms: u64,
}

impl TurnOrigin {
    fn typed_now() -> Self {
        Self {
            speech_ended_at: Instant::now(),
            vad_pause_ms: 0,
            transcribe_ms: 0,
        }
    }
}

async fn execute_instant(
    app: AppHandle,
    prompt: String,
    cmd: LocalCommand,
    origin: TurnOrigin,
    mode: FreefallMode,
    already_confirmed: bool,
) -> Result<CopilotSnapshot, String> {
    let drive_consent = state().drive_consent;
    if let Err(reason) = check_mode(mode, cmd.is_acting(), cmd.requires_drive_input(), drive_consent) {
        {
            let mut held = state();
            held.busy = false;
            held.status.clear();
            held.error = reason.clone();
        }
        overlay::show_state(CompanionMood::Error, None, Some("Blocked by mode".into()));
        emit_state();
        return Err(reason);
    }

    if !already_confirmed {
        let verdict = cmd.safety_verdict();
        match verdict.action {
            SafetyAction::Deny => {
                {
                    let mut held = state();
                    held.busy = false;
                    held.status.clear();
                    held.error = verdict.reason.clone();
                }
                overlay::show_state(CompanionMood::Error, None, Some("Blocked".into()));
                emit_state();
                return Err(verdict.reason);
            }
            SafetyAction::Confirm => {
                let confirm_id = format!("cfm-{}", uuid::Uuid::new_v4().simple());
                let view = PendingConfirmationView {
                    id: confirm_id,
                    summary: cmd.summary(),
                    reason: verdict.reason,
                    expires_at_ms: now_epoch_ms() + CONFIRM_TTL_SECS * 1000,
                };
                {
                    let mut held = state();
                    held.busy = false;
                    held.status = "Waiting for confirmation…".into();
                    held.pending_confirm = Some(StoredConfirmation {
                        view,
                        action: PendingAction::Instant(cmd),
                        created_at: Instant::now(),
                    });
                }
                overlay::show_state(CompanionMood::Paused, None, Some("Confirm action".into()));
                emit_state();
                return Ok(snapshot_with_app(Some(&app)));
            }
            SafetyAction::Allow => {}
        }
    }

    let start_of_action_ms = origin.speech_ended_at.elapsed().as_millis() as u64;
    let outcome = if mode == FreefallMode::DryRun && cmd.is_acting() {
        let summary = cmd.summary();
        overlay::show_state(
            CompanionMood::Working,
            None,
            Some(format!("Dry-run: would {summary}")),
        );
        Ok(format!("Dry-run: would {summary} (posted nothing)."))
    } else {
        let exec_cmd = cmd.clone();
        tokio::task::spawn_blocking(move || execute_local_command(&exec_cmd))
            .await
            .map_err(|e| e.to_string())?
    };
    let completed_action_ms = origin.speech_ended_at.elapsed().as_millis() as u64;
    let obs = origin.vad_pause_ms + origin.transcribe_ms;
    let six = SixClocks {
        observation_ms: obs,
        transport_ms: 0,
        inference_ms: 0,
        dispatch_ms: start_of_action_ms.saturating_sub(obs),
        app_response_ms: completed_action_ms.saturating_sub(start_of_action_ms),
        feedback_ms: 0,
        start_of_action_ms: Some(start_of_action_ms),
        completed_action_ms: Some(completed_action_ms),
        total_ms: Some(completed_action_ms),
    };

    {
        let mut held = state();
        held.busy = false;
        held.last_route = Some("local".into());
        held.last_latency_ms = Some(completed_action_ms);
        held.last_clocks = Some(six.clone());
        held.timings = Some(CopilotTimings {
            vad_pause_ms: origin.vad_pause_ms,
            transcribe_ms: origin.transcribe_ms,
            capture_ms: 0,
            start_of_action_ms: Some(start_of_action_ms),
            completed_action_ms: Some(completed_action_ms),
            total_ms: Some(completed_action_ms),
        });
        match outcome {
            Ok(message) => {
                held.matcher.record_completed(&cmd);
                held.status = format!("{message} ({completed_action_ms} ms)");
                held.answer.clear();
                held.error.clear();
                clocks::record(
                    &prompt,
                    mode.as_str(),
                    "instant",
                    None,
                    if mode == FreefallMode::DryRun {
                        "dry_run"
                    } else if already_confirmed {
                        "confirmed"
                    } else {
                        "ok"
                    },
                    six,
                );
            }
            Err(err) => {
                held.status.clear();
                held.error = err;
            }
        }
    }
    overlay::show_state(CompanionMood::Done, None, None);
    emit_state();
    Ok(snapshot_with_app(Some(&app)))
}

async fn run_prompt_internal(
    app: AppHandle,
    prompt: String,
    origin: TurnOrigin,
    already_confirmed: bool,
) -> Result<CopilotSnapshot, String> {
    let trimmed = prompt.trim().to_string();
    if trimmed.is_empty() {
        return Ok(snapshot_with_app(Some(&app)));
    }

    speech_reply::stop();

    let (prior_run, mode) = {
        let mut held = state();
        held.error.clear();
        held.answer.clear();
        held.active_tool = None;
        held.pending_confirm = None;
        held.active_prompt = trimmed.clone();
        (held.active_run.take(), held.mode)
    };
    if let Some(run_id) = prior_run {
        let _ = crate::engines::runs::cancel(&run_id);
    }

    // 1. Instant local fast-path (runs through Freefall mode & safety gate).
    let local_cmd = { state().matcher.match_input(&trimmed) };
    if let Some(cmd) = local_cmd {
        return execute_instant(app, trimmed, cmd, origin, mode, already_confirmed).await;
    }

    // 2. High-level safety gate for model-planned turns (deny destructive shell / confirm payments, deletes, passwords).
    if !already_confirmed && mode != FreefallMode::Guide && mode != FreefallMode::DryRun {
        let intent_verdict = rule_check_intent(&trimmed);
        match intent_verdict.action {
            SafetyAction::Deny => {
                {
                    let mut held = state();
                    held.busy = false;
                    held.status.clear();
                    held.error = intent_verdict.reason.clone();
                }
                overlay::show_state(CompanionMood::Error, None, Some("Blocked".into()));
                emit_state();
                return Err(intent_verdict.reason);
            }
            SafetyAction::Confirm => {
                let confirm_id = format!("cfm-{}", uuid::Uuid::new_v4().simple());
                let view = PendingConfirmationView {
                    id: confirm_id,
                    summary: trimmed.chars().take(72).collect(),
                    reason: intent_verdict.reason,
                    expires_at_ms: now_epoch_ms() + CONFIRM_TTL_SECS * 1000,
                };
                {
                    let mut held = state();
                    held.busy = false;
                    held.status = "Waiting for confirmation…".into();
                    held.pending_confirm = Some(StoredConfirmation {
                        view,
                        action: PendingAction::Prompt(trimmed),
                        created_at: Instant::now(),
                    });
                }
                overlay::show_state(CompanionMood::Paused, None, Some("Confirm action".into()));
                emit_state();
                return Ok(snapshot_with_app(Some(&app)));
            }
            SafetyAction::Allow => {}
        }
    }

    // 3. Warm persistent local CLI engine path (Codex / Claude / ACP).
    let (engine_id, drive_consent, private_mode, speak_replies) = {
        let mut held = state();
        if !crate::engines::installed(&held.engine_id) {
            held.engine_id = default_engine_id();
        }
        (
            held.engine_id.clone(),
            held.drive_consent,
            held.private_mode,
            held.speak_replies,
        )
    };
    if mode == FreefallMode::Drive && !drive_consent {
        let message =
            "Drive mode needs consent. Enable \"Allow Drive mode\" in Settings → Agents → Desktop Copilot, or switch to Background, Dry-run, or Guide."
                .to_string();
        {
            let mut held = state();
            held.busy = false;
            held.status.clear();
            held.error = message.clone();
        }
        overlay::show_state(CompanionMood::Paused, None, Some("Drive consent required".into()));
        emit_state();
        return Err(message);
    }
    if !crate::engines::installed(&engine_id) {
        let message =
            "No local CLI engine found. Install Codex CLI or Claude Code CLI, then try again."
                .to_string();
        {
            let mut held = state();
            held.busy = false;
            held.error = message.clone();
            held.status.clear();
        }
        emit_state();
        return Err(message);
    }

    let run_id = format!("{RUN_PREFIX}{}", uuid::Uuid::new_v4().simple());
    {
        let mut held = state();
        held.busy = true;
        held.active_run = Some(run_id.clone());
        held.run_started = Some(origin.speech_ended_at);
        held.arbiter.reset();
        held.timings = Some(CopilotTimings {
            vad_pause_ms: origin.vad_pause_ms,
            transcribe_ms: origin.transcribe_ms,
            capture_ms: 0,
            start_of_action_ms: None,
            completed_action_ms: None,
            total_ms: None,
        });
        held.status = if private_mode {
            "Reading active app (Private mode)…".into()
        } else {
            "Capturing screen…".into()
        };
        held.error.clear();
        held.answer.clear();
    }
    overlay::show_state(CompanionMood::Thinking, None, Some("Thinking…".into()));
    emit_state();

    if matches!(mode, FreefallMode::Drive | FreefallMode::DryRun) {
        start_takeover_watcher();
    }

    // Capture primary display (unless Private mode is on) + macOS AX tree upfront.
    let capture_started = Instant::now();
    let (screenshot, ax_summary) = tokio::task::spawn_blocking(move || {
        let frame = if !private_mode && screen_recording_granted() {
            capture_frame(None).ok()
        } else {
            None
        };
        let ax = crate::computer_use::ax::app_state().ok();
        (frame, ax)
    })
    .await
    .map_err(|e| e.to_string())?;
    let capture_ms = capture_started.elapsed().as_millis() as u64;
    {
        let mut held = state();
        if let Some(timings) = held.timings.as_mut() {
            timings.capture_ms = capture_ms;
        }
    }

    let mut attachments = Vec::new();
    let mut prompt_sections = Vec::new();
    if let Some(frame) = screenshot {
        attachments.push(json!({
            "name": "desktop-screen.jpg",
            "mime_type": "image/jpeg",
            "data_url": format!("data:image/jpeg;base64,{}", frame.jpeg_b64),
        }));
        prompt_sections.push(format!(
            "[Current primary display: {} ({}×{} screenshot pixels; scale {}). Coordinates for computer_* tools use these screenshot pixels.]",
            frame.display.name, frame.width, frame.height, frame.display.scale
        ));
    }
    if let Some(tree) = ax_summary {
        let clipped: String = tree.chars().take(4000).collect();
        prompt_sections.push(format!(
            "[Frontmost app accessibility snapshot]\n{clipped}"
        ));
    }
    prompt_sections.push(format!("User request ({} mode): {trimmed}", mode.as_str()));

    let full_prompt = prompt_sections.join("\n\n");
    let conversation_id = format!("desktop-copilot-{engine_id}");
    let permission_mode = if mode == FreefallMode::Guide {
        "plan"
    } else {
        "accept-edits"
    };
    let collaboration_mode = if mode == FreefallMode::Guide {
        "plan"
    } else {
        "default"
    };

    let body = json!({
        "account": "desktop-copilot",
        "conversation_id": conversation_id,
        "prompt": full_prompt,
        "computer_use": true,
        "permission_mode": permission_mode,
        "collaboration_mode": collaboration_mode,
        "attachments": attachments,
        "engine": {
            "id": engine_id,
            "fresh": false,
        },
        "agent": {
            "name": "Desktop Copilot",
            "instructions": freefall_instructions(mode, private_mode, speak_replies),
        },
    });

    {
        let mut held = state();
        if held.active_run.as_deref() != Some(run_id.as_str()) {
            return Ok(snapshot_with_app(Some(&app)));
        }
        held.status = format!("Asking {}…", crate::engines::engine_name(&engine_id));
    }
    emit_state();

    if let Err(err) = crate::engines::runs::start(&app, run_id.clone(), body).await {
        {
            let mut held = state();
            if held.active_run.as_deref() == Some(run_id.as_str()) {
                held.busy = false;
                held.active_run = None;
                held.run_started = None;
                held.status.clear();
                held.error = err.clone();
            }
        }
        overlay::show_state(CompanionMood::Error, None, Some("Engine error".into()));
        emit_state();
        return Err(err);
    }

    Ok(snapshot_with_app(Some(&app)))
}

pub(super) async fn finish_voice_capture(app: AppHandle) -> Result<CopilotSnapshot, String> {
    let active = {
        let mut held = state();
        held.listening = false;
        held.voice.take()
    };
    let Some(voice) = active else {
        emit_state();
        return Ok(snapshot_with_app(Some(&app)));
    };
    voice.stopped.store(true, Ordering::SeqCst);
    voice.capture.stop();

    let samples = voice
        .samples
        .lock()
        .map(|buf| buf.clone())
        .unwrap_or_default();
    if samples.is_empty() {
        {
            let mut held = state();
            held.status.clear();
        }
        overlay::show_state(CompanionMood::Idle, None, None);
        emit_state();
        return Ok(snapshot_with_app(Some(&app)));
    }

    let (speech_ended_at, vad_pause_ms) = voice
        .detector
        .lock()
        .map(|d| {
            let ended = d.last_voiced_at().unwrap_or_else(Instant::now);
            (ended, d.silence_ms())
        })
        .unwrap_or_else(|_| (Instant::now(), 0));

    {
        let mut held = state();
        held.status = "Transcribing locally…".into();
        held.error.clear();
    }
    overlay::show_state(CompanionMood::Thinking, None, Some("Transcribing…".into()));
    emit_state();

    let transcribe_started = Instant::now();
    let pending_early = voice
        .early_task
        .lock()
        .ok()
        .and_then(|mut slot| slot.take());

    let transcription = if let Some(handle) = pending_early {
        match handle.await {
            Ok(Ok((text, provider))) if !text.trim().is_empty() => Ok((text, provider)),
            _ => crate::voice::dictation::transcribe_pcm_local(&app, &samples, None).await,
        }
    } else {
        crate::voice::dictation::transcribe_pcm_local(&app, &samples, None).await
    };

    match transcription {
        Ok((transcript, _provider)) => {
            let transcribe_ms = transcribe_started.elapsed().as_millis() as u64;
            let text = transcript.trim().to_string();
            if text.is_empty() {
                {
                    let mut held = state();
                    held.status = "Didn't catch that.".into();
                }
                overlay::show_state(CompanionMood::Idle, None, None);
                emit_state();
                return Ok(snapshot_with_app(Some(&app)));
            }
            run_prompt_internal(
                app,
                text,
                TurnOrigin {
                    speech_ended_at,
                    vad_pause_ms,
                    transcribe_ms,
                },
                false,
            )
            .await
        }
        Err(err) => {
            {
                let mut held = state();
                held.status.clear();
                held.error = err.clone();
            }
            overlay::show_state(CompanionMood::Error, None, Some("Voice error".into()));
            emit_state();
            Err(err)
        }
    }
}

#[tauri::command]
pub fn computer_use_annotations_snapshot(webview: Webview) -> Result<AnnotationsSnapshot, String> {
    check_allowed_window(&webview)?;
    Ok(annotations::snapshot_for_label(webview.label()))
}

#[tauri::command]
pub fn computer_use_copilot_state(
    app: AppHandle,
    webview: Webview,
) -> Result<CopilotSnapshot, String> {
    check_allowed_window(&webview)?;
    Ok(snapshot_with_app(Some(&app)))
}

#[tauri::command]
pub fn computer_use_copilot_toggle(
    app: AppHandle,
    webview: Webview,
) -> Result<CopilotSnapshot, String> {
    check_allowed_window(&webview)?;
    toggle_bar()?;
    Ok(snapshot_with_app(Some(&app)))
}

#[tauri::command]
pub fn computer_use_copilot_hide(
    app: AppHandle,
    webview: Webview,
) -> Result<CopilotSnapshot, String> {
    check_allowed_window(&webview)?;
    hide_bar();
    Ok(snapshot_with_app(Some(&app)))
}

#[tauri::command]
pub fn computer_use_copilot_set_config(
    app: AppHandle,
    webview: Webview,
    patch: CopilotConfigPatch,
) -> Result<CopilotSnapshot, String> {
    check_allowed_window(&webview)?;
    {
        let mut held = state();
        if let Some(engine_id) = patch.engine_id {
            if COPILOT_ENGINES.contains(&engine_id.as_str()) {
                held.engine_id = engine_id;
            }
        }
        if let Some(drive_consent) = patch.drive_consent {
            held.drive_consent = drive_consent;
            if !drive_consent && held.mode == FreefallMode::Drive {
                held.mode = FreefallMode::Background;
            }
        }
        if let Some(mode_raw) = patch.mode {
            if let Some(parsed) = FreefallMode::parse(&mode_raw) {
                held.mode = parsed;
            }
        }
        if let Some(private_mode) = patch.private_mode {
            held.private_mode = private_mode;
        }
        if let Some(speak_replies) = patch.speak_replies {
            held.speak_replies = speak_replies;
            if !speak_replies {
                speech_reply::stop();
            }
        }
    }
    emit_state();
    Ok(snapshot_with_app(Some(&app)))
}

#[tauri::command]
pub async fn computer_use_copilot_run(
    app: AppHandle,
    webview: Webview,
    prompt: String,
) -> Result<CopilotSnapshot, String> {
    check_allowed_window(&webview)?;
    run_prompt_internal(app, prompt, TurnOrigin::typed_now(), false).await
}

#[tauri::command]
pub async fn computer_use_copilot_confirm(
    app: AppHandle,
    webview: Webview,
    id: String,
    approve: bool,
) -> Result<CopilotSnapshot, String> {
    check_allowed_window(&webview)?;
    let (pending, mode) = {
        let mut held = state();
        let taken = held
            .pending_confirm
            .take()
            .filter(|c| c.view.id == id);
        if taken.is_none() {
            return Ok(snapshot_with_app(Some(&app)));
        }
        if !approve {
            held.status = "Cancelled.".into();
        }
        (taken, held.mode)
    };

    let Some(stored) = pending else {
        return Ok(snapshot_with_app(Some(&app)));
    };

    if !approve {
        overlay::show_state(CompanionMood::Idle, None, None);
        emit_state();
        return Ok(snapshot_with_app(Some(&app)));
    }

    match stored.action {
        PendingAction::Instant(cmd) => {
            execute_instant(app, stored.view.summary, cmd, TurnOrigin::typed_now(), mode, true).await
        }
        PendingAction::Prompt(prompt) => {
            run_prompt_internal(app, prompt, TurnOrigin::typed_now(), true).await
        }
    }
}

#[tauri::command]
pub fn computer_use_copilot_escape(
    app: AppHandle,
    webview: Webview,
) -> Result<CopilotSnapshot, String> {
    check_allowed_window(&webview)?;
    speech_reply::stop();
    annotations::clear();
    let decision = {
        let mut held = state();
        let busy = held.busy || held.listening || held.pending_confirm.is_some();
        held.arbiter.observe_escape(Instant::now(), busy)
    };
    match decision {
        ArbiterDecision::KillAll => {
            crate::computer_use::computer_use_stop(app.clone());
        }
        ArbiterDecision::Interrupt => {
            stop_active();
        }
        ArbiterDecision::Ignore => {}
    }
    Ok(snapshot_with_app(Some(&app)))
}

#[tauri::command]
pub fn computer_use_copilot_stop(
    app: AppHandle,
    webview: Webview,
) -> Result<CopilotSnapshot, String> {
    check_allowed_window(&webview)?;
    stop_active();
    Ok(snapshot_with_app(Some(&app)))
}

#[tauri::command]
pub fn computer_use_copilot_clear_annotations(
    app: AppHandle,
    webview: Webview,
) -> Result<CopilotSnapshot, String> {
    check_allowed_window(&webview)?;
    annotations::clear();
    Ok(snapshot_with_app(Some(&app)))
}

#[tauri::command]
pub fn computer_use_copilot_resize(webview: Webview, height: f64) -> Result<(), String> {
    check_allowed_window(&webview)?;
    let clamped = height.clamp(BAR_MIN_HEIGHT, BAR_MAX_HEIGHT);
    {
        let mut held = state();
        if (held.bar_height - clamped).abs() < 1.0 {
            return Ok(());
        }
        held.bar_height = clamped;
    }
    if let Some(app) = APP.get() {
        let handle = app.clone();
        app.run_on_main_thread(move || {
            if let Some(window) = handle.get_webview_window(LABEL) {
                // Top-edge anchored: notch/top-center island expands downward smoothly.
                let _ = window.set_size(tauri::LogicalSize::new(BAR_WIDTH, clamped));
            }
        })
        .map_err(|error| error.to_string())?;
    }
    Ok(())
}

pub(crate) async fn start_voice_capture_internal(app: AppHandle) -> Result<CopilotSnapshot, String> {
    speech_reply::stop();

    {
        let mut held = state();
        if let Some(prev) = held.voice.take() {
            prev.stopped.store(true, Ordering::SeqCst);
            if let Ok(mut slot) = prev.early_task.lock() {
                if let Some(handle) = slot.take() {
                    handle.abort();
                }
            }
            prev.capture.stop();
        }
    }

    let samples = Arc::new(Mutex::new(Vec::<i16>::with_capacity(SAMPLE_RATE as usize * 8)));
    let samples_sink = Arc::clone(&samples);
    let detector = Arc::new(Mutex::new(SpeechEndpointDetector::new()));
    let detector_vad = Arc::clone(&detector);
    let early_task: Arc<Mutex<Option<EarlyTranscribeTask>>> = Arc::new(Mutex::new(None));
    let early_task_vad = Arc::clone(&early_task);
    let stopped = Arc::new(AtomicBool::new(false));
    let stopped_vad = Arc::clone(&stopped);
    let vad_app = app.clone();
    let error_app = app.clone();

    let capture = crate::audio::start(
        AudioSource::Mic,
        move |chunk| {
            if stopped_vad.load(Ordering::SeqCst) {
                return;
            }
            let sample_len = if let Ok(mut buf) = samples_sink.lock() {
                if buf.len() < MAX_VOICE_SAMPLES {
                    let room = MAX_VOICE_SAMPLES - buf.len();
                    let take = room.min(chunk.samples.len());
                    buf.extend_from_slice(&chunk.samples[..take]);
                }
                buf.len()
            } else {
                0
            };
            let decision = detector_vad
                .lock()
                .map(|mut d| d.push_chunk(&chunk.samples, Instant::now()))
                .unwrap_or(VadDecision::Idle);
            match decision {
                VadDecision::Speaking => {
                    if let Ok(mut slot) = early_task_vad.lock() {
                        if let Some(handle) = slot.take() {
                            handle.abort();
                        }
                    }
                }
                VadDecision::EarlyTranscribe => {
                    if sample_len > 0
                        && sample_len <= MAX_SPECULATIVE_SAMPLES
                        && crate::voice::whisper_server::warm_server_enabled(&vad_app)
                    {
                        if let Ok(snapshot) = samples_sink.lock().map(|b| b.clone()) {
                            let app_early = vad_app.clone();
                            let handle = tauri::async_runtime::spawn(async move {
                                crate::voice::dictation::transcribe_pcm_local(
                                    &app_early, &snapshot, None,
                                )
                                .await
                            });
                            if let Ok(mut slot) = early_task_vad.lock() {
                                if let Some(prev) = slot.replace(handle) {
                                    prev.abort();
                                }
                            }
                        }
                    }
                }
                VadDecision::EndOfSpeech => {
                    if !stopped_vad.swap(true, Ordering::SeqCst) {
                        let app_clone = vad_app.clone();
                        tauri::async_runtime::spawn(async move {
                            let _ = finish_voice_capture(app_clone).await;
                        });
                    }
                }
                VadDecision::Idle => {}
            }
        },
        move |err| {
            let mut held = state();
            held.listening = false;
            held.voice = None;
            held.status.clear();
            held.error = err.to_string();
            drop(held);
            overlay::show_state(CompanionMood::Error, None, Some("Mic error".into()));
            let _ = error_app.emit(STATE_EVENT, snapshot_with_app(Some(&error_app)));
        },
    )
    .map_err(|error| error.to_string())?;

    {
        let mut held = state();
        held.listening = true;
        held.status = "Listening…".into();
        held.error.clear();
        held.voice = Some(ActiveVoice {
            capture,
            samples,
            detector,
            early_task,
            stopped,
        });
    }
    overlay::show_state(CompanionMood::Listening, None, Some("Listening…".into()));
    super::super::win_platform::set_edge_glow(true, false);
    emit_state();
    Ok(snapshot_with_app(Some(&app)))
}

#[tauri::command]
pub async fn computer_use_copilot_voice_start(
    app: AppHandle,
    webview: Webview,
) -> Result<CopilotSnapshot, String> {
    check_allowed_window(&webview)?;
    start_voice_capture_internal(app).await
}

#[tauri::command]
pub async fn computer_use_copilot_voice_stop(
    app: AppHandle,
    webview: Webview,
) -> Result<CopilotSnapshot, String> {
    check_allowed_window(&webview)?;
    super::super::win_platform::set_edge_glow(false, false);
    finish_voice_capture(app).await
}

#[tauri::command]
pub fn computer_use_buddy_hotkeys_get(
    webview: Webview,
) -> Result<super::super::hotkeys::HotkeyConfig, String> {
    check_allowed_window(&webview)?;
    Ok(super::super::hotkeys::config())
}

#[tauri::command]
pub fn computer_use_buddy_hotkeys_set(
    webview: Webview,
    config: super::super::hotkeys::HotkeyConfig,
) -> Result<super::super::hotkeys::HotkeyConfig, String> {
    check_allowed_window(&webview)?;
    Ok(super::super::hotkeys::set_config(config))
}

#[tauri::command]
pub fn computer_use_buddy_tts_get(webview: Webview) -> Result<serde_json::Value, String> {
    check_allowed_window(&webview)?;
    Ok(serde_json::json!({
        "config": super::super::tts::config(),
        "keys": super::super::tts::byo_key_status(),
    }))
}

#[tauri::command]
pub fn computer_use_buddy_tts_set(
    webview: Webview,
    config: super::super::tts::TtsConfig,
) -> Result<super::super::tts::TtsConfig, String> {
    check_allowed_window(&webview)?;
    Ok(super::super::tts::set_config(config))
}

#[tauri::command]
pub fn computer_use_buddy_tts_set_key(
    webview: Webview,
    provider: String,
    key: String,
) -> Result<serde_json::Value, String> {
    check_allowed_window(&webview)?;
    super::super::tts::set_byo_key(&provider, &key)?;
    Ok(super::super::tts::byo_key_status())
}

#[tauri::command]
pub fn computer_use_buddy_notch_geometry(
    webview: Webview,
) -> Result<super::super::win_platform::NotchGeometry, String> {
    check_allowed_window(&webview)?;
    Ok(super::super::win_platform::notch_geometry())
}

#[tauri::command]
pub fn computer_use_buddy_card_snapshot(
    webview: Webview,
) -> Result<super::super::rich_card::RichCardSnapshot, String> {
    check_allowed_window(&webview)?;
    Ok(super::super::rich_card::snapshot())
}

#[tauri::command]
pub fn computer_use_buddy_card_dismiss(webview: Webview) -> Result<(), String> {
    check_allowed_window(&webview)?;
    super::super::rich_card::dismiss();
    Ok(())
}

#[tauri::command]
pub async fn computer_use_buddy_card_ask_part(
    app: AppHandle,
    webview: Webview,
    part_label: String,
    description: Option<String>,
) -> Result<CopilotSnapshot, String> {
    check_allowed_window(&webview)?;
    let prompt = match description.filter(|d| !d.trim().is_empty()) {
        Some(d) => format!("Explain the \"{part_label}\" part we just clicked ({d}) in 2 short sentences."),
        None => format!("Explain the \"{part_label}\" part I just clicked in 2 short sentences."),
    };
    show_bar(false)?;
    computer_use_copilot_run(app, webview, prompt).await
}

#[tauri::command]
pub fn computer_use_buddy_card_show_demo(
    webview: Webview,
    kind: String,
) -> Result<String, String> {
    check_allowed_window(&webview)?;
    use super::super::rich_card::{self, RichCardPayload, Scene3dObject, Scene3dShape, Scene3dSpec};
    match kind.as_str() {
        "diagram" => rich_card::show(RichCardPayload::Diagram {
            title: "Buddy Rendering Pipeline".into(),
            mermaid: "flowchart LR\n  Voice[Ctrl+Option Voice] --> Whisper[Local Whisper]\n  Whisper --> Buddy[Buddy Engine]\n  Buddy --> Overlay[2D SVG + KaTeX]\n  Buddy --> Card[Mermaid / Image / 3D]".into(),
            sketch: true,
            caption: Some("Toggle sketch mode or drag anywhere on screen.".into()),
        }),
        "scene3d" => rich_card::show(RichCardPayload::Scene3d {
            title: "4-Stroke Piston Assembly".into(),
            caption: Some("Drag to orbit · slide Explode · click any part to ask Buddy.".into()),
            spec: Scene3dSpec {
                camera: [4.2, 3.0, 5.2],
                background: None,
                auto_rotate: true,
                explode_enabled: true,
                objects: vec![
                    Scene3dObject {
                        id: "cylinder".into(),
                        label: "Cylinder Block".into(),
                        description: Some("Encloses the combustion chamber.".into()),
                        shape: Scene3dShape::Cylinder { radius_top: 1.05, radius_bottom: 1.05, height: 1.9 },
                        position: [0.0, 0.2, 0.0],
                        rotation: [0.0, 0.0, 0.0],
                        scale: [1.0, 1.0, 1.0],
                        color: "#64748b".into(),
                        opacity: Some(0.45),
                        metalness: Some(0.5),
                        roughness: Some(0.35),
                        wireframe: false,
                        explode_offset: Some([0.0, 0.0, 0.0]),
                        spin_y: None,
                    },
                    Scene3dObject {
                        id: "piston".into(),
                        label: "Piston Head".into(),
                        description: Some("Moves up and down to compress air-fuel mixture.".into()),
                        shape: Scene3dShape::Cylinder { radius_top: 0.92, radius_bottom: 0.92, height: 0.6 },
                        position: [0.0, 0.55, 0.0],
                        rotation: [0.0, 0.0, 0.0],
                        scale: [1.0, 1.0, 1.0],
                        color: "#60a5fa".into(),
                        opacity: None,
                        metalness: Some(0.75),
                        roughness: Some(0.25),
                        wireframe: false,
                        explode_offset: Some([0.0, 1.15, 0.0]),
                        spin_y: None,
                    },
                    Scene3dObject {
                        id: "rod".into(),
                        label: "Connecting Rod".into(),
                        description: Some("Links the piston to the crankshaft.".into()),
                        shape: Scene3dShape::Box { size: [0.22, 1.35, 0.22] },
                        position: [0.0, -0.35, 0.0],
                        rotation: [0.0, 0.0, 0.14],
                        scale: [1.0, 1.0, 1.0],
                        color: "#f59e0b".into(),
                        opacity: None,
                        metalness: Some(0.6),
                        roughness: Some(0.3),
                        wireframe: false,
                        explode_offset: Some([0.8, -0.25, 0.0]),
                        spin_y: None,
                    },
                    Scene3dObject {
                        id: "crank".into(),
                        label: "Crankshaft".into(),
                        description: Some("Converts linear motion into rotational torque.".into()),
                        shape: Scene3dShape::Torus { radius: 0.62, tube: 0.15 },
                        position: [0.0, -1.1, 0.0],
                        rotation: [0.0, 1.57, 0.0],
                        scale: [1.0, 1.0, 1.0],
                        color: "#34d399".into(),
                        opacity: None,
                        metalness: Some(0.8),
                        roughness: Some(0.22),
                        wireframe: false,
                        explode_offset: Some([0.0, -1.1, 0.0]),
                        spin_y: Some(0.8),
                    },
                ],
            },
        }),
        "image" => {
            // Generate a crisp tiny 240×120 PNG gradient card directly in RAM for zero-dependency verification.
            let mut img = image::RgbaImage::new(320, 180);
            for (x, y, px) in img.enumerate_pixels_mut() {
                let r = (24 + (x * 90) / 320) as u8;
                let g = (38 + (y * 120) / 180) as u8;
                let b = (92 + (x * 130) / 320) as u8;
                *px = image::Rgba([r, g, b, 255]);
            }
            let mut buf = std::io::Cursor::new(Vec::new());
            img.write_to(&mut buf, image::ImageFormat::Png)
                .map_err(|e| e.to_string())?;
            let b64 = base64::Engine::encode(
                &base64::engine::general_purpose::STANDARD,
                buf.into_inner(),
            );
            rich_card::show(RichCardPayload::Image {
                title: "Rendered Sample Image".into(),
                data_url: format!("data:image/png;base64,{b64}"),
                caption: Some("Rendered locally into a draggable card (PNG/WebP/JPEG/GIF).".into()),
            })
        }
        other => Err(format!("Unknown demo card kind: {other}")),
    }
}

#[tauri::command]
pub fn computer_use_buddy_test_math(webview: Webview) -> Result<String, String> {
    check_allowed_window(&webview)?;
    let (_, fw, fh) = display_geometry(None)?;
    let cx = f64::from(fw) * 0.5;
    let cy = f64::from(fh) * 0.36;

    // 1. Crisp sanitized SVG 3-4-5 right triangle with right-angle marker and non-overlapping labels.
    let triangle_svg = r##"<svg viewBox="0 0 360 270" xmlns="http://www.w3.org/2000/svg">
  <rect x="64" y="100" width="96" height="96" fill="rgba(59,130,246,0.14)" stroke="#60a5fa" stroke-width="1.5" stroke-dasharray="4 3"/>
  <rect x="160" y="196" width="128" height="44" fill="rgba(52,211,153,0.12)" stroke="#34d399" stroke-width="1.5" stroke-dasharray="4 3"/>
  <polygon points="160,100 160,196 288,196" fill="rgba(96,165,250,0.20)" stroke="none"/>
  <line x1="160" y1="100" x2="160" y2="196" stroke="#60a5fa" stroke-width="4" stroke-linecap="round"/>
  <line x1="160" y1="196" x2="288" y2="196" stroke="#34d399" stroke-width="4" stroke-linecap="round"/>
  <line x1="160" y1="100" x2="288" y2="196" stroke="#f59e0b" stroke-width="4.5" stroke-linecap="round"/>
  <polyline points="160,180 176,180 176,196" fill="none" stroke="#f8fafc" stroke-width="2.5"/>
  <text x="112" y="142" fill="#93c5fd" font-family="system-ui, sans-serif" font-size="16" font-weight="700" text-anchor="middle">a = 3</text>
  <text x="112" y="164" fill="#60a5fa" font-family="system-ui, sans-serif" font-size="13" text-anchor="middle">a² = 9</text>
  <text x="224" y="223" fill="#6ee7b7" font-family="system-ui, sans-serif" font-size="15" font-weight="700" text-anchor="middle">b = 4  (b² = 16)</text>
  <text x="234" y="138" fill="#fcd34d" font-family="system-ui, sans-serif" font-size="17" font-weight="700">c = 5</text>
  <text x="234" y="156" fill="#fbbf24" font-family="system-ui, sans-serif" font-size="12">(c² = 25)</text>
  <text x="180" y="34" fill="#f8fafc" font-family="system-ui, sans-serif" font-size="16" font-weight="600" text-anchor="middle">3-4-5 Right Triangle (90°)</text>
  <text x="180" y="54" fill="#94a3b8" font-family="system-ui, sans-serif" font-size="12" text-anchor="middle">Sum of legs squared equals hypotenuse squared</text>
</svg>"##;

    let _ = annotations::add_from_frame(annotations::DrawInput {
        kind: annotations::AnnotationKind::Svg,
        x: cx - 320.0,
        y: cy - 110.0,
        width: Some(360.0),
        height: Some(270.0),
        svg: Some(triangle_svg.into()),
        text: Some("Right Triangle (sanitized SVG)".into()),
        color: Some("blue".into()),
        clear_previous: true,
        keep: true,
        anchor: false,
        ..Default::default()
    })?;

    // 2. Real KaTeX Pythagorean Theorem proof card.
    let _ = annotations::add_from_frame(annotations::DrawInput {
        kind: annotations::AnnotationKind::Math,
        x: cx + 90.0,
        y: cy - 60.0,
        latex: Some(
            r"\begin{aligned} a^2 + b^2 &= c^2 \\ 3^2 + 4^2 &= 5^2 \\ 9 + 16 &= 25 \;\checkmark \end{aligned}"
                .into(),
        ),
        text: Some("Pythagorean Theorem (KaTeX)".into()),
        color: Some("amber".into()),
        clear_previous: false,
        keep: true,
        anchor: false,
        ..Default::default()
    })?;

    // 3. Curved sketchy arrow connecting the hypotenuse c to the theorem equation.
    annotations::add_from_frame(annotations::DrawInput {
        kind: annotations::AnnotationKind::Arrow,
        x: cx + 90.0,
        y: cy + 12.0,
        to_x: Some(cx - 88.0),
        to_y: Some(cy + 40.0),
        text: Some("hypotenuse c".into()),
        color: Some("amber".into()),
        sketchy: true,
        clear_previous: false,
        keep: true,
        anchor: false,
        ..Default::default()
    })
}

#[tauri::command]
pub fn computer_use_buddy_proactive_snapshot(
    webview: Webview,
) -> Result<super::super::proactive::ProactiveSnapshot, String> {
    check_allowed_window(&webview)?;
    Ok(super::super::proactive::snapshot())
}

#[tauri::command]
pub fn computer_use_buddy_proactive_update(
    webview: Webview,
    morning_scan_enabled: Option<bool>,
    morning_hour: Option<u8>,
    sources: Option<super::super::proactive::ProactiveSources>,
) -> Result<super::super::proactive::ProactiveSnapshot, String> {
    check_allowed_window(&webview)?;
    Ok(super::super::proactive::update_settings(
        morning_scan_enabled,
        morning_hour,
        sources,
    ))
}

#[tauri::command]
pub fn computer_use_buddy_proactive_scan(
    webview: Webview,
) -> Result<super::super::proactive::ProactiveSnapshot, String> {
    check_allowed_window(&webview)?;
    Ok(super::super::proactive::run_local_scan())
}

#[tauri::command]
pub async fn computer_use_buddy_proactive_confirm(
    app: AppHandle,
    webview: Webview,
    id: String,
) -> Result<CopilotSnapshot, String> {
    check_allowed_window(&webview)?;
    let prompt = super::super::proactive::confirm_card(&id)?;
    show_bar(false)?;
    computer_use_copilot_run(app, webview, prompt).await
}

#[tauri::command]
pub fn computer_use_buddy_proactive_dismiss(
    webview: Webview,
    id: String,
) -> Result<super::super::proactive::ProactiveSnapshot, String> {
    check_allowed_window(&webview)?;
    Ok(super::super::proactive::dismiss_card(&id))
}

#[tauri::command]
pub fn computer_use_buddy_account_upsert(
    webview: Webview,
    slot: super::super::proactive::ConnectorAccountSlot,
) -> Result<super::super::proactive::ProactiveSnapshot, String> {
    check_allowed_window(&webview)?;
    super::super::proactive::upsert_account_slot(slot)
}

#[tauri::command]
pub fn computer_use_buddy_account_remove(
    webview: Webview,
    id: String,
) -> Result<super::super::proactive::ProactiveSnapshot, String> {
    check_allowed_window(&webview)?;
    Ok(super::super::proactive::remove_account_slot(&id))
}

#[tauri::command]
pub fn computer_use_buddy_routine_upsert(
    webview: Webview,
    routine: super::super::proactive::BuddyRoutine,
) -> Result<super::super::proactive::ProactiveSnapshot, String> {
    check_allowed_window(&webview)?;
    super::super::proactive::upsert_routine(routine)
}

#[tauri::command]
pub fn computer_use_buddy_routine_remove(
    webview: Webview,
    id: String,
) -> Result<super::super::proactive::ProactiveSnapshot, String> {
    check_allowed_window(&webview)?;
    Ok(super::super::proactive::remove_routine(&id))
}

#[tauri::command]
pub fn computer_use_buddy_bridge_status(
    webview: Webview,
) -> Result<super::super::browser_bridge::BrowserBridgeStatus, String> {
    check_allowed_window(&webview)?;
    Ok(super::super::browser_bridge::status())
}

#[tauri::command]
pub fn computer_use_buddy_bridge_start(
    webview: Webview,
) -> Result<super::super::browser_bridge::BrowserBridgeStatus, String> {
    check_allowed_window(&webview)?;
    super::super::browser_bridge::start()
}

#[tauri::command]
pub fn computer_use_buddy_bridge_token(webview: Webview) -> Result<String, String> {
    if !crate::browser::app_windows::is_person_window(webview.label()) {
        return Err("Only main Misty windows can view the pairing token.".into());
    }
    Ok(super::super::browser_bridge::pairing_token())
}

#[tauri::command]
pub fn computer_use_buddy_bridge_rotate(
    webview: Webview,
) -> Result<super::super::browser_bridge::BrowserBridgeStatus, String> {
    if !crate::browser::app_windows::is_person_window(webview.label()) {
        return Err("Only main Misty windows can rotate the pairing token.".into());
    }
    Ok(super::super::browser_bridge::rotate_token())
}

#[tauri::command]
pub fn computer_use_buddy_dom_anchor_update(
    webview: Webview,
    selector: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    viewport_width: Option<f64>,
    viewport_height: Option<f64>,
) -> Result<usize, String> {
    check_allowed_window(&webview)?;
    let clip = match (viewport_width, viewport_height) {
        (Some(vw), Some(vh)) if vw > 0.0 && vh > 0.0 => Some(annotations::ClipRect {
            x: 0.0,
            y: 0.0,
            width: vw,
            height: vh,
        }),
        _ => None,
    };
    Ok(super::super::sticky::update_dom_rect(
        &selector,
        x,
        y,
        width.max(4.0),
        height.max(4.0),
        clip,
    ))
}

#[tauri::command]
pub fn computer_use_buddy_draw_mode(webview: Webview, active: bool) -> Result<bool, String> {
    check_allowed_window(&webview)?;
    annotations::set_draw_mode(active)
}

#[tauri::command]
pub async fn computer_use_buddy_submit_drawing(
    app: AppHandle,
    webview: Webview,
    strokes: Vec<annotations::UserStroke>,
    prompt: Option<String>,
) -> Result<CopilotSnapshot, String> {
    check_allowed_window(&webview)?;
    let region_ctx = annotations::commit_user_strokes(strokes)?;
    show_bar(true)?;
    let user_text = prompt.unwrap_or_default().trim().to_string();
    let combined = match (region_ctx, user_text.is_empty()) {
        (Some(ctx), true) => format!("{ctx} What is inside this circled area and how can you help with it?"),
        (Some(ctx), false) => format!("{ctx} User request: {user_text}"),
        (None, false) => user_text,
        (None, true) => return Ok(snapshot_with_app(Some(&app))),
    };
    computer_use_copilot_run(app, webview, combined).await
}
