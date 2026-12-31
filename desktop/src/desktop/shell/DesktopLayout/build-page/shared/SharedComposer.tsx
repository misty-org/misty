import { useState, type RefObject, type SetStateAction } from "react";
import { MonitorOff } from "lucide-react";
import { ComposerStatusRow } from "@misty-ui/desktop";
import { ThreadComposer } from "@/desktop/shell/DesktopLayout/build-page/workspaces/ThreadComposer";
import {
  useChatFiles,
  wordsFor,
} from "@/desktop/shell/DesktopLayout/build-page/workspaces/chatFiles";
import { useChatReply } from "@/desktop/shell/DesktopLayout/build-page/workspaces/UseChatReply";
import { useSessionDraft } from "@/desktop/shell/DesktopLayout/build-page/workspaces/useSessionDraft";
import type { SharedMember, SharedTurn } from "@misty/work/spaces/sharedWorkspaces";
import { setSharedReplyTarget, takeSharedReplyTarget } from "./sharedCollabStore";
import type { Sent, SharedSendOptions } from "./useSharedChat";

/** Writes to a shared chat with optional files, reply quotes, and live typing signals. */
export function SharedComposer({
  scope,
  workspaceId,
  target,
  textareaRef,
  agentName,
  engine,
  me,
  deviceId,
  queue,
  onSend,
  onNotReady,
  onTyping,
}: {
  scope: string;
  /** Shared workspace ID, used to associate structured reply targets with this chat. */
  workspaceId?: string;
  /** The chat it writes to, which keeps its own unsent text. */
  target: string;
  textareaRef: RefObject<HTMLTextAreaElement | null>;
  agentName: string;
  engine: string;
  me: SharedMember;
  /** This computer. */
  deviceId: string | null;
  queue: readonly SharedTurn[];
  onSend(text: string, options?: SharedSendOptions): Promise<Sent>;
  onNotReady(): void;
  /** Called with the current draft whenever text changes so teammates see live typing. */
  onTyping?(draft: string): void;
}) {
  const [draft, setDraftRaw] = useSessionDraft(scope, "shared", target);
  const { files, setFiles, composer: fileProps } = useChatFiles(scope, "shared", target);
  const setDraft = (next: SetStateAction<string>) => {
    setDraftRaw((prev) => {
      const resolved = typeof next === "function" ? next(prev) : next;
      onTyping?.(resolved);
      return resolved;
    });
  };
  const reply = useChatReply([scope, "shared", target], textareaRef, setDraft);
  const [sending, setSending] = useState(false);
  const busy = queue.length > 0;
  const elsewhere = me.device_id !== deviceId;
  const where = elsewhere && me.device_name ? ` on your ${me.device_name}` : "";

  const submit = async () => {
    const words = wordsFor(draft, files, "file");
    if (!words || sending) return;
    const stagedFiles = [...files];
    const replyTarget = workspaceId ? takeSharedReplyTarget(workspaceId, target) : undefined;
    const text = reply.takeReply(words);
    setSending(true);
    setDraftRaw("");
    setFiles([]);
    onTyping?.("");
    const hasOptions = stagedFiles.length > 0 || Boolean(replyTarget?.turnId);
    const sent = hasOptions
      ? await onSend(text, {
          ...(stagedFiles.length ? { files: stagedFiles } : {}),
          ...(replyTarget?.turnId ? { replyToTurnId: replyTarget.turnId } : {}),
        })
      : await onSend(text);
    setSending(false);
    if (sent === "sent") return;
    setDraftRaw((now) => (now.trim() ? `${text}\n\n${now}` : text));
    if (stagedFiles.length) setFiles(stagedFiles);
    if (workspaceId && replyTarget) setSharedReplyTarget(workspaceId, target, replyTarget);
    if (sent === "not_ready") onNotReady();
  };

  return (
    <ThreadComposer
      value={draft}
      setDraft={setDraft}
      textareaRef={textareaRef}
      onSubmit={() => void submit()}
      {...fileProps}
      attachedChips={reply.chip}
      working={busy}
      // The limits are this person's own, on the computer their messages run on.
      usage={{
        conversationId: target,
        engine,
        hostId: elsewhere ? `device:${me.device_id}` : undefined,
      }}
      busy={sending}
      status={
        elsewhere && !me.online ? (
          <ComposerStatusRow icon={MonitorOff}>
            {`Your ${me.device_name || "computer"} is offline, so your messages are skipped.`}
          </ComposerStatusRow>
        ) : undefined
      }
      placeholder={`Message ${agentName}${where}…`}
      queuePlaceholder={`Queue a message for ${agentName}${where}…`}
    />
  );
}
