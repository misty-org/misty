import { useMemo, type ReactNode } from "react";
import { Button, Text, TurnChanges } from "@misty/ui";
import { MistyMarkdown } from "@/features/agents/runs/markdown/MistyMarkdown";
import { AgentProgress, runningOutput } from "@/features/agents/progress/AgentProgress";
import { countEditLines } from "@/features/agents/progress/payload/edit_line_stats";
import { turnPhrase } from "@/features/agents/progress/turn_model";
import { EngineThinking } from "@/features/agents/conversations/view/engine/EngineThinking";
import { EngineTasks } from "@/features/agents/conversations/view/engine/EngineTodos";
import { LiveStatus } from "@/features/agents/conversations/view/status/LiveStatus";
import { visibleConversationContent } from "@/features/agents/conversations/view/conversation_turns";
import { useSidePanel } from "@/features/agents/context-panel/side_panel_store";
import type { Item } from "./turn_item_types";
import {
  changedFiles,
  itemsToProgress,
  reasoningOf,
  todosOf,
  turnSegments,
  waitingApprovals,
} from "./turn_items";
import { TurnApprovalCard } from "./TurnApprovalCard";
import type { TurnView } from "./turn_view";

export function useTurnItemsView(items: readonly Item[]) {
  return useMemo(
    () => ({
      segments: turnSegments(items),
      progress: itemsToProgress(items),
      thinking: reasoningOf(items),
      todos: todosOf(items),
      approvals: waitingApprovals(items),
      changes: changedFiles(items, countEditLines),
    }),
    [items],
  );
}

export function TurnItemsBody(props: {
  runId: string;
  items: readonly Item[];
  live: boolean;
  engine?: TurnView;
  runBy?: string;
  tokens?: number;
  helpers?: ReactNode;
  asks?: ReactNode;
  extras?: ReactNode;
}) {
  const view = useTurnItemsView(props.items);
  const { live } = props;
  const answering = props.engine ? props.engine.answering || !live : true;
  const steps = view.segments.filter((segment) => segment.kind === "steps");
  const lastSteps = steps[steps.length - 1];
  const writing = view.segments[view.segments.length - 1]?.kind === "text";
  const status = turnPhrase({ progress: view.progress, engine: props.engine, writing });
  const waiting = view.approvals.length > 0 || status.waiting;
  const phrase = view.approvals.length ? "Waiting for you" : status.phrase;
  return (
    <>
      {!steps.length && view.thinking ? (
        <EngineThinking text={view.thinking} answering={answering} />
      ) : null}
      {view.segments.map((segment) =>
        segment.kind === "said" ? (
          <Text key={segment.key} as="p" bare size="meta" tone="muted" wrap className="mt-3">
            {segment.text}
          </Text>
        ) : segment.kind === "text" ? (
          <Text key={segment.key} bare as="div" tone="default" className="mt-3 first:mt-0">
            <MistyMarkdown size="body">
              {visibleConversationContent(segment.text ?? "", "assistant")}
            </MistyMarkdown>
          </Text>
        ) : (
          <AgentProgress
            key={segment.key}
            items={segment.steps ?? []}
            live={live && segment === lastSteps}
            thinking={
              segment === steps[0] && view.thinking ? { text: view.thinking, answering } : undefined
            }
          />
        ),
      )}
      {props.helpers}
      {live && view.approvals.length ? (
        <div className="my-3 grid gap-2.5">
          {view.approvals.map((item) => (
            <TurnApprovalCard key={item.id} runId={props.runId} item={item} />
          ))}
        </div>
      ) : null}
      {props.asks}
      {props.extras}
      {view.todos.todos.length ? (
        <EngineTasks todos={view.todos.todos} note={view.todos.note} live={live} />
      ) : null}
      {live && (!status.talking || waiting) ? (
        <LiveStatus
          phrase={props.runBy ? `${phrase} on ${props.runBy}'s computer` : phrase}
          waiting={waiting}
          since={status.since}
          tokens={props.tokens}
          output={runningOutput(view.progress)}
        />
      ) : null}
      {!live && view.changes.length ? (
        <TurnChanges
          files={view.changes}
          action={
            <Button size="sm" onClick={() => useSidePanel.getState().open("changes")}>
              Review changes
            </Button>
          }
        />
      ) : null}
    </>
  );
}
