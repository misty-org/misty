import { listen as listenEvent } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import { invoke } from "@/native/invoke";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { SPEECH_CHANGED } from "./speech";

export interface VoiceModelState {
  runsHere: boolean;
  installed: boolean;
}

export interface Voice {
  key: string;
  name: string;
  gender: string;
  language: string;
}

const notHere: VoiceModelState = { runsHere: false, installed: false };
const MODELS_CHANGED = "misty://models-changed";

let cachedVoices: Promise<Voice[]> | null = null;

function forgetVoices() {
  cachedVoices = null;
}

export function voiceModelState(): Promise<VoiceModelState> {
  if (!hasTauriInternals()) return Promise.resolve(notHere);
  return invoke<VoiceModelState>("voice_model_state").catch(() => notHere);
}

export function useVoiceModel(): VoiceModelState | null {
  const [state, setState] = useState<VoiceModelState | null>(null);
  useEffect(() => {
    let live = true;
    const ask = () => void voiceModelState().then((found) => live && setState(found));
    ask();
    window.addEventListener(SPEECH_CHANGED, ask);
    const unlisten = hasTauriInternals()
      ? listenEvent(MODELS_CHANGED, () => {
          forgetVoices();
          ask();
        })
      : null;
    return () => {
      live = false;
      window.removeEventListener(SPEECH_CHANGED, ask);
      if (unlisten) void unlisten.then((stop) => stop());
    };
  }, []);
  return state;
}

export function modelVoices(): Promise<Voice[]> {
  cachedVoices ??= invoke<Voice[]>("voice_model_voices").catch((error: unknown) => {
    cachedVoices = null;
    throw error;
  });
  return cachedVoices;
}

export function useVoices(ready: boolean) {
  const [voices, setVoices] = useState<Voice[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [attempt, setAttempt] = useState(0);
  useEffect(() => {
    if (!ready) return;
    let live = true;
    setError(null);
    modelVoices()
      .then((found) => live && setVoices(found))
      .catch((reason: unknown) => {
        if (!live) return;
        setError(reason instanceof Error ? reason.message : String(reason));
      });
    return () => {
      live = false;
    };
  }, [ready, attempt]);
  return { voices, error, retry: () => setAttempt((count) => count + 1) };
}

export function warmVoiceModel(): Promise<void> {
  if (!hasTauriInternals()) return Promise.resolve();
  return invoke<void>("voice_model_warm");
}
