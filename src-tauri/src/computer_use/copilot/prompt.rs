//! Handle typed and transcribed commands through the same local Copilot turn.
use super::*;

pub(super) async fn run_prompt_internal(
    app: AppHandle,
    prompt: String,
    origin: TurnOrigin,
) -> Result<CopilotSnapshot, String> {
    let trimmed = prompt.trim().to_string();
    if trimmed.is_empty() {
        return Ok(snapshot_with_app(Some(&app)));
    }

    // Cancel any previous in-flight copilot turn first.
    let prior_run = {
        let mut held = state();
        held.error.clear();
        held.answer.clear();
        held.active_tool = None;
        held.active_run.take()
    };
    if let Some(run_id) = prior_run {
        let _ = crate::engines::runs::cancel(&run_id);
    }

    // 1. Instant local fast-path: zero screenshot, zero LLM round-trip.
    let local_cmd = { state().matcher.match_input(&trimmed) };
    if let Some(cmd) = local_cmd {
        let start_of_action_ms = origin.speech_ended_at.elapsed().as_millis() as u64;
        let exec_cmd = cmd.clone();
        let outcome = tokio::task::spawn_blocking(move || execute_local_command(&exec_cmd))
            .await
            .map_err(|e| e.to_string())?;
        let completed_action_ms = origin.speech_ended_at.elapsed().as_millis() as u64;
        {
            let mut held = state();
            held.busy = false;
            held.last_route = Some("local".into());
            held.last_latency_ms = Some(completed_action_ms);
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
                }
                Err(err) => {
                    held.status.clear();
                    held.error = err;
                }
            }
        }
        emit_state();
        return Ok(snapshot_with_app(Some(&app)));
    }

    // 2. Warm persistent local CLI engine path (Codex / Claude / ACP).
    let (engine_id, mode) = {
        let mut held = state();
        if !crate::engines::installed(&held.engine_id) {
            held.engine_id = default_engine_id();
        }
        (held.engine_id.clone(), held.mode.clone())
    };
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
        held.timings = Some(CopilotTimings {
            vad_pause_ms: origin.vad_pause_ms,
            transcribe_ms: origin.transcribe_ms,
            capture_ms: 0,
            start_of_action_ms: None,
            completed_action_ms: None,
            total_ms: None,
        });
        held.status = "Capturing screen…".into();
        held.error.clear();
        held.answer.clear();
    }
    emit_state();

    // Capture the primary screen + optional macOS AX tree upfront so the engine can act on turn 1
    // without spending an extra round-trip calling computer_screenshot first.
    let capture_started = Instant::now();
    let (screenshot, ax_summary) = tokio::task::spawn_blocking(|| {
        let frame = if screen_recording_granted() {
            capture_frame(None).ok()
        } else {
            None
        };
        let ax = super::super::ax::app_state().ok();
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
    prompt_sections.push(format!("User request: {trimmed}"));

    let full_prompt = prompt_sections.join("\n\n");
    let conversation_id = format!("desktop-copilot-{engine_id}");
    let permission_mode = if mode == "point" {
        "plan"
    } else {
        "accept-edits"
    };
    let collaboration_mode = if mode == "point" { "plan" } else { "default" };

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
            "instructions": COPILOT_INSTRUCTIONS,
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
        emit_state();
        return Err(err);
    }

    Ok(snapshot_with_app(Some(&app)))
}
