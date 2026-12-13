import { useEffect, useMemo, useState } from "react";
import { Button, OverflowFadeText, Pressable, StateMark, Surface, Text, notify } from "@misty/ui";
import { loadThreadRuntime } from "@/features/agents/channel-threads/thread_events";
import { loadThread, useThreadStore } from "@/features/agents/channel-threads/thread_store";
import { useTurnItems } from "@/features/agents/turns/turn_items_store";
import { itemList, waitingApprovals } from "@/features/agents/turns/turn_items";
import type { ApprovalDecision, Item } from "@/features/agents/turns/turn_item_types";

const fileName = (path: string) => path.split(/[\\/]/).pop() || path;

function stepLine(item: Item): string {
  switch (item.type) {
    case "command":
      return item.title ?? "Ran a command";
    case "tool":
      return item.name;
    case "file_change":
      return `Edited ${fileName(item.path)}`;
    case "file_read":
      return `Read ${fileName(item.path)}`;
    case "search":
      return item.kind === "web" ? "Searched the web" : "Searched files";
    case "subagent":
      return item.title ?? "Asked a helper";
    default:
      return "";
  }
}

export default function HubPane({
  spaceId,
  channelId,
  agentId,
  threadId,
  title,
  face,
  who,
  waiting,
  mayAnswer,
  onOpen,
}: {
  spaceId: string;
  channelId: string;
  agentId: string;
  threadId: string;
  title: string;
  face: React.ReactNode;
  who: string;
  waiting: boolean;
  mayAnswer: boolean;
  onOpen: () => void;
}) {
  const place = useMemo(
    () => ({ spaceId, channelId, projectId: "", agentId, threadId }),
    [spaceId, channelId, agentId, threadId],
  );
  const live = useThreadStore((state) => Object.values(state.threads[threadId]?.live ?? {})[0]);
  const runId = live?.invocationId;
  const state = useTurnItems(runId);
  const items = useMemo(() => itemList(state), [state]);
  const steps = items.map(stepLine).filter(Boolean).slice(-3);
  const approval = waitingApprovals(items)[0];
  const [sending, setSending] = useState(false);

  useEffect(() => {
    void loadThreadRuntime().then(() => loadThread(place));
  }, [place]);

  useEffect(() => setSending(false), [approval?.requestId]);

  const answer = async (decision: ApprovalDecision) => {
    if (!approval || !runId) return;
    setSending(true);
    try {
      const { answerThreadApproval } = await import(
        "@/features/agents/channel-threads/thread_answers"
      );
      await answerThreadApproval(place, runId, approval.requestId, decision);
    } catch (reason) {
      setSending(false);
      notify({ message: reason instanceof Error ? reason.message : String(reason), tone: "error" });
    }
  };

  return (
    <Surface tone="card" edge="hairline" radius="xl" className="flex min-h-48 min-w-0 flex-col gap-2 p-3">
      <Pressable wash="control" onClick={onOpen} className="flex flex-col gap-2 rounded-md text-left">
        <span className="flex min-w-0 items-center gap-2">
          {face}
          <Text size="control" tone="bright" weight="medium" className="min-w-0 flex-1">
            <OverflowFadeText>{title}</OverflowFadeText>
          </Text>
          <StateMark
            kind={waiting ? "waiting" : "working"}
            label={waiting ? "Needs an answer" : "Working"}
          />
        </span>
        <Text size="meta" tone="muted">
          {who}
        </Text>
      </Pressable>
      <div className="flex min-h-0 flex-1 flex-col justify-end gap-1">
        {steps.map((step, index) => (
          <Text key={`${index}:${step}`} size="meta" tone="muted">
            <OverflowFadeText>{step}</OverflowFadeText>
          </Text>
        ))}
        <Text size="meta" wrap>
          {approval ? approval.prompt : waiting ? "Waiting for an answer" : "Working"}
        </Text>
      </div>
      {approval && mayAnswer ? (
        <div className="flex gap-2">
          <Button
            variant="primary"
            disabled={sending}
            onClick={() => void answer({ decision: "allow_once" })}
          >
            Allow once
          </Button>
          <Button disabled={sending} onClick={() => void answer({ decision: "deny" })}>
            Deny
          </Button>
        </div>
      ) : null}
    </Surface>
  );
}
