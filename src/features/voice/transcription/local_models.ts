// T3 Code packages/shared/src/speech.ts and SpeechLanguageSelect.tsx at 3230a8a3,
// MIT © 2026 T3 Tools Inc. Offer only capabilities provided by Misty's local host.
import { Channel } from "@tauri-apps/api/core";
import { useSyncExternalStore } from "react";
import { languages, speechModelDownloadPercent } from "@/shared/lib/speech";
import { invoke } from "@/native/invoke";

export interface VoiceModel {
  id: string;
  name: string;
  sizeMb: number;
  installed: boolean;
  binaryAvailable: boolean;
  supportsTranslation?: boolean;
}

type ProgressEvent = {
  modelId: string;
  downloadedBytes: number;
  totalBytes: number | null;
};

type Transfer = {
  id: string;
  progress: number | null;
};

// Keep only the progress of a user-requested download across settings navigation.
// One visible transfer at a time. The host verifies bytes before publishing the model.
let active: Transfer | null = null;
const listeners = new Set<() => void>();
function subscribe(callback: () => void) {
  listeners.add(callback);
  return () => listeners.delete(callback);
}

function publish(transfer: Transfer | null) {
  active = transfer;
  for (const callback of listeners) callback();
}

export function useModelDownload() {
  return useSyncExternalStore(subscribe, () => active);
}

export async function readModels(): Promise<VoiceModel[]> {
  const rows = await invoke<VoiceModel[]>("voice_dictation_models");
  // Don't carry local file paths or download URLs into the settings component.
  return rows.map(({ id, name, sizeMb, installed, binaryAvailable, supportsTranslation }) => ({
    id,
    name,
    sizeMb,
    installed,
    binaryAvailable,
    supportsTranslation,
  }));
}

export async function downloadModel(id: string): Promise<void> {
  if (active) throw new Error("A model is already downloading.");
  publish({ id, progress: null });
  async function transfer() {
    const available = (await readModels()).find((model) => model.id === id);
    if (!available) throw new Error("This model is unavailable.");
    if (available.installed) return;
    const progress = new Channel<ProgressEvent>();
    progress.onmessage = ({ modelId, downloadedBytes, totalBytes }) => {
      if (modelId !== id || !totalBytes || totalBytes <= 0) return;
      // The last byte arrives before the native host has finished writing the file.
      const percent = speechModelDownloadPercent(downloadedBytes, totalBytes);
      if (active?.id === id && percent > (active.progress ?? -1))
        publish({ id, progress: percent });
    };
    try {
      const saved = await invoke<VoiceModel>("voice_dictation_download_model", {
        modelId: id,
        progress,
      });
      if (!saved.installed || saved.id !== id) throw new Error("The download was incomplete.");
    } finally {
      progress.onmessage = () => undefined;
    }
  }
  try {
    if (navigator.locks) {
      await navigator.locks.request(
        "misty-voice-model-download",
        { ifAvailable: true },
        async (lock) => {
          if (!lock) throw new Error("Another window is downloading a model.");
          await transfer();
        },
      );
    } else {
      await transfer();
    }
  } finally {
    publish(null);
  }
}

const names =
  typeof Intl.DisplayNames === "function"
    ? new Intl.DisplayNames(["en"], { type: "language" })
    : null;
export const languageOptions = [
  { value: "auto", label: "Auto-detect" },
  ...languages
    .map((value) => ({ value, label: names?.of(value) ?? value }))
    .sort((a, b) => a.label.localeCompare(b.label)),
];

/** Updating an external backend also probes its URL. Only offer this on loopback. */
export function isLocalServer(address: string): boolean {
  try {
    const url = new URL(address);
    return (
      (url.protocol === "http:" || url.protocol === "https:") &&
      !url.username &&
      !url.password &&
      !url.search &&
      !url.hash &&
      ["127.0.0.1", "[::1]", "localhost"].includes(url.hostname)
    );
  } catch {
    return false;
  }
}
