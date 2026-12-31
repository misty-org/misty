import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type RefObject,
  type SetStateAction,
} from "react";
import { notify } from "@misty-ui/desktop";
import type { EngineRunFile } from "@/features/agents";
import { filesToSend, wordsFor, type ChatFile } from "./chatFiles";
import type { useChatReply } from "./UseChatReply";
import type { WorkspaceStructuredRun } from "./workspaceStructuredSessionStore";
import {
  canAutoSendWorkspacePrompt,
  claimWorkspacePrompt,
  clearWorkspacePrompt,
  readWorkspacePrompt,
  restoreWorkspacePrompt,
  workspacePromptFiles,
} from "./workspaceSessionViewHelpers";

/** Sends what is written in a running chat, and the message a new chat was started with. */
export function useSessionPrompts({
  target,
  enabled,
  elsewhere,
  remote = false,
  runs,
  send,
  draft = "",
  setDraft,
  files,
  setFiles,
  reply,
  textareaRef,
}: {
  target: string;
  enabled: boolean;
  elsewhere: boolean;
  remote?: boolean;
  runs: readonly WorkspaceStructuredRun[];
  send(
    text: string,
    files?: EngineRunFile[],
    override?: { onRestoreDraft?: () => void },
  ): Promise<{ ok: boolean; error?: string }>;
  draft?: string;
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
  const runsRef = useRef(runs);
  runsRef.current = runs;
  const filesRef = useRef(files);
  filesRef.current = files;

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
        const result = await send(
          text,
          automatic ? workspacePromptFiles(target) : sent,
          fromComposer ? { onRestoreDraft: putBack } : undefined,
        );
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

  // One-shot dispatch of a staged prompt through the native structured engine runner.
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

  const submitDraft = useCallback(
    (draftText: string = draft) => {
      const currentFiles = filesRef.current;
      const words = wordsFor(draftText, currentFiles, "text", {
        elsewhere: Boolean(remote || elsewhere),
      });
      if (!words || !enabled || elsewhere) return;
      const message = reply.takeReply(words);
      // A message that couldn't be sent comes back with the words it answered.
      void deliverPrompt(message, false, {
        draft: reply.quote ? message : draftText,
        files: currentFiles,
      });
    },
    [deliverPrompt, draft, elsewhere, enabled, remote, reply],
  );

  /** A turn only remembers the names of its files, so one that had some goes back to the message box. */
  const retry = useCallback(
    (prompt: string) => {
      const turn = runsRef.current.findLast(({ run }) => run.prompt === prompt);
      if (!turn?.run.files?.length) return void deliverPrompt(prompt, false);
      setDraft((current) => current || prompt);
      if (!filesRef.current.length)
        notify({ message: "Attach the files again, then send your message." });
      textareaRef.current?.focus();
    },
    [deliverPrompt, setDraft, textareaRef],
  );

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
