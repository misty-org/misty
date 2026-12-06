import { useId, useState } from "react";
import {
  Avatar,
  AvatarFallback,
  ChannelMessage,
  ChannelMessageText,
  ToolList,
  ToolRow,
  TurnFold,
} from "@misty/ui";
import { MistyMarkdown } from "@/features/agents/runs/markdown/MistyMarkdown";
import { usePersonalAgentsStore } from "@/features/agents/personal/personal_agents_store";
import { AgentAvatar } from "@/features/agents/personal/AgentAvatar";
import { personInitials } from "@/shared/lib/person_initials";
import { personTone } from "@/shared/lib/person_tone";
import type { SnapshotHead, SnapshotMessage } from "./snapshots_api";

const full = new Intl.DateTimeFormat(undefined, { dateStyle: "full", timeStyle: "short" });
const shown = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });
const short = new Intl.DateTimeFormat(undefined, { timeStyle: "short" });

function when(at: string) {
  const date = new Date(at);
  if (Number.isNaN(date.getTime())) return { time: "", timeFull: undefined, shortTime: undefined };
  return { time: shown.format(date), timeFull: full.format(date), shortTime: short.format(date) };
}

function summaryOf(steps: string[]) {
  const failed = steps.filter((step) => step.endsWith("(failed)")).length;
  const counted = `${steps.length} ${steps.length === 1 ? "step" : "steps"}`;
  return failed ? `${counted}, ${failed} failed` : counted;
}

function Steps({ steps }: { steps: string[] }) {
  const [open, setOpen] = useState(false);
  const id = useId();
  if (!steps.length) return null;
  return (
    <div className="grid gap-1 pb-1">
      <TurnFold
        summary={summaryOf(steps)}
        open={open}
        controls={id}
        onToggle={() => setOpen((current) => !current)}
      />
      {open ? (
        <div id={id}>
          <ToolList label="Steps">
            {steps.map((step, index) => {
              const failed = step.endsWith("(failed)");
              const said = failed ? step.slice(0, -" (failed)".length) : step;
              return (
                <li key={`${index}:${step}`}>
                  <ToolRow name={said} said={said} state={failed ? "failed" : "done"} />
                </li>
              );
            })}
          </ToolList>
        </div>
      ) : null}
    </div>
  );
}

export function SnapshotMessages({
  head,
  messages,
}: {
  head: SnapshotHead;
  messages: SnapshotMessage[];
}) {
  const agent = usePersonalAgentsStore((state) =>
    head.agent_id ? state.agents.find((item) => item.id === head.agent_id) : undefined,
  );
  const agentName = agent?.name || head.agent_name || "Agent";
  const person = head.shared_by || "Someone";
  return (
    <div className="grid content-start gap-1 py-4" role="log" aria-label="Shared chat">
      {messages.map((message, index) => {
        const previous = messages[index - 1];
        const grouped = previous?.role === message.role;
        const { time, timeFull, shortTime } = when(message.at);
        const byAgent = message.role === "agent";
        return (
          <ChannelMessage
            key={`${index}:${message.at}`}
            name={byAgent ? agentName : person}
            avatar={
              byAgent ? (
                <AgentAvatar agent={agent} size="lg" />
              ) : (
                <Avatar size="lg" tone={personTone(person)}>
                  <AvatarFallback>{personInitials(person)}</AvatarFallback>
                </Avatar>
              )
            }
            time={time}
            timeFull={timeFull}
            shortTime={shortTime}
            dateTime={message.at}
            grouped={grouped}
          >
            {byAgent ? (
              <>
                <Steps steps={message.steps} />
                {message.text ? <MistyMarkdown size="body">{message.text}</MistyMarkdown> : null}
              </>
            ) : (
              <ChannelMessageText>{message.text}</ChannelMessageText>
            )}
          </ChannelMessage>
        );
      })}
    </div>
  );
}
