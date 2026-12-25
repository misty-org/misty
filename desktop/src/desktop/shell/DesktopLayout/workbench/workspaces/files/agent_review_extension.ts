import {
  ChangeSet,
  EditorState,
  type ChangeSpec,
  type Extension,
  type Transaction,
} from "@codemirror/state";
import {
  getChunks,
  getOriginalDoc,
  goToNextChunk,
  goToPreviousChunk,
  originalDocChangeEffect,
  unifiedMergeView,
} from "@codemirror/merge";
import { EditorView } from "@codemirror/view";
import { ExternalChange } from "@uiw/react-codemirror";

const isReviewed = (tr: Transaction) => tr.annotation(ExternalChange) || tr.isUserEvent("revert");

/**
 * The person's own typing isn't for review. This makes each change outside the marked places in the
 * compared text too. A change that touches a marked place becomes part of it.
 */
function changesOutsideReview(tr: Transaction): ChangeSpec[] {
  const chunks = getChunks(tr.startState)?.chunks ?? [];
  const original = getOriginalDoc(tr.startState).length;
  const found: ChangeSpec[] = [];
  tr.changes.iterChanges((from, to, _fromB, _toB, insert) => {
    let shift = 0;
    for (const chunk of chunks) {
      if (chunk.fromB === chunk.toB) {
        // Only deleted lines, which sit in front of what is now at this place.
        if (from < chunk.fromB && to >= chunk.fromB) return;
        if (chunk.fromB <= from) shift += chunk.toA - chunk.fromA;
      } else {
        if (from < chunk.toB && to >= chunk.fromB) return;
        if (chunk.toB <= from) shift += chunk.toA - chunk.fromA - (chunk.toB - chunk.fromB);
      }
    }
    if (from + shift < 0 || to + shift > original) return;
    found.push({ from: from + shift, to: to + shift, insert });
  });
  return found;
}

/**
 * Shows the edits an agent made, each with Keep and Undo. `onEdited` hears about everything the
 * person does; `onUndone` also about each change they undo, which has to leave the disk as well.
 */
export function agentReviewExtension({
  original,
  whole,
  onEdited,
  onUndone,
}: {
  original: string;
  /** The agent made this file, so it is kept or undone as one. */
  whole: boolean;
  onEdited(base: string, text: string, changes: number): void;
  onUndone(before: string, after: string): void;
}): Extension {
  return [
    unifiedMergeView({
      original,
      highlightChanges: true,
      gutter: true,
      allowInlineDiffs: true,
      mergeControls:
        !whole &&
        ((type, action) => {
          const button = document.createElement("button");
          button.type = "button";
          button.textContent = type === "accept" ? "Keep" : "Undo";
          button.addEventListener("click", action);
          return button;
        }),
    }),
    EditorState.transactionExtender.of((tr) => {
      if (!tr.docChanged || isReviewed(tr)) return null;
      const changes = changesOutsideReview(tr);
      if (!changes.length) return null;
      const length = getOriginalDoc(tr.startState).length;
      return { effects: originalDocChangeEffect(tr.startState, ChangeSet.of(changes, length)) };
    }),
    EditorView.updateListener.of((update) => {
      let edited = false;
      for (const tr of update.transactions) {
        if (tr.annotation(ExternalChange)) continue;
        if (tr.docChanged || tr.isUserEvent("accept")) edited = true;
        if (tr.docChanged && tr.isUserEvent("revert"))
          onUndone(tr.startState.doc.toString(), tr.newDoc.toString());
      }
      if (!edited) return;
      const { state } = update;
      onEdited(
        getOriginalDoc(state).toString(),
        state.doc.toString(),
        getChunks(state)?.chunks.length ?? 0,
      );
    }),
  ];
}

const inReview = (view: EditorView) => !!getChunks(view.state);

export const reviewedOriginal = (view: EditorView) =>
  inReview(view) ? getOriginalDoc(view.state).toString() : undefined;

/** Compares with another text from now on. */
export function setReviewedOriginal(view: EditorView, original: string) {
  if (!inReview(view)) return;
  const old = getOriginalDoc(view.state);
  if (old.toString() === original) return;
  const changes = ChangeSet.of({ from: 0, to: old.length, insert: original }, old.length);
  view.dispatch({ effects: originalDocChangeEffect(view.state, changes) });
}

export function stepReviewChunk(view: EditorView | null, direction: "prev" | "next"): boolean {
  if (!view) return false;
  return direction === "next" ? goToNextChunk(view) : goToPreviousChunk(view);
}
