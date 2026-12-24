import type { EditorAiQuestion, OpenRouterCompleteResponse, OpenRouterModel, OpenRouterSpending } from "@misty/work/project/editor_ai";
import { start } from "./index";

/** AI in code. The native side keeps the OpenRouter key and sends each request itself, so the key never comes back here. */
const ask = async <Value>(what: Record<string, unknown>, signal?: AbortSignal) =>
  (await start<{ result: Value }>({ do: "codeAi", ...what }, signal)).result;

export const hasOpenRouterKey = () => ask<boolean>({ ask: "hasKey" });
export const setOpenRouterKey = (key: string) => ask<boolean>({ ask: "setKey", key });
export const removeOpenRouterKey = () => ask<boolean>({ ask: "removeKey" });
export const openRouterSpending = () => ask<OpenRouterSpending>({ ask: "spending" });
export const openRouterModels = () => ask<OpenRouterModel[]>({ ask: "models" });
/** Giving up on it closes the connection to OpenRouter too. */
export const askOpenRouter = (question: EditorAiQuestion, signal: AbortSignal) => ask<OpenRouterCompleteResponse>({ ask: "complete", question }, signal);
