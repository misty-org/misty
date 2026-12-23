import { useCallback, useEffect, useMemo, useState } from "react";
import { keymap, type EditorView } from "@codemirror/view";
import type { Extension } from "@codemirror/state";
import { MessageSquarePlus, PenLine } from "lucide-react";
import {
  EditorInlineEditBox,
  EditorKeepUndoBar,
  IconButton,
  notify,
} from "@misty/ui";
import { clearAgentReview, useAgentReviewStore } from "./agent_review_store";
import {
  countReviewChunks,
  createAgentReviewExtension,
  createOpenRouterAutocompleteExtension,
  keepAllReviewChunks,
  runOpenRouterInlineEdit,
  stepReviewChunk,
  undoAllReviewChunks,
} from "./editor_ai_extensions";
import {
  canSendToOpenRouter,
  isSensitiveFilePath,
  useEditorAiSettings,
  useOpenRouterHasKey,
} from "./editor_ai_settings";

export interface EditorSelectionContext {
  path: string;
  startLine: number;
  endLine: number;
  text: string;
}

export interface EditorInlineFallbackRequest extends EditorSelectionContext {
  instruction: string;
}

function captureSelection(view: EditorView, path: string): EditorSelectionContext {
  const { from, to, empty } = view.state.selection.main;
  const startLineObj = view.state.doc.lineAt(from);
  const endLineObj = view.state.doc.lineAt(empty ? from : Math.max(from, to - 1));
  const text = empty ? startLineObj.text : view.state.sliceDoc(from, to);
  return {
    path,
    startLine: startLineObj.number,
    endLine: endLineObj.number,
    text,
  };
}

/**
 * Provides CodeMirror AI & in-place review extensions plus Misty UI surfaces (`EditorKeepUndoBar`,
 * `EditorInlineEditBox`, header actions) for an open workspace file.
 */
export function useEditorCodeAi({
  view,
  docKey,
  relative,
  readOnly,
  onReplaceText,
  onSaveTextToDisk,
  onAskSelection,
  onInlineEditFallback,
}: {
  view: EditorView | null;
  docKey: string;
  relative: string;
  readOnly: boolean;
  onReplaceText(nextText: string): void;
  onSaveTextToDisk?(nextText: string): Promise<void>;
  onAskSelection?(selection: EditorSelectionContext): void;
  onInlineEditFallback?(request: EditorInlineFallbackRequest): void;
}) {
  const review = useAgentReviewStore((s) => s.reviews.get(docKey));
  const aiSettings = useEditorAiSettings((s) => s.value);
  const hasKey = useOpenRouterHasKey();

  const [inlineOpen, setInlineOpen] = useState(false);
  const [inlinePrompt, setInlinePrompt] = useState("");
  const [inlineBusy, setInlineBusy] = useState(false);
  const [inlineError, setInlineError] = useState<string | null>(null);
  const [inlineRange, setInlineRange] = useState<{
    from: number;
    to: number;
    startLine: number;
    endLine: number;
  } | null>(null);
  const [chunkCount, setChunkCount] = useState(0);

  useEffect(() => {
    if (!review || !view) {
      setChunkCount(0);
      return;
    }
    setChunkCount(Math.max(1, countReviewChunks(view)));
  }, [review, view]);

  const openInlineEdit = useCallback(() => {
    if (readOnly || !view) return;
    const { from, to, empty } = view.state.selection.main;
    const startLineObj = view.state.doc.lineAt(from);
    const endLineObj = view.state.doc.lineAt(empty ? from : Math.max(from, to - 1));
    const rangeFrom = empty ? startLineObj.from : from;
    const rangeTo = empty ? startLineObj.to : to;
    setInlineRange({
      from: rangeFrom,
      to: rangeTo,
      startLine: startLineObj.number,
      endLine: endLineObj.number,
    });
    setInlineError(null);
    setInlineOpen(true);
  }, [readOnly, view]);

  const triggerAskSelection = useCallback(() => {
    if (!view || !onAskSelection) return;
    onAskSelection(captureSelection(view, relative));
  }, [onAskSelection, relative, view]);

  const handleSubmitInlineEdit = useCallback(async () => {
    if (!view || !inlineRange || !inlinePrompt.trim()) return;
    const instruction = inlinePrompt.trim();
    const doc = view.state.doc.toString();
    const from = Math.min(inlineRange.from, doc.length);
    const to = Math.min(inlineRange.to, doc.length);
    const selection = doc.slice(from, to);

    const openRouterReady = canSendToOpenRouter("inlineEdit", hasKey, relative, aiSettings);
    if (!openRouterReady) {
      if (hasKey && isSensitiveFilePath(relative)) {
        setInlineError("Sensitive files like .env are never sent to OpenRouter. Delegating to your local agent instead.");
      }
      if (onInlineEditFallback) {
        onInlineEditFallback({
          path: relative,
          startLine: inlineRange.startLine,
          endLine: inlineRange.endLine,
          text: selection,
          instruction,
        });
        setInlineOpen(false);
        setInlinePrompt("");
        notify({ message: "Sent inline edit to your agent." });
        return;
      }
      setInlineError("Add an OpenRouter API key in Settings → Editor or open the Agent panel.");
      return;
    }

    setInlineBusy(true);
    setInlineError(null);
    try {
      const replacement = await runOpenRouterInlineEdit({
        filePath: relative,
        instruction,
        selection,
        codeBefore: doc.slice(0, from),
        codeAfter: doc.slice(to),
        hasKey,
        settings: aiSettings,
      });
      const updated = doc.slice(0, from) + replacement + doc.slice(to);
      onReplaceText(updated);
      setInlineOpen(false);
      setInlinePrompt("");
    } catch (err) {
      setInlineError(err instanceof Error ? err.message : String(err));
    } finally {
      setInlineBusy(false);
    }
  }, [
    aiSettings,
    hasKey,
    inlinePrompt,
    inlineRange,
    onInlineEditFallback,
    onReplaceText,
    relative,
    view,
  ]);

  const handleKeepAll = useCallback(() => {
    if (view) keepAllReviewChunks(view);
    clearAgentReview(docKey);
  }, [docKey, view]);

  const handleUndoAll = useCallback(async () => {
    if (!review) return;
    const before = review.before;
    if (view) undoAllReviewChunks(view);
    clearAgentReview(docKey);
    onReplaceText(before);
    if (onSaveTextToDisk) {
      await onSaveTextToDisk(before).catch((err: unknown) =>
        notify({ tone: "error", message: err instanceof Error ? err.message : String(err) }),
      );
    }
  }, [docKey, onReplaceText, onSaveTextToDisk, review, view]);

  const extensions = useMemo<Extension[]>(() => {
    const list: Extension[] = [];
    if (review && !readOnly) {
      list.push(createAgentReviewExtension(review.before));
    }
    if (!readOnly) {
      const completion = createOpenRouterAutocompleteExtension({
        filePath: relative,
        hasKey,
        settings: aiSettings,
      });
      list.push(completion);
      list.push(
        keymap.of([
          {
            key: "Mod-i",
            preventDefault: true,
            run: () => {
              openInlineEdit();
              return true;
            },
          },
          {
            key: "Mod-Shift-l",
            preventDefault: true,
            run: () => {
              triggerAskSelection();
              return true;
            },
          },
        ]),
      );
    }
    return list;
  }, [aiSettings, hasKey, openInlineEdit, readOnly, relative, review, triggerAskSelection]);

  const canUseOpenRouterForInline = canSendToOpenRouter("inlineEdit", hasKey, relative, aiSettings);
  const sourceLabel = canUseOpenRouterForInline
    ? aiSettings.inlineEditModel.split("/").pop() ?? "OpenRouter"
    : "Your agent";

  const selectionLabel = inlineRange
    ? inlineRange.startLine === inlineRange.endLine
      ? `Line ${inlineRange.startLine}`
      : `Lines ${inlineRange.startLine}–${inlineRange.endLine}`
    : undefined;

  const topSlot =
    review || inlineOpen ? (
      <div className="flex shrink-0 flex-col">
        {review ? (
          <EditorKeepUndoBar
            label={relative.split("/").pop() ?? relative}
            count={chunkCount || 1}
            onPrevious={() => stepReviewChunk(view, "prev")}
            onNext={() => stepReviewChunk(view, "next")}
            onUndoAll={() => void handleUndoAll()}
            onKeepAll={handleKeepAll}
          />
        ) : null}
        {inlineOpen ? (
          <div className="border-b px-3 py-2">
            <EditorInlineEditBox
              value={inlinePrompt}
              onChange={setInlinePrompt}
              selectionLabel={selectionLabel}
              sourceLabel={sourceLabel}
              error={inlineError}
              busy={inlineBusy}
              onCancel={() => {
                setInlineOpen(false);
                setInlineError(null);
              }}
              onSubmit={() => void handleSubmitInlineEdit()}
            />
          </div>
        ) : null}
      </div>
    ) : null;

  const headerExtra = !readOnly ? (
    <div className="flex items-center gap-0.5">
      {onAskSelection ? (
        <IconButton label="Ask agent about selection" onClick={triggerAskSelection}>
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
