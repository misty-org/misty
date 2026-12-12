import { useEffect, useState } from "react";
import { TypingLine } from "@misty/ui";
import { typingLabel } from "@/shared/lib/typing_label";
import type { AgentProfile } from "@/shared/schemas";
import type { GlobalAiConversation } from "@/features/agents/conversations/state/conversation_types";
import { useTurnView } from "@/features/agents/turns/turn_items_store";
import { latestLiveReply, replyTalking } from "./agent_typing";

const typingDelayMs = 300;
const noPeople: string[] = [];

export function AgentTypingLine({
  conversation,
  agent,
  working,
  people = noPeople,
}: {
  conversation?: GlobalAiConversation;
  agent?: AgentProfile;
  working: boolean;
  people?: string[];
}) {
  const reply = latestLiveReply(conversation);
  const engine = useTurnView(reply?.invocationId, Boolean(reply));
  const typing = reply ? replyTalking(reply, engine) : working;
  const [shown, setShown] = useState(false);
  useEffect(() => {
    if (!typing) return;
    const timer = setTimeout(() => setShown(true), typingDelayMs);
    return () => {
      clearTimeout(timer);
      setShown(false);
    };
  }, [typing]);
  const label = typingLabel([...(typing && shown ? [agent?.name || "Misty"] : []), ...people]);
  return <TypingLine label={label || undefined} />;
}
