// Keep the hold gesture and modifier release handling. Bind to one visible draft.
import { draftSpeechOptions } from "@shared/lib/speech";
import { Channel } from "@tauri-apps/api/core";
import { ComposerDictation } from "@misty-ui/desktop";
import {
  useLayoutEffect,
  useRef,
  useState,
  type Dispatch,
  type RefObject,
  type SetStateAction,
} from "react";
import { apiSessionInvalidEvent } from "@api/client/session";
import { onSpaceWindowSwitch } from "@app/windows";
import { whisperServerAPI } from "@features/agents/buddy";
import { useShortcutHandler, useShortcutLabel } from "@features/settings/shortcuts";
import { invoke } from "@api/native/invoke";
import { voiceNoteFile } from "./voiceNote";

const holdThresholdMs = 300;
const captureLimitMs = 300_000;
const command = "chat.dictate";
type Phase = "idle" | "starting" | "recording" | "transcribing";

type Recording = {
  cancel: () => void;
  finish: () => void;
};

function insert(text: string, start: number, end: number, transcript: string) {
  const left = text.slice(0, start);
  const right = text.slice(end);
  const before = /[\p{L}\p{N}.,!?]$/u.test(left) ? " " : "";
  const after = /^[\p{L}\p{N}]/u.test(right) ? " " : "";
  return left + before + transcript + after + right;
}

/** Keyed by the account and draft. No transcript may outlive that editor. */
export function DraftDictation({
  textarea,
  setDraft,
  reportError,
  onPreview,
  onVoiceNote,
}: {
  textarea: RefObject<HTMLTextAreaElement | null>;
  setDraft: Dispatch<SetStateAction<string>>;
  reportError: (message: string) => void;
  /** An empty string marks an active session with no words yet. */
  onPreview?: (text: string | undefined) => void;
  /** Takes the recording too, when the person wants it with the message. */
  onVoiceNote?: (file: File) => void;
}) {
  const [phase, setPhase] = useState<Phase>("idle");
  const shortcut = useShortcutLabel(command);
  const current = useRef<Recording | null>(null);

  useLayoutEffect(() => {
    const cancel = () => current.current?.cancel();
    const hidden = () => {
      if (document.hidden) cancel();
    };
    const escape = (event: KeyboardEvent) => {
      if (!current.current || event.key !== "Escape" || event.defaultPrevented) return;
      if (event.target instanceof Element && event.target.closest('[role="dialog"], [role="menu"]'))
        return;
      event.preventDefault();
      event.stopPropagation();
      cancel();
    };
    const release = onSpaceWindowSwitch(cancel);
    window.addEventListener(apiSessionInvalidEvent, cancel);
    window.addEventListener("keydown", escape, true);
    window.addEventListener("blur", cancel);
    document.addEventListener("visibilitychange", hidden);
    return () => {
      release();
      window.removeEventListener(apiSessionInvalidEvent, cancel);
      window.removeEventListener("keydown", escape, true);
      window.removeEventListener("blur", cancel);
      document.removeEventListener("visibilitychange", hidden);
      cancel();
    };
  }, []);

  function toggle(event?: KeyboardEvent) {
    if (current.current) {
      current.current.finish();
      return;
    }
    if (!textarea.current || textarea.current.disabled || document.hidden) return;
    const field = textarea.current;
    const original = field.value;
    // Words as they are spoken come from a pass that keeps no recording, so a voice note goes without them.
    const keepsAudio = Boolean(onVoiceNote);
    const { selectionStart, selectionEnd } = field;
    const started = performance.now();
    const modifiers = ["Alt", "Control", "Meta", "Shift"].filter((k) => event?.getModifierState(k));
    let timer: ReturnType<typeof setTimeout> | undefined;
    let resolve!: (result: "finish" | "discard") => void;
    const decision = new Promise<"finish" | "discard">((done) => {
      resolve = done;
    });
    let previewId: string | undefined;
    let pendingStart = false;
    let pendingFinal = false;
    let accepting = true;
    const capture: Recording = {
      finish: () => {
        accepting = false;
        resolve("finish");
      },
      cancel: () => {
        accepting = false;
        if (previewId && (pendingStart || pendingFinal)) {
          // Stop a native model check or a final pass, including an editor
          // disappearing while the first command is still pending.
          void invoke("voice_dictation_stop", { options: { mode: "discard", previewId } }).catch(
            () => {},
          );
        }
        resolve("discard");
        cleanup();
      },
    };
    const composer = field.closest('[data-slot="message-composer"]');
    const focus = (event: FocusEvent) => {
      const target = event.target;
      if (target instanceof Element && target !== field && !composer?.contains(target))
        capture.cancel();
    };
    const edit = () => {
      if (!previewId) return;
      capture.cancel();
      reportError("The draft changed while dictating. Your edits were kept.");
    };
    const live = () => current.current === capture && textarea.current === field;
    function release(eventUp: KeyboardEvent) {
      // macOS may omit the letter keyup while Command is held.
      if (
        (eventUp.code || eventUp.key) !== (event?.code || event?.key) &&
        !modifiers.includes(eventUp.key)
      )
        return;
      window.removeEventListener("keyup", release, true);
      if (performance.now() - started >= holdThresholdMs) capture.finish();
    }
    function cleanup() {
      clearTimeout(timer);
      field.removeEventListener("input", edit);
      window.removeEventListener("focusin", focus);
      window.removeEventListener("keyup", release, true);
      if (current.current === capture) {
        current.current = null;
        onPreview?.(undefined);
        setPhase("idle");
      }
    }
    async function record() {
      const { cliBinaryAvailable, installedModels, config } = await whisperServerAPI.status(false);
      if (!live()) return;
      const modelId = installedModels.includes(config.model) ? config.model : installedModels[0];
      if (!cliBinaryAvailable || !modelId) {
        reportError(
          "Dictation needs whisper-cli and a local model. Get one in Hub › Agents › Speech.",
        );
        return;
      }
      const ended = new Channel<string>();
      ended.onmessage = () => {
        if (!live()) return;
        capture.cancel();
        reportError("Microphone capture ended. Check the input device and try again.");
      };
      // A preview is never an edit, a stash or a send.
      const speech = draftSpeechOptions(modelId, config);
      const enabled =
        onPreview &&
        !keepsAudio &&
        config.mode === "cli" &&
        config.previewDrafts === true &&
        config.model === modelId;
      const preview = enabled
        ? new Channel<{ sessionId: string; revision: number; text: string }>()
        : undefined;
      if (preview) {
        previewId = crypto.randomUUID();
        let revision = 0;
        preview.onmessage = (update) => {
          if (
            !live() ||
            !accepting ||
            field.value !== original ||
            update.sessionId !== previewId ||
            !Number.isSafeInteger(update.revision) ||
            update.revision <= revision ||
            typeof update.text !== "string"
          )
            return;
          revision = update.revision;
          onPreview?.(Array.from(update.text.trim()).slice(-600).join(""));
        };
        field.addEventListener("input", edit);
      }
      pendingStart = true;
      try {
        await invoke("voice_dictation_start", {
          audio: new Channel<ArrayBuffer>(),
          ended,
          ...(preview
            ? {
                preview,
                previewOptions: {
                  mode: "local",
                  modelId,
                  ...speech,
                  previewId,
                  includeAudio: false,
                },
              }
            : {}),
        });
      } finally {
        pendingStart = false;
      }
      if (live()) {
        setPhase("recording");
        timer = setTimeout(capture.finish, captureLimitMs);
      }
      const keep = live() && (await decision) === "finish" && live();
      clearTimeout(timer);
      if (keep) setPhase("transcribing");
      pendingFinal = keep;
      const result = await invoke<{
        transcript: string;
        provider: string;
        audioWavBase64?: string | null;
      }>("voice_dictation_stop", {
        options: {
          mode: keep ? "local" : "discard",
          modelId,
          ...speech,
          ...(previewId ? { previewId } : {}),
          includeAudio: keep && keepsAudio,
        },
      });
      pendingFinal = false;
      if (!keep || !live()) return;
      if (keepsAudio && result.audioWavBase64) onVoiceNote?.(voiceNoteFile(result.audioWavBase64));
      const text = result.transcript.trim();
      if (!text || result.provider !== "local-whisper") {
        reportError("No speech recognized. Try dictating again.");
        return;
      }
      if (original !== textarea.current?.value) {
        reportError("The draft changed while dictating. Your edits were kept.");
        return;
      }
      setDraft((value) =>
        value === original ? insert(value, selectionStart, selectionEnd, text) : value,
      );
    }
    current.current = capture;
    onPreview?.("");
    window.addEventListener("focusin", focus);
    setPhase("starting");
    if (event) window.addEventListener("keyup", release, true);
    // Keep ownership through permission prompts and pending native stops, even across windows.
    const run = navigator.locks
      ? navigator.locks.request("misty-draft-dictation", { ifAvailable: true }, async (lock) => {
          if (!live()) return;
          if (lock) await record();
          else reportError("Another dictation is active.");
        })
      : record();
    void run
      .catch(() => {
        if (live())
          reportError("Dictation failed. Check microphone access and the local Whisper model.");
      })
      .finally(cleanup);
  }

  useShortcutHandler(
    command,
    ({ event }) => {
      if (event.isComposing || event.repeat || event.target !== textarea.current) return false;
      toggle(event);
    },
    () => !!textarea.current && textarea.current === document.activeElement,
  );
  return (
    <ComposerDictation
      phase={phase}
      shortcut={shortcut}
      onToggle={() => toggle()}
      onCancel={() => current.current?.cancel()}
    />
  );
}
