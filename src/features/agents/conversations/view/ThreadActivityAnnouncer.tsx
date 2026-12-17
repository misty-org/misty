// Adapted from T3 Code ThreadActivityAnnouncer.tsx and turnDetailAnnouncement.ts
// at 3230a8a3. MIT © 2026 T3 Tools Inc. Read new activity only, independent
// of visual tool filtering. Never announce command arguments or raw tool output.
import { useEffect, useRef } from "react";
import { ComposerAnnouncement } from "@misty/ui";
import type { ScreenReaderAnnouncements } from "@/features/settings/chat_options";
import type { GlobalAiMessage } from "@/features/agents/conversations/state/conversation_types";
import { visibleConversationContent } from "./conversation_turns";

const graphemes = new Intl.Segmenter(undefined, { granularity: "grapheme" });
export function announcementText(text: string, maxLength: number) {
  if (text.length <= maxLength) return text;
  let length = 0;
  for (const { segment, index } of graphemes.segment(text)) {
    length += [...segment].length;
    if (length > maxLength) return text.slice(0, index);
  }
  return text;
}

function currentTurn(
  message: GlobalAiMessage | undefined,
  working: boolean,
  awaitingApproval: boolean,
) {
  const tool = message?.progress?.findLast((item) => item.type === "tool");
  return {
    id: message?.id,
    state: message?.state,
    working,
    app: awaitingApproval ? "pending" : message?.appRequest?.state,
    tool: tool ? tool.id + ":" + tool.state : "",
    activity: tool ? announcementText(tool.name, 120) + " " + tool.state : "",
  };
}

export function ThreadActivityAnnouncer({
  messages,
  working,
  awaitingApproval = false,
  mode,
}: {
  messages?: GlobalAiMessage[];
  working: boolean;
  awaitingApproval?: boolean;
  mode: ScreenReaderAnnouncements;
}) {
  const last = useRef<ReturnType<typeof currentTurn>>(undefined);
  const region = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const target = region.current;
    const tail = messages?.at(-1);
    const message = tail?.role === "assistant" ? tail : undefined;
    const previous = last.current;
    const current = currentTurn(message, working, awaitingApproval);
    last.current = current;
    if (
      !target ||
      !previous ||
      document.visibilityState !== "visible" ||
      !target.getClientRects().length
    )
      return;
    const changed = previous.id !== current.id || previous.state !== current.state;
    let text = "";
    if (current.app === "pending" && (changed || previous.app !== current.app))
      text = "Needs approval.";
    else if (changed && current.state === "failed") text = "Agent run failed.";
    else if (changed && current.state === "canceled") text = "Agent stopped.";
    else if (changed && current.state === "completed" && message) {
      text = "Reply complete.";
      if (mode !== "status")
        text +=
          " " + announcementText(visibleConversationContent(message.content, message.role), 2000);
    } else if (working && !previous.working) text = "Agent working.";
    else if (!working && previous.working) text = "Agent finished.";
    if (working && mode === "everything" && current.tool && current.tool !== previous.tool) {
      text += " " + current.activity;
    }
    if (text) target.replaceChildren(text.trim());
  }, [messages, working, mode, awaitingApproval]);
  return <ComposerAnnouncement ref={region} />;
}
