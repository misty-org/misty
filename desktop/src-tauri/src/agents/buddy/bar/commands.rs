// Voice & screen agent architecture.
//! Tauri controls and local Buddy turn handling.
use super::*;

pub(super) fn check_allowed_window(webview: &Webview) -> Result<(), String> {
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

async fn execute_instant(
    app: AppHandle,
    cmd: LocalCommand,
    asked_at: Instant,
    mode: BuddyMode,
    already_confirmed: bool,
) -> Result<BuddySnapshot, String> {
    let drive_consent = state().drive_consent;
    if let Err(reason) = check_mode(
        mode,
        cmd.is_acting(),
        cmd.requires_drive_input(),
        drive_consent,
    ) {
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

    let outcome = if mode == BuddyMode::DryRun && cmd.is_acting() {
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
    let completed_action_ms = asked_at.elapsed().as_millis() as u64;
    {
        let mut held = state();
        held.busy = false;
        match outcome {
            Ok(message) => {
                held.matcher.record_completed(&cmd);
                held.status = format!("{message} ({completed_action_ms} ms)");
                held.answer.clear();
                held.error.clear();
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
    asked_at: Instant,
    already_confirmed: bool,
) -> Result<BuddySnapshot, String> {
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
        (held.active_run.take(), held.mode)
    };
    if let Some(run_id) = prior_run {
        let _ = crate::engines::runs::cancel(&run_id);
    }

    // 1. Instant local fast-path (runs through Buddy mode & safety gate).
    let local_cmd = { state().matcher.match_input(&trimmed) };
    if let Some(cmd) = local_cmd {
        return execute_instant(app, cmd, asked_at, mode, already_confirmed).await;
    }

    // 2. High-level safety gate for model-planned turns (deny destructive shell / confirm payments, deletes, passwords).
    if !already_confirmed && mode != BuddyMode::Guide && mode != BuddyMode::DryRun {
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
    let (engine_id, current_chat, drive_consent, private_mode, speak_replies) = {
        let mut held = state();
        if !crate::engines::installed(&held.engine_id) {
            held.engine_id = default_engine_id();
        }
        (
            held.engine_id.clone(),
            held.chat.clone(),
            held.drive_consent,
            held.private_mode,
            held.speak_replies,
        )
    };
    if mode == BuddyMode::Drive && !drive_consent {
        let message =
            "Drive mode needs consent. Enable \"Allow Drive mode\" in Hub → Agents → Buddy, or switch to Background, Dry-run, or Guide."
                .to_string();
        {
            let mut held = state();
            held.busy = false;
            held.status.clear();
            held.error = message.clone();
        }
        overlay::show_state(
            CompanionMood::Paused,
            None,
            Some("Drive consent required".into()),
        );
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

    let chat = chat_for_turn(&current_chat, &engine_id);
    if works_in_panel(&chat) {
        return Err(refuse_while_working());
    }

    let run_id = format!("{RUN_PREFIX}{}", uuid::Uuid::new_v4().simple());
    {
        let mut held = state();
        held.busy = true;
        held.active_run = Some(run_id.clone());
        held.arbiter.reset();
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

    if matches!(mode, BuddyMode::Drive | BuddyMode::DryRun) {
        start_takeover_watcher();
    }

    // Capture primary display (unless Private mode is on) + macOS AX tree upfront.
    let (screenshot, ax_summary) = tokio::task::spawn_blocking(move || {
        let frame = if !private_mode && screen_recording_granted() {
            capture_frame(None).ok()
        } else {
            None
        };
        let ax = crate::buddy::ax::app_state().ok();
        (frame, ax)
    })
    .await
    .map_err(|e| e.to_string())?;

    let started_at_ms = now_epoch_ms();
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
        prompt_sections.push(format!("[Frontmost app accessibility snapshot]\n{clipped}"));
    }
    prompt_sections.push(format!("User request ({} mode): {trimmed}", mode.as_str()));

    let full_prompt = prompt_sections.join("\n\n");
    // Buddy always has Full access where its agent offers it. What still asks is decided by the gate and `press_gate`.
    let permission_mode = if mode == BuddyMode::Guide {
        "plan"
    } else if crate::engines::modes::offered_by_id(&engine_id)
        .iter()
        .any(|offered| offered.kind == crate::engines::modes::ModeKind::NoAsking)
    {
        "full-access"
    } else {
        "accept-edits"
    };
    let collaboration_mode = if mode == BuddyMode::Guide {
        "plan"
    } else {
        "default"
    };

    let body = json!({
        "account": chat.account,
        "conversation_id": chat.id,
        "prompt": full_prompt,
        "said": trimmed,
        "buddy": true,
        "permission_mode": permission_mode,
        "collaboration_mode": collaboration_mode,
        "attachments": attachments,
        "engine": {
            "id": engine_id,
            "fresh": false,
        },
        "agent": {
            "name": "Buddy",
            "instructions": buddy_instructions(mode, private_mode, speak_replies),
        },
    });

    // Something typed in the panel while the screen was read goes first.
    let typed_first = works_in_panel(&chat);
    let stopped = {
        let mut held = state();
        let stopped = held.active_run.as_deref() != Some(run_id.as_str());
        if !stopped && typed_first {
            held.active_run = None;
        } else if !stopped {
            held.status = format!("Asking {}…", crate::engines::engine_name(&engine_id));
        }
        stopped
    };
    if stopped {
        return Ok(snapshot_with_app(Some(&app)));
    }
    if typed_first {
        return Err(refuse_while_working());
    }
    emit_state();

    crate::agents::run_control::local_runs::note_account(&run_id, &chat.account);
    if let Err(err) = crate::engines::runs::start(&app, run_id.clone(), body).await {
        {
            let mut held = state();
            if held.active_run.as_deref() == Some(run_id.as_str()) {
                held.busy = false;
                held.active_run = None;
                held.status.clear();
                held.error = err.clone();
            }
        }
        overlay::show_state(CompanionMood::Error, None, Some("Engine error".into()));
        emit_state();
        return Err(err);
    }

    // A window puts the turn into its chat, where the panel shows it and the next message goes on from it.
    let remembers = {
        let mut held = state();
        let before = held.remembered();
        // The person may have opened another chat meanwhile.
        if held.chat == current_chat {
            held.chat = chat.clone();
        }
        held.turns.push(BuddyTurn {
            run_id,
            prompt: trimmed,
            started_at_ms,
            chat,
        });
        let over = held.turns.len().saturating_sub(MOST_TURNS_WAITING);
        held.turns.drain(..over);
        let now = held.remembered();
        (now != before).then_some(now)
    };
    if let Some(now) = remembers {
        remember(&now);
    }
    emit_state();

    Ok(snapshot_with_app(Some(&app)))
}

/// The chat the next turn goes into: the one Buddy is in, or a new one when there is none for this agent.
fn chat_for_turn(current: &BuddyChat, engine_id: &str) -> BuddyChat {
    let account = if current.account.is_empty() {
        crate::host::signed_account().unwrap_or_else(|| "local".into())
    } else {
        current.account.clone()
    };
    let id = if current.id.is_empty() || current.engine != engine_id {
        let random = uuid::Uuid::new_v4().simple().to_string();
        format!("sess_{}", &random[..16])
    } else {
        current.id.clone()
    };
    BuddyChat {
        account,
        id,
        engine: engine_id.to_owned(),
    }
}

/// Whether something typed in the panel is still being answered in this chat.
fn works_in_panel(chat: &BuddyChat) -> bool {
    crate::engines::runs::has_other_live_turn(&chat.account, &chat.id, RUN_PREFIX)
}

fn refuse_while_working() -> String {
    let message =
        "Buddy is still answering in its panel. Wait for it, or stop it there.".to_string();
    {
        let mut held = state();
        held.busy = false;
        held.status.clear();
        held.error = message.clone();
    }
    overlay::show_state(CompanionMood::Paused, None, Some("Still answering".into()));
    emit_state();
    message
}

pub(super) async fn finish_voice_capture(app: AppHandle) -> Result<BuddySnapshot, String> {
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

    let speech_ended_at = voice
        .detector
        .lock()
        .ok()
        .and_then(|d| d.last_voiced_at())
        .unwrap_or_else(Instant::now);

    {
        let mut held = state();
        held.status = "Transcribing locally…".into();
        held.error.clear();
    }
    overlay::show_state(CompanionMood::Thinking, None, Some("Transcribing…".into()));
    emit_state();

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
            run_prompt_internal(app, text, speech_ended_at, false).await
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
pub fn buddy_annotations_snapshot(webview: Webview) -> Result<AnnotationsSnapshot, String> {
    check_allowed_window(&webview)?;
    Ok(annotations::snapshot_for_label(webview.label()))
}

#[tauri::command]
pub fn buddy_bar_state(app: AppHandle, webview: Webview) -> Result<BuddySnapshot, String> {
    check_allowed_window(&webview)?;
    Ok(snapshot_with_app(Some(&app)))
}

#[tauri::command]
pub fn buddy_bar_toggle(app: AppHandle, webview: Webview) -> Result<BuddySnapshot, String> {
    check_allowed_window(&webview)?;
    toggle_bar()?;
    Ok(snapshot_with_app(Some(&app)))
}

#[tauri::command]
pub fn buddy_bar_hide(app: AppHandle, webview: Webview) -> Result<BuddySnapshot, String> {
    check_allowed_window(&webview)?;
    hide_bar();
    Ok(snapshot_with_app(Some(&app)))
}

#[tauri::command]
pub fn buddy_bar_set_config(
    app: AppHandle,
    webview: Webview,
    patch: BuddyConfigPatch,
) -> Result<BuddySnapshot, String> {
    check_allowed_window(&webview)?;
    let remembers = {
        let mut held = state();
        let before = held.remembered();
        if let Some(name) = patch.name {
            held.name = normalize_buddy_name(&name);
        }
        if let Some(chat) = patch.chat {
            held.chat = chat;
            held.settle_engine();
        }
        if let Some(engine_id) = patch.usual_engine_id.filter(|id| is_buddy_engine(id)) {
            held.usual_engine = Some(engine_id);
            held.settle_engine();
        }
        if let Some(engine_id) = patch.engine_id.filter(|id| is_buddy_engine(id)) {
            held.pick_engine(engine_id);
        }
        if let Some(kept) = patch.kept_turns {
            held.turns.retain(|turn| !kept.contains(&turn.run_id));
        }
        if let Some(drive_consent) = patch.drive_consent {
            held.drive_consent = drive_consent;
            if !drive_consent && held.mode == BuddyMode::Drive {
                held.mode = BuddyMode::Background;
            }
        }
        if let Some(mode_raw) = patch.mode {
            if let Some(parsed) = BuddyMode::parse(&mode_raw) {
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
        let now = held.remembered();
        (now != before).then_some(now)
    };
    if let Some(now) = remembers {
        remember(&now);
    }
    emit_state();
    Ok(snapshot_with_app(Some(&app)))
}

#[tauri::command]
pub async fn buddy_bar_run(
    app: AppHandle,
    webview: Webview,
    prompt: String,
) -> Result<BuddySnapshot, String> {
    check_allowed_window(&webview)?;
    run_prompt_internal(app, prompt, Instant::now(), false).await
}

#[tauri::command]
pub async fn buddy_bar_confirm(
    app: AppHandle,
    webview: Webview,
    id: String,
    approve: bool,
) -> Result<BuddySnapshot, String> {
    check_allowed_window(&webview)?;
    let (pending, mode) = {
        let mut held = state();
        let taken = held.pending_confirm.take().filter(|c| c.view.id == id);
        if taken.is_some() && !approve {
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
        PendingAction::Instant(cmd) => execute_instant(app, cmd, Instant::now(), mode, true).await,
        PendingAction::Prompt(prompt) => {
            run_prompt_internal(app, prompt, Instant::now(), true).await
        }
    }
}

#[tauri::command]
pub fn buddy_bar_escape(app: AppHandle, webview: Webview) -> Result<BuddySnapshot, String> {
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
            crate::buddy::buddy_stop();
        }
        ArbiterDecision::Interrupt => {
            stop_active();
        }
        ArbiterDecision::Ignore => {}
    }
    Ok(snapshot_with_app(Some(&app)))
}

#[tauri::command]
pub fn buddy_bar_stop(app: AppHandle, webview: Webview) -> Result<BuddySnapshot, String> {
    check_allowed_window(&webview)?;
    stop_active();
    Ok(snapshot_with_app(Some(&app)))
}

#[tauri::command]
pub fn buddy_bar_clear_annotations(
    app: AppHandle,
    webview: Webview,
) -> Result<BuddySnapshot, String> {
    check_allowed_window(&webview)?;
    annotations::clear();
    Ok(snapshot_with_app(Some(&app)))
}

#[tauri::command]
pub fn buddy_bar_resize(webview: Webview, height: f64) -> Result<(), String> {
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

pub(crate) async fn start_voice_capture_internal(app: AppHandle) -> Result<BuddySnapshot, String> {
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

    let samples = Arc::new(Mutex::new(Vec::<i16>::with_capacity(
        SAMPLE_RATE as usize * 8,
    )));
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
        move |chunk| {
            if stopped_vad.load(Ordering::SeqCst) {
                return;
            }
            let sample_len = if let Ok(mut buf) = samples_sink.lock() {
                if buf.len() < MAX_VOICE_SAMPLES {
                    let room = MAX_VOICE_SAMPLES - buf.len();
                    let take = room.min(chunk.len());
                    buf.extend_from_slice(&chunk[..take]);
                }
                buf.len()
            } else {
                0
            };
            let decision = detector_vad
                .lock()
                .map(|mut d| d.push_chunk(chunk, Instant::now()))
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
pub async fn buddy_bar_voice_start(
    app: AppHandle,
    webview: Webview,
) -> Result<BuddySnapshot, String> {
    check_allowed_window(&webview)?;
    start_voice_capture_internal(app).await
}

#[tauri::command]
pub async fn buddy_bar_voice_stop(
    app: AppHandle,
    webview: Webview,
) -> Result<BuddySnapshot, String> {
    check_allowed_window(&webview)?;
    super::super::win_platform::set_edge_glow(false, false);
    finish_voice_capture(app).await
}
