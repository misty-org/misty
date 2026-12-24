// AI in the open file. The page writes the question and puts the answer in its place. The app sends it, since
// only the phone's secure storage has the key.
import type { Extension } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";
import { findInlineEditTarget, startInlineEdit } from "@/features/editor/inline_edit_target";
import { suggestWhileTyping } from "@/features/editor/typing_suggestions";
import { rewriteQuestion, rewrittenCode, type EditorAiQuestion, type OpenRouterCompleteResponse } from "@misty/work/project/editor_ai";
import { tell } from "./tell";

let asked = 0;
const waiting = new Map<number, { done(reply: OpenRouterCompleteResponse): void; failed(error: Error): void }>();

function ask(question: EditorAiQuestion, signal: AbortSignal) {
  return new Promise<OpenRouterCompleteResponse>((done, failed) => {
    if (signal.aborted) return failed(new Error("Stopped."));
    const id = ++asked;
    waiting.set(id, { done, failed });
    signal.addEventListener(
      "abort",
      () => {
        if (!waiting.delete(id)) return;
        tell({ type: "dropped", id });
        failed(new Error("Stopped."));
      },
      { once: true },
    );
    tell({ type: "question", id, question });
  });
}

export function answered(id: number, answer: OpenRouterCompleteResponse | null, problem: string | null) {
  const question = waiting.get(id);
  waiting.delete(id);
  if (answer) question?.done(answer);
  else question?.failed(new Error(problem ?? "The model didn't answer."));
}

/** The selected code, or the line the caret is on. */
function chosen(view: EditorView) {
  const { from, to, empty } = view.state.selection.main;
  const first = view.state.doc.lineAt(from);
  const last = view.state.doc.lineAt(empty ? from : Math.max(from, to - 1));
  const range = empty ? { from: first.from, to: first.to } : { from, to };
  return { range, selection: { startLine: first.number, endLine: last.number, text: view.state.sliceDoc(range.from, range.to) } };
}

let code = "";

export function selection(view: EditorView, what: "rewrite" | "ask") {
  const { range, selection } = chosen(view);
  if (what === "rewrite") {
    code = selection.text;
    view.dispatch({ effects: startInlineEdit(range) });
  }
  tell({ type: "selected", selection, for: what });
}

const GONE = "That code has changed, so nothing was replaced. Select it again.";
let request: AbortController | undefined;

export const rewriting = {
  async start(view: EditorView, instruction: string, model: string, filePath: string) {
    request?.abort();
    const mine = (request = new AbortController());
    try {
      const target = findInlineEditTarget(view.state, code);
      if (!target) throw new Error(GONE);
      const question = rewriteQuestion({
        filePath,
        model,
        instruction,
        selection: code,
        codeBefore: view.state.sliceDoc(0, target.from),
        codeAfter: view.state.sliceDoc(target.to),
      });
      const replacement = rewrittenCode(await ask(question, mine.signal), code);
      const now = findInlineEditTarget(view.state, code);
      if (!now) throw new Error(GONE);
      if (replacement === code) throw new Error("The model changed nothing.");
      const before = view.state.doc.sliceString(0);
      // The app puts it up for review first, and then sends the text back.
      tell({ type: "rewritten", before, after: before.slice(0, now.from) + replacement + before.slice(now.to) });
      view.dispatch({ effects: startInlineEdit(null) });
    } catch (error) {
      if (!mine.signal.aborted) tell({ type: "rewriteFailed", problem: error instanceof Error ? error.message : "That didn't work." });
    }
  },
  stop(view: EditorView) {
    request?.abort();
    request = undefined;
    view.dispatch({ effects: startInlineEdit(null) });
  },
};

export const suggesting = (what: { filePath: string; model: string } | null): Extension =>
  what ? suggestWhileTyping(what.filePath, what.model, ask) : [];
