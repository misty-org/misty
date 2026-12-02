import { useState } from "react";
import { ChannelMessage, TurnStatus } from "@misty/ui";
import { doingLabel } from "@/features/spaces/list/member_agents";
import type { AgentInChannel } from "@/features/spaces/chat/hooks/use_agents_in_channel";
import { ChatAgentAvatar } from "./ChatAvatar";

const time = new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit" });
const fullDateTime = new Intl.DateTimeFormat(undefined, { dateStyle: "full", timeStyle: "short" });

function fileName(path: string) {
  return path.split("/").filter(Boolean).pop() ?? path;
}

function listed(names: string[]) {
  if (names.length <= 1) return names.join("");
  if (names.length === 2) return `${names[0]} and ${names[1]}`;
  return `${names.slice(0, 2).join(", ")} and ${names.length - 2} more`;
}

export function AgentWorkLine({ entry }: { entry: AgentInChannel }) {
  const [since] = useState(() => new Date());
  const { status } = entry;
  const waiting = status.state === "needs-you";
  const files = (status.files ?? []).map(fileName);
  const phrase =
    !waiting && files.length ? `Changing ${listed(files)}` : doingLabel(status.doing, status.state);
  return (
    <ChannelMessage
      name={entry.name}
      avatar={<ChatAgentAvatar agentId={entry.agentId} name={entry.name} size="lg" />}
      time={time.format(since)}
      timeFull={fullDateTime.format(since)}
      dateTime={since.toISOString()}
    >
      <TurnStatus phrase={phrase} waiting={waiting} />
    </ChannelMessage>
  );
}
