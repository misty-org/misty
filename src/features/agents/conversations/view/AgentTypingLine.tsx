import { useEffect, useState } from "react";
import { TypingLine } from "@misty/ui";
import type { AgentProfile } from "@/shared/schemas";
import type { GlobalAiConversation } from "@/features/agents/conversations/state/conversation_types";
import { useEngineTurn } from "./engine/EngineTurnParts";
import { latestLiveReply, replyTalking } from "./agent_typing";

const typingDelayMs = 300;

export function AgentTypingLine({
  conversation,
  agent,
  working,
}: {
  conversation?: GlobalAiConversation;
  agent?: AgentProfile;
  working: boolean;
}) {
  const reply = latestLiveReply(conversation);
  const engine = useEngineTurn(reply?.invocationId, Boolean(reply));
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
  return (
    <TypingLine label={typing && shown ? `${agent?.name || "Misty"} is typing…` : undefined} />
  );
}
