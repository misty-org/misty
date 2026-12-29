import { useCallback, useEffect, useState, type RefObject, type SetStateAction } from "react";
import { notify } from "@misty/ui";
import type { EngineRunFile } from "@/features/agents";
import { filesToSend, wordsFor, type ChatFile } from "./chat_files";
import type { useChatReply } from "./use_chat_reply";
import type { WorkspaceStructuredRun } from "./workspace_structured_session_store";
import {
  canAutoSendWorkspacePrompt,
  claimWorkspacePrompt,
  clearWorkspacePrompt,
  readWorkspacePrompt,
  restoreWorkspacePrompt,
  workspacePromptFiles,
} from "./workspace_session_view";

/** Sends what is written in a running chat, and the message a new chat was started with. */
export function useSessionPrompts({
  target,
  enabled,
  elsewhere,
  runs,
  send,
  draft,
  setDraft,
  files,
  setFiles,
  reply,
  textareaRef,
}: {
  target: string;
  enabled: boolean;
  elsewhere: boolean;
  runs: readonly WorkspaceStructuredRun[];
  send(text: string, files?: EngineRunFile[]): Promise<{ ok: boolean; error?: string }>;
  draft: string;
  setDraft(value: SetStateAction<string>): void;
  files: ChatFile[];
  setFiles(files: ChatFile[]): void;
  /** The words the next message answers. */
  reply: Pick<ReturnType<typeof useChatReply>, "quote" | "takeReply">;
  textareaRef: RefObject<HTMLTextAreaElement | null>;
}) {
  const [, refreshPrompt] = useState(0);
  const pendingPrompt = readWorkspacePrompt(target);
  const [sendingPending, setSendingPending] = useState(false);

  const deliverPrompt = useCallback(
    async (
      text: string,
      automatic: boolean,
      fromComposer?: { draft: string; files: ChatFile[] },
    ) => {
      if (!enabled || elsewhere) return;
      if (automatic) setSendingPending(true);
      if (fromComposer) {
        setDraft("");
        setFiles([]);
      }
      const putBack = () => {
        if (automatic) restoreWorkspacePrompt(target, text);
        if (!fromComposer) return;
        setDraft((current) => current || fromComposer.draft);
        setFiles(fromComposer.files);
      };
      const sent = fromComposer ? filesToSend(fromComposer.files) : undefined;
      refreshPrompt((n) => n + 1);
      try {
        const result = await send(text, automatic ? workspacePromptFiles(target) : sent);
        if (!result.ok && result.error) {
          putBack();
          notify({ tone: "error", message: result.error });
          return;
        }
        clearWorkspacePrompt(target);
      } catch (cause) {
        const message = cause instanceof Error ? cause.message : String(cause);
        putBack();
        notify({ tone: "error", message });
      } finally {
        if (automatic) setSendingPending(false);
        refreshPrompt((n) => n + 1);
      }
    },
    [elsewhere, setDraft, setFiles, send, enabled, target],
  );

  // One-shot dispatch of a staged prompt from WorkspaceAgentChat through the native structured engine runner.
  useEffect(() => {
    if (!enabled || !pendingPrompt || sendingPending) return;
    if (!canAutoSendWorkspacePrompt(target)) return;
    const claimed = claimWorkspacePrompt(target);
    if (claimed) void deliverPrompt(claimed, true);
  }, [deliverPrompt, pendingPrompt, sendingPending, enabled, target]);

  function sendPendingPrompt() {
    if (!pendingPrompt || sendingPending || !enabled) return;
    const claimed = claimWorkspacePrompt(target) ?? pendingPrompt;
    void deliverPrompt(claimed, true);
  }

  function submitDraft() {
    const words = wordsFor(draft, files);
    if (!words || !enabled || elsewhere) return;
    const message = reply.takeReply(words);
    // A message that couldn't be sent comes back with the words it answered.
    void deliverPrompt(message, false, { draft: reply.quote ? message : draft, files });
  }

  /** A turn only remembers the names of its files, so one that had some goes back to the message box. */
  function retry(prompt: string) {
    const turn = runs.findLast(({ run }) => run.prompt === prompt);
    if (!turn?.run.files?.length) return void deliverPrompt(prompt, false);
    setDraft((current) => current || prompt);
    if (!files.length) notify({ message: "Attach the files again, then send your message." });
    textareaRef.current?.focus();
  }

  function dismissPrompt() {
    clearWorkspacePrompt(target);
    refreshPrompt((n) => n + 1);
  }

  return {
    pendingPrompt,
    sendingPending,
    deliverPrompt,
    sendPendingPrompt,
    submitDraft,
    retry,
    dismissPrompt,
  };
}
