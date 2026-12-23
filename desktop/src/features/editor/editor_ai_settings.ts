import { useEffect, useState } from "react";
import { invoke } from "@/native/invoke";
import { createDeviceSetting } from "@/shared/lib/device_setting";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { isSensitiveFilePath } from "./secret_files";

export interface EditorAiSettings {
  inlineEditEnabled: boolean;
  inlineEditModel: string;
  autocompleteEnabled: boolean;
  autocompleteModel: string;
}

export const DEFAULT_EDITOR_AI_SETTINGS: EditorAiSettings = {
  inlineEditEnabled: true,
  inlineEditModel: "anthropic/claude-sonnet-4",
  autocompleteEnabled: false, // Autocomplete starts off by default.
  autocompleteModel: "qwen/qwen-2.5-coder-32b-instruct",
};

export const CURATED_OPENROUTER_MODELS = [
  { id: "anthropic/claude-sonnet-4", name: "Claude Sonnet 4" },
  { id: "openai/gpt-4.1-mini", name: "GPT-4.1 Mini" },
  { id: "qwen/qwen-2.5-coder-32b-instruct", name: "Qwen 2.5 Coder 32B" },
  { id: "google/gemini-2.5-flash", name: "Gemini 2.5 Flash" },
  { id: "deepseek/deepseek-chat-v3-0324", name: "DeepSeek V3" },
] as const;

export const useEditorAiSettings = createDeviceSetting<EditorAiSettings>({
  scope: "shell.editor-ai.v1",
  defaults: DEFAULT_EDITOR_AI_SETTINGS,
  normalize: (raw) => {
    if (!raw || typeof raw !== "object") return DEFAULT_EDITOR_AI_SETTINGS;
    const obj = raw as Record<string, unknown>;
    return {
      inlineEditEnabled:
        typeof obj.inlineEditEnabled === "boolean"
          ? obj.inlineEditEnabled
          : DEFAULT_EDITOR_AI_SETTINGS.inlineEditEnabled,
      inlineEditModel:
        typeof obj.inlineEditModel === "string" && obj.inlineEditModel.trim()
          ? obj.inlineEditModel.trim()
          : DEFAULT_EDITOR_AI_SETTINGS.inlineEditModel,
      autocompleteEnabled:
        typeof obj.autocompleteEnabled === "boolean"
          ? obj.autocompleteEnabled
          : DEFAULT_EDITOR_AI_SETTINGS.autocompleteEnabled,
      autocompleteModel:
        typeof obj.autocompleteModel === "string" && obj.autocompleteModel.trim()
          ? obj.autocompleteModel.trim()
          : DEFAULT_EDITOR_AI_SETTINGS.autocompleteModel,
    };
  },
});

export { isSensitiveFilePath };

export interface OpenRouterStatus {
  hasKey: boolean;
}

export interface OpenRouterSpending {
  label: string;
  usage: number;
  limit: number | null;
  limitRemaining: number | null;
  isFreeTier: boolean;
}

export interface OpenRouterModel {
  id: string;
  name: string;
  contextLength?: number | null;
  promptPrice?: string | null;
  completionPrice?: string | null;
}

export interface OpenRouterCompleteRequest {
  feature: "inlineEdit" | "autocomplete";
  model: string;
  /** Relative to `workspaceRoot`. */
  filePath: string;
  workspaceRoot: string;
  systemPrompt: string;
  userPrompt: string;
  maxTokens?: number;
  temperature?: number;
}

export interface OpenRouterCompleteResponse {
  text: string;
  model: string;
  /** Set when the reply stopped at the length limit. */
  truncated: boolean;
}

let cachedHasKey: boolean | null = null;
const keyListeners = new Set<(hasKey: boolean) => void>();

function publishHasKey(hasKey: boolean) {
  cachedHasKey = hasKey;
  for (const listener of keyListeners) listener(hasKey);
}

export function getCachedOpenRouterHasKey(): boolean {
  return cachedHasKey === true;
}

export async function openRouterStatus(): Promise<OpenRouterStatus> {
  if (!hasTauriInternals()) return { hasKey: false };
  const result = await invoke<OpenRouterStatus>("editor_openrouter_status");
  publishHasKey(result.hasKey);
  return result;
}

export async function openRouterSetKey(apiKey: string): Promise<OpenRouterStatus> {
  const result = await invoke<OpenRouterStatus>("editor_openrouter_set_key", { apiKey });
  publishHasKey(result.hasKey);
  return result;
}

export async function openRouterClearKey(): Promise<OpenRouterStatus> {
  const result = await invoke<OpenRouterStatus>("editor_openrouter_clear_key");
  publishHasKey(result.hasKey);
  return result;
}

export async function openRouterSpending(): Promise<OpenRouterSpending> {
  return invoke<OpenRouterSpending>("editor_openrouter_spending");
}

export async function openRouterModels(): Promise<OpenRouterModel[]> {
  return invoke<OpenRouterModel[]>("editor_openrouter_models");
}

export function canSendToOpenRouter(
  feature: "inlineEdit" | "autocomplete",
  hasKey: boolean,
  filePath: string,
  settings: EditorAiSettings = useEditorAiSettings.getState().value,
): boolean {
  if (!hasKey) return false;
  if (isSensitiveFilePath(filePath)) return false;
  return feature === "inlineEdit" ? settings.inlineEditEnabled : settings.autocompleteEnabled;
}

let lastRequest = 0;

/** Sends one request. Aborting `signal` also closes the connection to OpenRouter. */
export async function openRouterComplete(
  request: OpenRouterCompleteRequest,
  hasKey: boolean = getCachedOpenRouterHasKey(),
  settings: EditorAiSettings = useEditorAiSettings.getState().value,
  signal?: AbortSignal,
): Promise<OpenRouterCompleteResponse> {
  if (!canSendToOpenRouter(request.feature, hasKey, request.filePath, settings)) {
    throw new Error(
      isSensitiveFilePath(request.filePath)
        ? "This file may hold secrets, so Misty never sends it to OpenRouter."
        : "OpenRouter is turned off or no API key is configured for this feature.",
    );
  }
  signal?.throwIfAborted();
  const requestId = `${Date.now().toString(36)}-${++lastRequest}`;
  const stop = () =>
    void invoke("editor_openrouter_cancel", { requestId })?.catch?.(() => undefined);
  signal?.addEventListener("abort", stop, { once: true });
  try {
    const response = await invoke<OpenRouterCompleteResponse>("editor_openrouter_complete", {
      request: { ...request, requestId },
    });
    signal?.throwIfAborted();
    return response;
  } finally {
    signal?.removeEventListener("abort", stop);
  }
}

export function useOpenRouterHasKey(): boolean {
  const [hasKey, setHasKey] = useState<boolean>(cachedHasKey ?? false);
  useEffect(() => {
    keyListeners.add(setHasKey);
    if (cachedHasKey === null && hasTauriInternals()) {
      void openRouterStatus().catch(() => publishHasKey(false));
    }
    return () => {
      keyListeners.delete(setHasKey);
    };
  }, []);
  return hasKey;
}
