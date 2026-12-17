// Adapted from Freefall (MIT, Copyright (c) 2026 Walid Boulanouar) voice & screen agent architecture.
//! Tauri controls and local Copilot turn handling.
use super::*;

fn check_allowed_window(webview: &Webview) -> Result<(), String> {
    let label = webview.label();
    if label == LABEL
        || label == annotations::LABEL
        || crate::browser::app_windows::is_person_window(label)
    {
        Ok(())
    } else {
        Err("Only Misty windows can control Desktop Copilot.".into())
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

async fn finish_voice_capture(app: AppHandle) -> Result<CopilotSnapshot, String> {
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
    Ok(annotations::snapshot())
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
            if matches!(engine_id.as_str(), "codex" | "claude" | "agy" | "grok") {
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
                let scale = window.scale_factor().unwrap_or(1.0);
                let current_pos = window.outer_position().ok();
                let current_size = window.outer_size().ok();
                let _ = window.set_size(tauri::LogicalSize::new(BAR_WIDTH, clamped));
                if let (Some(pos), Some(size)) = (current_pos, current_size) {
                    let old_h = f64::from(size.height) / scale;
                    let old_x = f64::from(pos.x) / scale;
                    let old_y = f64::from(pos.y) / scale;
                    let next_y = (old_y + (old_h - clamped)).max(24.0);
                    let _ = window.set_position(tauri::LogicalPosition::new(old_x, next_y));
                }
            }
        })
        .map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub async fn computer_use_copilot_voice_start(
    app: AppHandle,
    webview: Webview,
) -> Result<CopilotSnapshot, String> {
    check_allowed_window(&webview)?;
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
    emit_state();
    Ok(snapshot_with_app(Some(&app)))
}

#[tauri::command]
pub async fn computer_use_copilot_voice_stop(
    app: AppHandle,
    webview: Webview,
) -> Result<CopilotSnapshot, String> {
    check_allowed_window(&webview)?;
    finish_voice_capture(app).await
}
