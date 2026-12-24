import { useEffect, useState } from "react";
import { invoke } from "@/native/invoke";
import { createDeviceSetting } from "@/shared/lib/device_setting";
import { hasTauriInternals } from "@/shared/platform/tauri";
import {
  DEFAULT_EDITOR_AI_SETTINGS,
  mayAskModel,
  readEditorAiSettings,
  SECRET_FILE_REFUSAL,
  type EditorAiFeature,
  type EditorAiQuestion,
  type EditorAiSettings,
  type OpenRouterCompleteResponse,
  type OpenRouterModel,
  type OpenRouterSpending,
} from "@misty/work/project/editor_ai";
import { isSensitiveFilePath } from "@misty/work/project/secret_files";

export const useEditorAiSettings = createDeviceSetting<EditorAiSettings>({
  scope: "shell.editor-ai.v1",
  defaults: DEFAULT_EDITOR_AI_SETTINGS,
  normalize: readEditorAiSettings,
});

export { isSensitiveFilePath };
export {
  CURATED_OPENROUTER_MODELS,
  DEFAULT_EDITOR_AI_SETTINGS,
} from "@misty/work/project/editor_ai";
export type {
  EditorAiSettings,
  OpenRouterCompleteResponse,
  OpenRouterModel,
  OpenRouterSpending,
} from "@misty/work/project/editor_ai";

export interface OpenRouterStatus {
  hasKey: boolean;
}

export interface OpenRouterCompleteRequest extends EditorAiQuestion {
  /** Where `filePath` is. */
  workspaceRoot: string;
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

export const canSendToOpenRouter = (
  feature: EditorAiFeature,
  hasKey: boolean,
  filePath: string,
  settings: EditorAiSettings = useEditorAiSettings.getState().value,
) => mayAskModel(feature, hasKey, filePath, settings);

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
        ? SECRET_FILE_REFUSAL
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
