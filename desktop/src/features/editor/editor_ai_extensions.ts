import { Prec, type Extension } from "@codemirror/state";
import { goToNextChunk, goToPreviousChunk } from "@codemirror/merge";
import {
  acceptInlineCompletion,
  inlineCompletion,
  rejectInlineCompletion,
} from "@marimo-team/codemirror-ai";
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
  // The editor's own keys use both of these for selecting.
  return Prec.highest(
    keymap.of([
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
    ]),
  );
}

export function stepReviewChunk(view: EditorView | null, direction: "prev" | "next"): boolean {
  if (!view) return false;
  return direction === "next" ? goToNextChunk(view) : goToPreviousChunk(view);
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

/**
 * Grey suggestions as the person types, from OpenRouter. Sends nothing unless there is a key,
 * autocomplete is on, and the file is safe to send.
 */
export function createOpenRouterAutocompleteExtension({
  filePath,
  workspaceRoot,
  hasKey,
  settings,
}: {
  filePath: string;
  workspaceRoot: string;
  hasKey: boolean;
  settings: EditorAiSettings;
}): Extension {
  if (!canSendToOpenRouter("autocomplete", hasKey, filePath, settings)) return [];
  return [
    // Ahead of indenting with Tab, which goes on working when there is no suggestion.
    Prec.highest(
      keymap.of([
        { key: "Tab", run: acceptInlineCompletion },
        { key: "Escape", run: rejectInlineCompletion },
      ]),
    ),
    inlineCompletion({
      delay: 500,
      includeKeymap: false,
      cacheTimeout: 1500,
      // A file that changes on disk isn't somebody typing.
      events: { beforeSuggestionFetch: (view) => view.hasFocus && !view.state.readOnly },
      fetchFn: async (state, signal) => {
        const pos = state.selection.main.head;
        const prefix = state.sliceDoc(Math.max(0, pos - 3000), pos);
        const suffix = state.sliceDoc(pos, pos + 1200);
        if (prefix.trim().length < 3) return "";
        const response = await openRouterComplete(
          {
            feature: "autocomplete",
            model: settings.autocompleteModel,
            filePath,
            workspaceRoot,
            systemPrompt:
              "You are a fast code completion engine. Output ONLY the exact code to insert at <CURSOR>, including any leading space or line break it needs. No markdown fences, no explanations.",
            userPrompt: `File: ${filePath}\n\n${prefix}<CURSOR>${suffix}`,
            maxTokens: 120,
            temperature: 0.05,
          },
          hasKey,
          settings,
          signal,
        ).catch((error: unknown) => {
          // Typing on goes without a suggestion; the settings page shows what is wrong.
          if (!signal.aborted) console.warn("No suggestion:", error);
          return undefined;
        });
        return response ? suggestionFrom(response.text, response.truncated) : "";
      },
    }),
  ];
}

/** Asks OpenRouter to rewrite `selection`. Throws unless the whole answer came back. */
export async function runOpenRouterInlineEdit({
  filePath,
  workspaceRoot,
  instruction,
  selection,
  codeBefore,
  codeAfter,
  hasKey,
  settings,
  signal,
}: {
  filePath: string;
  workspaceRoot: string;
  instruction: string;
  selection: string;
  codeBefore: string;
  codeAfter: string;
  hasKey: boolean;
  settings: EditorAiSettings;
  signal?: AbortSignal;
}): Promise<string> {
  const response = await openRouterComplete(
    {
      feature: "inlineEdit",
      model: settings.inlineEditModel,
      filePath,
      workspaceRoot,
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
    },
    hasKey,
    settings,
    signal,
  );
  const code = stripCodeFence(response.text);
  if (response.truncated)
    throw new Error("The reply was cut short, so nothing was changed. Select less code.");
  if (!code.trim()) throw new Error("The model sent back nothing, so nothing was changed.");
  // Models are careless about the last line break. Keep the one the selection had, or hadn't.
  const bare = code.replace(/\n+$/, "");
  return bare + (/\n+$/.exec(selection)?.[0] ?? "");
}
