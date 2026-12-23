import type { Extension } from "@codemirror/state";
import {
  acceptChunk,
  getChunks,
  goToNextChunk,
  goToPreviousChunk,
  rejectChunk,
  unifiedMergeView,
} from "@codemirror/merge";
import { inlineCompletion } from "@marimo-team/codemirror-ai";
import { keymap, type EditorView } from "@codemirror/view";
import {
  canSendToOpenRouter,
  openRouterComplete,
  type EditorAiSettings,
} from "./editor_ai_settings";

export function createEditorAiKeymap(
  onInlineEdit: () => void,
  onAskSelection: () => void,
): Extension {
  return keymap.of([
    {
      key: "Mod-i",
      preventDefault: true,
      run: () => {
        onInlineEdit();
        return true;
      },
    },
    {
      key: "Mod-Shift-l",
      preventDefault: true,
      run: () => {
        onAskSelection();
        return true;
      },
    },
  ]);
}

/** Builds the `@codemirror/merge` unified in-place review extension with Keep and Undo controls. */
export function createAgentReviewExtension(original: string): Extension {
  return unifiedMergeView({
    original,
    highlightChanges: true,
    gutter: true,
    allowInlineDiffs: true,
    mergeControls: (type, action) => {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.textContent = type === "accept" ? "Keep" : "Undo";
      btn.addEventListener("click", action);
      return btn;
    },
  });
}

export function countReviewChunks(view: EditorView | null): number {
  if (!view) return 0;
  return getChunks(view.state)?.chunks.length ?? 0;
}

export function stepReviewChunk(view: EditorView | null, direction: "prev" | "next"): boolean {
  if (!view) return false;
  return direction === "next" ? goToNextChunk(view) : goToPreviousChunk(view);
}

export function keepAllReviewChunks(view: EditorView | null): void {
  if (!view) return;
  let guard = 0;
  while (guard < 500) {
    const info = getChunks(view.state);
    if (!info || info.chunks.length === 0) break;
    if (!acceptChunk(view, info.chunks[0]!.fromB)) break;
    guard++;
  }
}

export function undoAllReviewChunks(view: EditorView | null): void {
  if (!view) return;
  let guard = 0;
  while (guard < 500) {
    const info = getChunks(view.state);
    if (!info || info.chunks.length === 0) break;
    if (!rejectChunk(view, info.chunks[0]!.fromB)) break;
    guard++;
  }
}

function stripCodeFence(raw: string): string {
  const trimmed = raw.trim();
  const match = /^```[^\n]*\n([\s\S]*?)\n?```$/.exec(trimmed);
  return match ? match[1]! : trimmed;
}

/**
 * Builds the `@marimo-team/codemirror-ai` ghost-text autocomplete extension backed by OpenRouter.
 * Strictly sends nothing unless an OpenRouter key is configured, autocomplete is turned on, and
 * the file is not sensitive.
 */
export function createOpenRouterAutocompleteExtension({
  filePath,
  hasKey,
  settings,
}: {
  filePath: string;
  hasKey: boolean;
  settings: EditorAiSettings;
}): Extension {
  if (!canSendToOpenRouter("autocomplete", hasKey, filePath, settings)) {
    return [];
  }
  return inlineCompletion({
    delay: 500,
    includeKeymap: true,
    cacheTimeout: 1500,
    events: {
      beforeSuggestionFetch: () => canSendToOpenRouter("autocomplete", hasKey, filePath, settings),
    },
    fetchFn: async (state, signal) => {
      if (signal.aborted || !canSendToOpenRouter("autocomplete", hasKey, filePath, settings)) {
        return "";
      }
      const pos = state.selection.main.head;
      const doc = state.doc.toString();
      const prefix = doc.slice(Math.max(0, pos - 3000), pos);
      const suffix = doc.slice(pos, Math.min(doc.length, pos + 1200));
      if (prefix.trim().length < 3) return "";
      const response = await openRouterComplete(
        {
          feature: "autocomplete",
          model: settings.autocompleteModel,
          filePath,
          systemPrompt:
            "You are a fast code completion engine. Output ONLY the exact code to insert at <CURSOR>. No markdown fences, no explanations.",
          userPrompt: `File: ${filePath}\n\n${prefix}<CURSOR>${suffix}`,
          maxTokens: 120,
          temperature: 0.05,
        },
        hasKey,
        settings,
      );
      if (signal.aborted) return "";
      return stripCodeFence(response.text);
    },
  });
}

/** Runs an inline edit through OpenRouter for the selected code range. */
export async function runOpenRouterInlineEdit({
  filePath,
  instruction,
  selection,
  codeBefore,
  codeAfter,
  hasKey,
  settings,
}: {
  filePath: string;
  instruction: string;
  selection: string;
  codeBefore: string;
  codeAfter: string;
  hasKey: boolean;
  settings: EditorAiSettings;
}): Promise<string> {
  const response = await openRouterComplete(
    {
      feature: "inlineEdit",
      model: settings.inlineEditModel,
      filePath,
      systemPrompt:
        "You edit a single selected region of code according to the user's instruction. Output ONLY the replacement code for the selected region. No markdown fences, no commentary.",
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
      maxTokens: 2048,
      temperature: 0.1,
    },
    hasKey,
    settings,
  );
  return stripCodeFence(response.text);
}
