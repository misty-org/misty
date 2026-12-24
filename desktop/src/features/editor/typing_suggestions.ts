import { Prec, type Extension } from "@codemirror/state";
import {
  acceptInlineCompletion,
  inlineCompletion,
  rejectInlineCompletion,
} from "@marimo-team/codemirror-ai";
import { keymap } from "@codemirror/view";
import {
  suggestionFrom,
  suggestionQuestion,
  type EditorAiQuestion,
  type OpenRouterCompleteResponse,
} from "@misty/work/project/editor_ai";

/** Grey suggestions at the caret once typing pauses. `ask` sends the question to the model. */
export function suggestWhileTyping(
  filePath: string,
  model: string,
  ask: (question: EditorAiQuestion, signal: AbortSignal) => Promise<OpenRouterCompleteResponse>,
): Extension {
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
        const before = state.sliceDoc(Math.max(0, pos - 3000), pos);
        const question = suggestionQuestion(
          filePath,
          model,
          before,
          state.sliceDoc(pos, pos + 1200),
        );
        if (!question) return "";
        const response = await ask(question, signal).catch((error: unknown) => {
          // Typing on goes without a suggestion; the settings page shows what is wrong.
          if (!signal.aborted) console.warn("No suggestion:", error);
          return undefined;
        });
        return response ? suggestionFrom(response.text, response.truncated) : "";
      },
    }),
  ];
}
