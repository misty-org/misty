import { useState } from "react";
import { Button, ChannelMessage, TurnStatus } from "@misty/ui";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { mentionRunAsks, type MentionRunAsks } from "@/features/spaces/chat/chat_agent_ports";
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

const noRuns: readonly string[] = [];
const noAsks: MentionRunAsks = { count: 0, cards: null };
const useNoAsks = (_runIds: readonly string[]) => noAsks;

export function AgentWorkLine({
  entry,
  runIds = noRuns,
  onlyWhenAsked = false,
}: {
  entry: AgentInChannel;
  runIds?: readonly string[];
  onlyWhenAsked?: boolean;
}) {
  const [since] = useState(() => new Date());
  const useAsks = mentionRunAsks.maybe() ?? useNoAsks;
  const asks = useAsks(runIds);
  const { status } = entry;
  if (onlyWhenAsked && !asks.count) return null;
  const waiting = asks.count > 0 || status.state === "needs-you";
  const files = (status.files ?? []).map(fileName);
  const phrase = asks.count
    ? "Waiting in Work"
    : !waiting && asks.phrase
      ? asks.phrase
      : !waiting && files.length
        ? `Changing ${listed(files)}`
        : doingLabel(status.doing, status.state);
  return (
    <ChannelMessage
      name={entry.name}
      avatar={<ChatAgentAvatar agentId={entry.agentId} name={entry.name} size="lg" />}
      time={time.format(since)}
      timeFull={fullDateTime.format(since)}
      dateTime={since.toISOString()}
    >
      <div className="flex items-center gap-2">
        <TurnStatus phrase={phrase} waiting={waiting} />
        {asks.count > 0 && (
          <Button
            size="sm"
            variant="secondary"
            onClick={() => requestOpenRoute("/activity", false)}
          >
            Open in Work
          </Button>
        )}
      </div>
    </ChannelMessage>
  );
}
