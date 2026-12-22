// Adapted from Orca's MarkdownPreviewAnnotationComposer. An explicit action
// creates an encrypted local draft and never dispatches a prompt.
// MIT, Copyright (c) 2026 Lovecast Inc.
import type { EditorView } from "@codemirror/view";
import { useCallback, useLayoutEffect, useRef, useState } from "react";
import { notify, type WorkspaceReviewNoteProps } from "@misty/ui";
import { claimShortcuts } from "@/features/shortcuts";
import { sanitizeLinkedPrompt } from "@/shared/lib/prompt_links";
import { captureReviewTarget, formatReviewNote, type ReviewTarget } from "./workspace_review_note";
import type { WorkspaceEditorBinding } from "./workspace_editor_navigation";

const MOST_NOTE_BYTES = 64 * 1024;

interface Request {
  target: ReviewTarget;
  view: EditorView;
  doc: EditorView["state"]["doc"];
  save: ReturnType<NonNullable<WorkspaceEditorBinding["beginReview"]>>;
}

export function useWorkspaceReview(
  view: EditorView,
  focused: boolean,
  binding: WorkspaceEditorBinding,
) {
  const scopeRef = useCallback(
    (node: HTMLDivElement | null) => (node ? claimShortcuts(node, () => true) : undefined),
    [],
  );
  const [request, setRequest] = useState<Request>();
  const [note, setNote] = useState("");
  const [include, setInclude] = useState(false);
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<string>();
  const { relative, beginReview, saved, text, privateBuffer, saving } = binding;
  const allowed = !!relative && !privateBuffer && !!beginReview && !view.state.readOnly && !saving;
  const visible =
    focused && !privateBuffer && request?.view === view && request.target.path === relative;
  const current = useRef<Request | undefined>(undefined);
  const working = useRef<Request | undefined>(undefined);
  useLayoutEffect(() => {
    if (!visible && request) setRequest(undefined);
    current.current = visible && allowed ? request : undefined;
    return () => {
      current.current = undefined;
    };
  }, [visible, allowed, request]);

  const open = () => {
    if (!focused || !allowed || !relative || !beginReview || !view.dom.isConnected) return;
    try {
      if (text !== view.state.doc.toString())
        throw Error("The file changed. Select the text again.");
      const target = captureReviewTarget(view.state, relative, saved !== text);
      const save = beginReview();
      setNote("");
      setInclude(false);
      setBusy(false);
      setFailure(undefined);
      setRequest({ target, save, view, doc: view.state.doc });
    } catch (cause) {
      notify({
        message: cause instanceof Error ? cause.message : "Reopen this file before adding a note.",
      });
    }
  };
  const active = visible ? request : undefined;
  const dialog = (): WorkspaceReviewNoteProps | undefined => {
    if (!active) return;
    const { target } = active;
    const prompt = formatReviewNote(target, note, include);
    const same = () =>
      current.current === active && view.dom.isConnected && active.doc === view.state.doc;
    const stale = !allowed || active.doc !== view.state.doc || text !== active.doc.toString();
    const lengthError =
      new TextEncoder().encode(prompt).length > MOST_NOTE_BYTES
        ? "This note is too long. Shorten it or omit some source text."
        : undefined;
    const problem = stale
      ? "The source changed. Copy your note and reopen it on the latest text."
      : lengthError ||
        (sanitizeLinkedPrompt(prompt).hiddenCharacters
          ? "Remove hidden characters from the note or omit the source text."
          : undefined);
    const save = async () => {
      if (!same() || working.current || !note.trim() || problem) return;
      working.current = active;
      setBusy(true);
      setFailure(undefined);
      try {
        await active.save(prompt, same);
        if (same()) setRequest(undefined);
      } catch (cause) {
        if (current.current === active)
          setFailure(cause instanceof Error ? cause.message : "Couldn’t save this private draft.");
      } finally {
        working.current = undefined;
        setBusy(false);
      }
    };
    return {
      scopeRef,
      path: target.path,
      lines: target.lines,
      note,
      excerpt: target.quote ? target.source : undefined,
      include,
      preview: prompt,
      busy,
      error: problem ?? failure,
      disabled: !!problem,
      onChange(value) {
        setFailure(undefined);
        setNote(value);
      },
      onInclude(value) {
        setFailure(undefined);
        setInclude(value);
      },
      onClose() {
        if (working.current) return;
        setRequest(undefined);
        if (view.dom.isConnected) view.focus();
      },
      onSave: () => void save(),
    };
  };
  return { open: allowed ? open : undefined, dialog: dialog() };
}
