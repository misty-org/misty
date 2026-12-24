import { Prec, type Extension } from "@codemirror/state";
import { goToNextChunk, goToPreviousChunk } from "@codemirror/merge";
import { keymap, type EditorView } from "@codemirror/view";
import { rewriteQuestion, rewrittenCode } from "@misty/work/project/editor_ai";
import {
  canSendToOpenRouter,
  openRouterComplete,
  type EditorAiSettings,
} from "./editor_ai_settings";
import { suggestWhileTyping } from "./typing_suggestions";

export { stripCodeFence, suggestionFrom } from "@misty/work/project/editor_ai";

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
  return suggestWhileTyping(filePath, settings.autocompleteModel, (question, signal) =>
    openRouterComplete({ ...question, workspaceRoot }, hasKey, settings, signal),
  );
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
  const question = rewriteQuestion({
    filePath,
    model: settings.inlineEditModel,
    instruction,
    selection,
    codeBefore,
    codeAfter,
  });
  const reply = await openRouterComplete({ ...question, workspaceRoot }, hasKey, settings, signal);
  return rewrittenCode(reply, selection);
}
