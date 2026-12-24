import {
  DEFAULT_EDITOR_AI_SETTINGS,
  mayAskModel,
  readEditorAiSettings,
  SECRET_FILE_REFUSAL,
  type EditorAiQuestion,
  type EditorAiSettings,
} from "@misty/work/project/editor_ai";
import { isSensitiveFilePath } from "@misty/work/project/secret_files";
import { create } from "zustand";
import { persist } from "zustand/middleware";
import { keptOnPhone } from "@/model/kept";
import { askOpenRouter, hasOpenRouterKey, removeOpenRouterKey, setOpenRouterKey } from "../../modules/session/code_ai";
import { hasEngine } from "../../modules/session";

/** AI in code on this phone. Its settings stay here, as the desktop's stay on their computer. */
export const useEditorAi = create<{ settings: EditorAiSettings; /** Unknown until the secure storage was asked. */ hasKey?: boolean }>()(
  persist(() => ({ settings: DEFAULT_EDITOR_AI_SETTINGS }), {
    name: "editor_ai",
    storage: keptOnPhone(),
    partialize: ({ settings }) => ({ settings }),
    merge: (kept, now) => ({ ...now, settings: readEditorAiSettings((kept as { settings?: unknown } | undefined)?.settings) }),
  }),
);

export const setEditorAi = (change: Partial<EditorAiSettings>) => useEditorAi.setState(({ settings }) => ({ settings: { ...settings, ...change } }));

/** Asks the phone's secure storage whether there is a key. */
export async function lookForKey() {
  if (hasEngine) useEditorAi.setState({ hasKey: await hasOpenRouterKey() });
}

export const saveKey = async (key: string) => useEditorAi.setState({ hasKey: await setOpenRouterKey(key) });
export const removeKey = async () => useEditorAi.setState({ hasKey: await removeOpenRouterKey() });

/** Sends a question about an open file, unless it is switched off or the file may hold secrets. */
export function askModel(question: EditorAiQuestion, signal: AbortSignal) {
  const { hasKey, settings } = useEditorAi.getState();
  if (!mayAskModel(question.feature, Boolean(hasKey), question.filePath, settings))
    throw new Error(isSensitiveFilePath(question.filePath) ? SECRET_FILE_REFUSAL : "Add an OpenRouter key in Settings → AI in code first.");
  return askOpenRouter(question, signal);
}
