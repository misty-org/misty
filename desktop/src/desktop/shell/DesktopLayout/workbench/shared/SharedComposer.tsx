import { useState, type RefObject } from "react";
import { MonitorOff } from "lucide-react";
import { ComposerStatusRow } from "@misty/ui";
import { ThreadComposer } from "@/desktop/shell/DesktopLayout/workbench/workspaces/ThreadComposer";
import { useChatReply } from "@/desktop/shell/DesktopLayout/workbench/workspaces/use_chat_reply";
import { useSessionDraft } from "@/desktop/shell/DesktopLayout/workbench/workspaces/use_session_draft";
import type { SharedMember, SharedTurn } from "@misty/work/spaces/shared_workspaces";
import type { Sent } from "./use_shared_chat";

/** Writes to a shared chat. The message runs on this person's own computer when its turn comes. */
export function SharedComposer({
  scope,
  target,
  textareaRef,
  agentName,
  engine,
  me,
  deviceId,
  queue,
  onSend,
  onNotReady,
}: {
  scope: string;
  /** The chat it writes to, which keeps its own unsent text. */
  target: string;
  textareaRef: RefObject<HTMLTextAreaElement | null>;
  agentName: string;
  engine: string;
  me: SharedMember;
  /** This computer. */
  deviceId: string | null;
  queue: readonly SharedTurn[];
  onSend(text: string): Promise<Sent>;
  onNotReady(): void;
}) {
  const [draft, setDraft] = useSessionDraft(scope, "shared", target);
  const reply = useChatReply([scope, "shared", target], textareaRef, setDraft);
  const [sending, setSending] = useState(false);
  const busy = queue.length > 0;
  const elsewhere = me.device_id !== deviceId;
  const where = elsewhere && me.device_name ? ` on your ${me.device_name}` : "";

  const submit = async () => {
    const words = draft.trim();
    if (!words || sending) return;
    const text = reply.takeReply(words);
    setSending(true);
    setDraft("");
    const sent = await onSend(text);
    setSending(false);
    if (sent === "sent") return;
    setDraft((now) => (now.trim() ? `${text}\n\n${now}` : text));
    if (sent === "not_ready") onNotReady();
  };

  return (
    <ThreadComposer
      value={draft}
      setDraft={setDraft}
      textareaRef={textareaRef}
      onSubmit={() => void submit()}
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
