import { useCallback, useEffect, useMemo, useState } from "react";
import type { EditorView } from "@codemirror/view";
import type { Extension } from "@codemirror/state";
import { MessageSquarePlus, PenLine } from "lucide-react";
import { EditorInlineEditBox, EditorKeepUndoBar, IconButton, notify } from "@misty/ui";
import { clearAgentReview, useAgentReviewStore } from "./agent_review_store";
import {
  canSendToOpenRouter,
  isSensitiveFilePath,
  useEditorAiSettings,
  useOpenRouterHasKey,
} from "./editor_ai_settings";

type AiExtensionsModule = typeof import("./editor_ai_extensions");

let cachedAiModule: AiExtensionsModule | null = null;
let aiModulePromise: Promise<AiExtensionsModule> | null = null;

function loadAiExtensions(): Promise<AiExtensionsModule> {
  if (cachedAiModule) return Promise.resolve(cachedAiModule);
  if (!aiModulePromise) {
    aiModulePromise = import("./editor_ai_extensions").then((mod) => {
      cachedAiModule = mod;
      return mod;
    });
  }
  return aiModulePromise;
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
 * `EditorInlineEditBox`, header actions) for an open workspace file. Dynamically loads
 * `@codemirror/merge` and `@marimo-team/codemirror-ai` once an editor mounts so startup stays fast.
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

  const [aiMod, setAiMod] = useState<AiExtensionsModule | null>(() => cachedAiModule);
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
    if (readOnly || !view || aiMod) return;
    let cancelled = false;
    void loadAiExtensions().then((mod) => {
      if (!cancelled) setAiMod(mod);
    });
    return () => {
      cancelled = true;
    };
  }, [aiMod, readOnly, view]);

  useEffect(() => {
    if (!review || !view || !aiMod) {
      setChunkCount(0);
      return;
    }
    setChunkCount(Math.max(1, aiMod.countReviewChunks(view)));
  }, [aiMod, review, view]);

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
        setInlineError(
          "Sensitive files like .env are never sent to OpenRouter. Delegating to your local agent instead.",
        );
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
      const mod = await loadAiExtensions();
      const replacement = await mod.runOpenRouterInlineEdit({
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
    if (view && aiMod) aiMod.keepAllReviewChunks(view);
    clearAgentReview(docKey);
  }, [aiMod, docKey, view]);

  const handleUndoAll = useCallback(async () => {
    if (!review) return;
    const before = review.before;
    if (view && aiMod) aiMod.undoAllReviewChunks(view);
    clearAgentReview(docKey);
    onReplaceText(before);
    if (onSaveTextToDisk) {
      await onSaveTextToDisk(before).catch((err: unknown) =>
        notify({ tone: "error", message: err instanceof Error ? err.message : String(err) }),
      );
    }
  }, [aiMod, docKey, onReplaceText, onSaveTextToDisk, review, view]);

  const extensions = useMemo<Extension[]>(() => {
    if (!aiMod || readOnly) return [];
    const list: Extension[] = [];
    if (review) {
      list.push(aiMod.createAgentReviewExtension(review.before));
    }
    list.push(
      aiMod.createOpenRouterAutocompleteExtension({
        filePath: relative,
        hasKey,
        settings: aiSettings,
      }),
    );
    list.push(aiMod.createEditorAiKeymap(openInlineEdit, triggerAskSelection));
    return list;
  }, [aiMod, aiSettings, hasKey, openInlineEdit, readOnly, relative, review, triggerAskSelection]);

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
            onPrevious={() => aiMod?.stepReviewChunk(view, "prev")}
            onNext={() => aiMod?.stepReviewChunk(view, "next")}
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
