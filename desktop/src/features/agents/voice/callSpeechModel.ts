import { invoke } from "@tauri-apps/api/core";
import { whisperServerAPI } from "@features/agents/buddy";

const spokenHere = () => (navigator.language || "en").split("-")[0]!.toLowerCase();

/** The smallest speech model that understands the person's language. */
export const callModelId = () => (spokenHere() === "en" ? "ggml-base.en" : "ggml-base");

export type CallHearing =
  | { state: "ready"; language?: string }
  | { state: "no-model" }
  | { state: "no-program" };

/** Whether this computer can turn speech into words, and what a call still needs if it can't. */
export async function readCallHearing(): Promise<CallHearing> {
  const { config, cliBinaryAvailable, installedModels, reachable } =
    await whisperServerAPI.status(true);
  const model = installedModels.includes(config.model) ? config.model : installedModels[0];
  const understands = reachable || (model !== undefined && !model.endsWith(".en"));
  // English is what the setting says until someone changes it.
  const language =
    config.language === "en" && understands && spokenHere() !== "en" ? spokenHere() : undefined;
  if (reachable || (cliBinaryAvailable && model)) return { state: "ready", language };
  return { state: cliBinaryAvailable ? "no-model" : "no-program" };
}

/** The words in one stretch of speech, as this computer's speech model hears them. */
export const understand = (samples: Int16Array, language?: string) =>
  invoke<string>(
    "voice_call_transcribe",
    new Uint8Array(samples.buffer, samples.byteOffset, samples.byteLength),
    { headers: { "x-language": language ?? "" } },
  );
