// What AI in the code editor asks a model for, and what it takes from the answer. Each app sends the
// request itself, with a key that stays on its device.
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

export function readEditorAiSettings(raw: unknown): EditorAiSettings {
  const defaults = DEFAULT_EDITOR_AI_SETTINGS;
  if (!raw || typeof raw !== "object") return defaults;
  const found = raw as Record<string, unknown>;
  const flag = (value: unknown, other: boolean) => (typeof value === "boolean" ? value : other);
  const model = (value: unknown, other: string) =>
    typeof value === "string" && value.trim() ? value.trim() : other;
  return {
    inlineEditEnabled: flag(found.inlineEditEnabled, defaults.inlineEditEnabled),
    inlineEditModel: model(found.inlineEditModel, defaults.inlineEditModel),
    autocompleteEnabled: flag(found.autocompleteEnabled, defaults.autocompleteEnabled),
    autocompleteModel: model(found.autocompleteModel, defaults.autocompleteModel),
  };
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

export type EditorAiFeature = "inlineEdit" | "autocomplete";

/** One question for a model, before the app adds where the file is. */
export interface EditorAiQuestion {
  feature: EditorAiFeature;
  model: string;
  /** In its project. */
  filePath: string;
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

export const SECRET_FILE_REFUSAL =
  "This file may hold secrets, so Misty never sends it to OpenRouter.";

export function mayAskModel(
  feature: EditorAiFeature,
  hasKey: boolean,
  filePath: string,
  settings: EditorAiSettings,
): boolean {
  if (!hasKey || isSensitiveFilePath(filePath)) return false;
  return feature === "inlineEdit" ? settings.inlineEditEnabled : settings.autocompleteEnabled;
}

/** Takes the code out of a reply that is one fenced block. Any other reply is left as it is. */
export function stripCodeFence(raw: string): string {
  const match = /^\s*```[^\n`]*\n([\s\S]*?)\n?```\s*$/.exec(raw);
  return match && !/^```/m.test(match[1]!) ? match[1]! : raw;
}

/** The code to suggest. A reply that was cut short loses its last, unfinished line. */
export function suggestionFrom(text: string, truncated: boolean): string {
  let code = stripCodeFence(text);
  if (truncated && code.includes("\n")) code = code.slice(0, code.lastIndexOf("\n"));
  return code.trim() ? code : "";
}

/** Asks what comes next at the caret, or nothing when there is too little to go by. */
export function suggestionQuestion(
  filePath: string,
  model: string,
  before: string,
  after: string,
): EditorAiQuestion | undefined {
  const prefix = before.slice(-3000);
  if (prefix.trim().length < 3) return undefined;
  return {
    feature: "autocomplete",
    model,
    filePath,
    systemPrompt:
      "You are a fast code completion engine. Output ONLY the exact code to insert at <CURSOR>, including any leading space or line break it needs. No markdown fences, no explanations.",
    userPrompt: `File: ${filePath}\n\n${prefix}<CURSOR>${after.slice(0, 1200)}`,
    maxTokens: 120,
    temperature: 0.05,
  };
}

export function rewriteQuestion({
  filePath,
  model,
  instruction,
  selection,
  codeBefore,
  codeAfter,
}: {
  filePath: string;
  model: string;
  instruction: string;
  selection: string;
  codeBefore: string;
  codeAfter: string;
}): EditorAiQuestion {
  return {
    feature: "inlineEdit",
    model,
    filePath,
    systemPrompt:
      "You edit a single selected region of code according to the user's instruction. Output ONLY the replacement code for the selected region, with its indentation. No markdown fences, no commentary.",
    userPrompt: [
      `File: ${filePath}`,
      `Instruction: ${instruction}`,
      "",
      "Code before selection:",
      codeBefore.slice(-2500),
      "",
      "Selected code to replace:",
      selection,
      "",
      "Code after selection:",
      codeAfter.slice(0, 1500),
    ].join("\n"),
    maxTokens: 8192,
    temperature: 0.1,
  };
}

/** The new code for `selection`. Throws unless the whole answer came back. */
export function rewrittenCode(reply: OpenRouterCompleteResponse, selection: string): string {
  const code = stripCodeFence(reply.text);
  if (reply.truncated)
    throw new Error("The reply was cut short, so nothing was changed. Select less code.");
  if (!code.trim()) throw new Error("The model sent back nothing, so nothing was changed.");
  // Models are careless about the last line break. Keep the one the selection had, or hadn't.
  const bare = code.replace(/\n+$/, "");
  return bare + (/\n+$/.exec(selection)?.[0] ?? "");
}
