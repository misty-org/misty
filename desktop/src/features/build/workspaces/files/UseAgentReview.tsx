import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { EditorView } from "@codemirror/view";
import type { Extension } from "@codemirror/state";
import { EditorKeepUndoBar, notify } from "@misty-ui/desktop";
import {
  getAgentReview,
  reviewEdited,
  useAgentReviewStore,
} from "@misty/agent-kit/edits/agentReviewStore";
import type * as ReviewExtension from "./agentReviewExtension";

type Loaded = typeof ReviewExtension;

let loaded: Loaded | null = null;
let loading: Promise<Loaded> | undefined;

function loadReview(): Promise<Loaded> {
  loading ??= import("./agentReviewExtension").then((module) => (loaded = module));
  return loading;
}

export interface FileReviewActions {
  /** One change was undone in the file; take it off the disk too. */
  undo(before: string, after: string): Promise<void>;
  undoAll(): Promise<void>;
  keepAll(): void;
}

const errorText = (error: unknown) => (error instanceof Error ? error.message : String(error));

/** Reviewing what an agent changed in an open file: the marks in its text and the bar over it. */
export function useAgentReview({
  view,
  reviewPath,
  name,
  readOnly,
  actions,
}: {
  view: EditorView | null;
  /** The file's absolute path, which its review goes by. */
  reviewPath: string;
  name: string;
  readOnly: boolean;
  actions: FileReviewActions;
}) {
  const review = useAgentReviewStore((s) => s.reviews.get(reviewPath));
  const [marks, setMarks] = useState<Loaded | null>(() => loaded);
  const [busy, setBusy] = useState(false);
  const reviewing = !!review && review.text !== null;
  const whole = review?.base === null;

  useEffect(() => {
    if (readOnly || !view || marks || !reviewing) return;
    let cancelled = false;
    void loadReview().then((module) => {
      if (!cancelled) setMarks(module);
    });
    return () => {
      cancelled = true;
    };
  }, [marks, readOnly, reviewing, view]);

  const act = useRef(actions);
  useEffect(() => {
    act.current = actions;
  });
  const undone = useCallback((before: string, after: string) => {
    act.current
      .undo(before, after)
      .catch((error: unknown) => notify({ tone: "error", message: errorText(error) }));
  }, []);

  // The version the file is compared with. Until it has caught up with the store, what the person
  // types says nothing about the review.
  const shownBase = useRef<string | undefined>(undefined);
  const extensions = useMemo<Extension[]>(() => {
    if (!marks || readOnly || !reviewing) return [];
    const original = getAgentReview(reviewPath)?.base ?? "";
    shownBase.current = original;
    return [
      marks.agentReviewExtension({
        original,
        whole,
        onEdited(base, text, changes) {
          if ((getAgentReview(reviewPath)?.base ?? "") !== shownBase.current) return;
          if (!whole) shownBase.current = base;
          reviewEdited(reviewPath, base, text, changes);
        },
        onUndone: undone,
      }),
    ];
  }, [marks, readOnly, reviewPath, reviewing, undone, whole]);

  const reviewBase = review?.base ?? "";
  useEffect(() => {
    if (!marks || !view || !extensions.length) return;
    marks.setReviewedOriginal(view, reviewBase);
    shownBase.current = reviewBase;
  }, [extensions, marks, reviewBase, view]);

  const undoAll = async () => {
    setBusy(true);
    await actions
      .undoAll()
      .catch((error: unknown) => notify({ tone: "error", message: errorText(error) }));
    setBusy(false);
  };

  const bar = review ? (
    <EditorKeepUndoBar
      label={name}
      count={review.changes}
      summary={review.text === null ? "Deleted" : whole ? "New file" : undefined}
      busy={busy}
      onPrevious={reviewing && !whole ? () => marks?.stepReviewChunk(view, "prev") : undefined}
      onNext={reviewing && !whole ? () => marks?.stepReviewChunk(view, "next") : undefined}
      onUndoAll={() => void undoAll()}
      onKeepAll={actions.keepAll}
    />
  ) : null;

  return { extensions, bar };
}
