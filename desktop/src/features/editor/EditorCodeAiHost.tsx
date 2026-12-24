import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { EditorView } from "@codemirror/view";
import type { Extension } from "@codemirror/state";
import { MessageSquarePlus, PenLine } from "lucide-react";
import { EditorInlineEditBox, EditorKeepUndoBar, IconButton, notify } from "@misty/ui";
import {
  agentChanged,
  getAgentReview,
  reviewEdited,
  useAgentReviewStore,
} from "@misty/work/project/agent_review_store";
import type * as EditorAiBundle from "./editor_ai_bundle";
import {
  canSendToOpenRouter,
  useEditorAiSettings,
  useOpenRouterHasKey,
} from "./editor_ai_settings";

type AiBundle = typeof EditorAiBundle;

let loaded: AiBundle | null = null;
let loading: Promise<AiBundle> | undefined;

function loadAiBundle(): Promise<AiBundle> {
  loading ??= import("./editor_ai_bundle").then((bundle) => (loaded = bundle));
  return loading;
}

export interface EditorSelectionContext {
  path: string;
  startLine: number;
  endLine: number;
  text: string;
}

export interface EditorInlineFallbackRequest extends EditorSelectionContext {
  instruction: string;
}

export interface EditorReviewActions {
  /** One change was undone in the editor; take it off the disk too. */
  undo(before: string, after: string): Promise<void>;
  undoAll(): Promise<void>;
  keepAll(): void;
}

/** The selected code, or the line the cursor is on. */
function captureSelection(view: EditorView, path: string) {
  const { from, to, empty } = view.state.selection.main;
  const first = view.state.doc.lineAt(from);
  const last = view.state.doc.lineAt(empty ? from : Math.max(from, to - 1));
  const range = empty ? { from: first.from, to: first.to } : { from, to };
  return {
    range,
    context: {
      path,
      startLine: first.number,
      endLine: last.number,
      text: view.state.sliceDoc(range.from, range.to),
    } satisfies EditorSelectionContext,
  };
}

const errorText = (error: unknown) => (error instanceof Error ? error.message : String(error));

/**
 * AI in an open file: suggestions while typing, inline edit, and reviewing what an agent changed.
 * Returns the code editor's extensions and what to show around it.
 */
export function useEditorCodeAi({
  view,
  reviewPath,
  relative,
  workspaceRoot,
  readOnly,
  review: actions,
  onAskSelection,
  onInlineEditFallback,
}: {
  view: EditorView | null;
  /** The file's absolute path, which its review goes by. */
  reviewPath: string;
  relative: string;
  workspaceRoot: string;
  readOnly: boolean;
  review: EditorReviewActions;
  onAskSelection?(selection: EditorSelectionContext): void;
  onInlineEditFallback?(request: EditorInlineFallbackRequest): void;
}) {
  const review = useAgentReviewStore((s) => s.reviews.get(reviewPath));
  const aiSettings = useEditorAiSettings((s) => s.value);
  const hasKey = useOpenRouterHasKey();
  const [ai, setAi] = useState<AiBundle | null>(() => loaded);
  const [reviewBusy, setReviewBusy] = useState(false);
  const [inline, setInline] = useState<EditorSelectionContext | null>(null);
  const [inlinePrompt, setInlinePrompt] = useState("");
  const [inlineError, setInlineError] = useState<string | null>(null);
  const [inlineRequest, setInlineRequest] = useState<AbortController | null>(null);

  useEffect(() => {
    if (readOnly || !view || ai) return;
    let cancelled = false;
    void loadAiBundle().then((bundle) => {
      if (!cancelled) setAi(bundle);
    });
    return () => {
      cancelled = true;
    };
  }, [ai, readOnly, view]);

  // Closing the file or asking something else ends the request that is on its way.
  useEffect(() => () => inlineRequest?.abort(), [inlineRequest]);

  const act = useRef(actions);
  useEffect(() => {
    act.current = actions;
  });
  const undone = useCallback((before: string, after: string) => {
    act.current
      .undo(before, after)
      .catch((error: unknown) => notify({ tone: "error", message: errorText(error) }));
  }, []);

  const reviewing = !!review && review.text !== null;
  const whole = review?.base === null;
  // The version the editor compares with. Until it has caught up with the store, what the person
  // types says nothing about the review.
  const shownBase = useRef<string | undefined>(undefined);
  const reviewExtension = useMemo<Extension[]>(() => {
    if (!ai || readOnly || !reviewing) return [];
    const original = getAgentReview(reviewPath)?.base ?? "";
    shownBase.current = original;
    return [
      ai.agentReviewExtension({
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
  }, [ai, readOnly, reviewPath, reviewing, undone, whole]);

  const reviewBase = review?.base ?? "";
  useEffect(() => {
    if (!ai || !view || !reviewExtension.length) return;
    ai.setReviewedOriginal(view, reviewBase);
    shownBase.current = reviewBase;
  }, [ai, reviewBase, reviewExtension, view]);

  const openInlineEdit = useCallback(() => {
    if (readOnly || !view || !ai || !useEditorAiSettings.getState().value.inlineEditEnabled) return;
    const { range, context } = captureSelection(view, relative);
    view.dispatch({ effects: ai.startInlineEdit(range) });
    setInlineRequest(null);
    setInlineError(null);
    setInline(context);
  }, [ai, readOnly, relative, view]);

  const closeInlineEdit = useCallback(() => {
    setInlineRequest(null);
    setInlineError(null);
    setInline(null);
    if (ai) view?.dispatch({ effects: ai.startInlineEdit(null) });
    view?.focus();
  }, [ai, view]);

  const askSelection = useCallback(() => {
    if (view) onAskSelection?.(captureSelection(view, relative).context);
  }, [onAskSelection, relative, view]);

  const viaOpenRouter = canSendToOpenRouter("inlineEdit", hasKey, relative, aiSettings);

  const submitInlineEdit = async () => {
    const instruction = inlinePrompt.trim();
    if (!view || !ai || !inline || !instruction || inlineRequest) return;
    if (!viaOpenRouter) {
      if (!onInlineEditFallback) {
        setInlineError("Add an OpenRouter API key in Settings → Editor first.");
        return;
      }
      onInlineEditFallback({ ...inline, instruction });
      closeInlineEdit();
      setInlinePrompt("");
      notify({ message: "Your request is waiting in your agent’s message box. Send it there." });
      return;
    }
    const request = new AbortController();
    setInlineRequest(request);
    setInlineError(null);
    try {
      const gone = "That code has changed, so nothing was replaced. Select it again.";
      const { state } = view;
      const asked = ai.findInlineEditTarget(state, inline.text);
      if (!asked) throw new Error(gone);
      const replacement = await ai.runOpenRouterInlineEdit({
        filePath: relative,
        workspaceRoot,
        instruction,
        selection: inline.text,
        codeBefore: state.sliceDoc(0, asked.from),
        codeAfter: state.sliceDoc(asked.to),
        hasKey,
        settings: aiSettings,
        signal: request.signal,
      });
      if (request.signal.aborted) return;
      const target = ai.findInlineEditTarget(view.state, inline.text);
      if (!target) throw new Error(gone);
      if (replacement === inline.text) throw new Error("The model changed nothing.");
      const before = view.state.doc.toString();
      const after = before.slice(0, target.from) + replacement + before.slice(target.to);
      if (!getAgentReview(reviewPath))
        agentChanged(reviewPath, before, after, { askedIn: workspaceRoot });
      view.dispatch({
        changes: { ...target, insert: replacement },
        selection: { anchor: target.from },
        annotations: ai.modelEdit.of(true),
        scrollIntoView: true,
      });
      setInlinePrompt("");
      closeInlineEdit();
    } catch (error) {
      if (!request.signal.aborted) setInlineError(errorText(error));
    } finally {
      setInlineRequest((current) => (current === request ? null : current));
    }
  };

  const editing = useMemo<Extension[]>(
    () =>
      ai && !readOnly
        ? [ai.inlineEditTarget, ai.createEditorAiKeymap(openInlineEdit, askSelection)]
        : [],
    [ai, askSelection, openInlineEdit, readOnly],
  );
  const suggesting = useMemo<Extension[]>(
    () =>
      ai && !readOnly
        ? [
            ai.createOpenRouterAutocompleteExtension({
              filePath: relative,
              workspaceRoot,
              hasKey,
              settings: aiSettings,
            }),
          ]
        : [],
    [ai, aiSettings, hasKey, readOnly, relative, workspaceRoot],
  );
  const extensions = useMemo(
    () => [...reviewExtension, ...editing, ...suggesting],
    [editing, reviewExtension, suggesting],
  );

  const undoAll = async () => {
    setReviewBusy(true);
    await actions
      .undoAll()
      .catch((error: unknown) => notify({ tone: "error", message: errorText(error) }));
    setReviewBusy(false);
  };

  const topSlot =
    review || inline ? (
      <div className="flex shrink-0 flex-col">
        {review ? (
          <EditorKeepUndoBar
            label={relative.split("/").pop() ?? relative}
            count={review.changes}
            summary={review.text === null ? "Deleted" : whole ? "New file" : undefined}
            busy={reviewBusy}
            onPrevious={reviewing && !whole ? () => ai?.stepReviewChunk(view, "prev") : undefined}
            onNext={reviewing && !whole ? () => ai?.stepReviewChunk(view, "next") : undefined}
            onUndoAll={() => void undoAll()}
            onKeepAll={actions.keepAll}
          />
        ) : null}
        {inline ? (
          <div className="border-b px-3 py-2">
            <EditorInlineEditBox
              value={inlinePrompt}
              onChange={setInlinePrompt}
              selectionLabel={
                inline.startLine === inline.endLine
                  ? `Line ${inline.startLine}`
                  : `Lines ${inline.startLine}–${inline.endLine}`
              }
              sourceLabel={
                viaOpenRouter
                  ? (aiSettings.inlineEditModel.split("/").pop() ?? "OpenRouter")
                  : "Your agent"
              }
              error={inlineError}
              busy={!!inlineRequest}
              onCancel={closeInlineEdit}
              onSubmit={() => void submitInlineEdit()}
            />
          </div>
        ) : null}
      </div>
    ) : null;

  const headerExtra = !readOnly ? (
    <div className="flex items-center gap-0.5">
      {onAskSelection ? (
        <IconButton label="Ask agent about selection" onClick={askSelection}>
          <MessageSquarePlus />
        </IconButton>
      ) : null}
      {aiSettings.inlineEditEnabled ? (
        <IconButton label="Inline edit" onClick={openInlineEdit}>
          <PenLine />
        </IconButton>
      ) : null}
    </div>
  ) : null;

  return { extensions, topSlot, headerExtra };
}
